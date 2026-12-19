//! Resolve one package programme per checkpoint (ADR 0152). Never expose
//! add-on output, URLs or invocation errors as item diagnostics.

use crate::remote_stream_playlist::{enumerate_playlist, request_item_metadata};
use ersatzrs_addon_contract::{
    channel_package::ChannelItem, conform_remote_stream_item_output_for_capability,
    validate_operator_source_url, AddonMediaListItemAvailability as Availability, PlaylistEntry,
    PlaylistEntryMetadata, RemoteStreamLiveness, CAPABILITY_REMOTE_STREAM_ITEM_V2,
    CAPABILITY_REMOTE_STREAM_LIST_V1, CAPABILITY_REMOTE_STREAM_LIST_V2,
    CAPABILITY_REMOTE_STREAM_LIST_V3, CAPABILITY_REMOTE_STREAM_LIST_V4,
};
use ersatzrs_infra::{
    addon_source_routing::{resolve_source_addon, ResolvedSourceAddon},
    addons::{load_installed_addon, AddonRuntimeContext, InstalledAddon},
    channel_package::provider::ProviderLease,
    db::DbPool,
};

#[cfg(test)]
mod tests;

/// The scanner keeps the provider identity separate from the publisher's item key.
pub struct Resolved {
    pub addon_id: String,
    pub entry: PlaylistEntry,
}

/// Redacted per-programme outcomes. A busy host defers the same checkpoint.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Issue {
    NoProvider,
    Ambiguous,
    Unsupported,
    ProviderFailed,
    NotSingle,
    Unavailable,
    Unknown,
    Busy,
}

impl Issue {
    /// Stable machine code for persisted diagnostics.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::NoProvider => "no-provider",
            Self::Ambiguous => "ambiguous",
            Self::Unsupported => "unsupported",
            Self::ProviderFailed => "provider-failed",
            Self::NotSingle => "not-single",
            Self::Unavailable => "unavailable",
            Self::Unknown => "unknown",
            Self::Busy => "busy",
        }
    }
}

/// Storage and recovery errors must never be treated as missing items.
#[derive(Debug, thiserror::Error)]
#[error("package provider coordination is unavailable")]
pub struct ResolveError;

type Outcome<T> = Result<Result<T, Issue>, ResolveError>;

async fn provider(pool: &DbPool, source: &str) -> Outcome<InstalledAddon> {
    let choice = resolve_source_addon(
        pool,
        source,
        &[
            CAPABILITY_REMOTE_STREAM_LIST_V1,
            CAPABILITY_REMOTE_STREAM_LIST_V2,
            CAPABILITY_REMOTE_STREAM_LIST_V3,
            CAPABILITY_REMOTE_STREAM_LIST_V4,
        ],
    )
    .await
    .map_err(|_| ResolveError)?;
    let id = match choice {
        ResolvedSourceAddon::Declared(id) | ResolvedSourceAddon::Default(id) => id,
        ResolvedSourceAddon::Ambiguous(_) => return Ok(Err(Issue::Ambiguous)),
        ResolvedSourceAddon::None => return Ok(Err(Issue::NoProvider)),
    };
    let Some(addon) = load_installed_addon(pool, &id)
        .await
        .map_err(|_| ResolveError)?
    else {
        return Ok(Err(Issue::NoProvider));
    };
    let manifest = &addon.manifest;
    // The operator's declared handler must support managed media lists and
    // playback separately. Never silently fall back after selecting a handler.
    if !addon.enabled
        || !manifest.has_remote_stream_play_capability()
        || manifest.media_list_storage.is_none()
        || validate_operator_source_url(source, &manifest.permissions.network_hosts).is_err()
    {
        return Ok(Err(Issue::Unsupported));
    }
    Ok(Ok(addon))
}

/// Resolve the publisher URL to exactly one finite provider entry. The caller
/// checkpoints this result before attempting the optional detail request.
///
/// # Errors
/// Returns an outer error for a storage or lease failure. The inner error
/// identifies a provider or programme problem without any private data.
pub async fn resolve(
    pool: &DbPool,
    runtime: &AddonRuntimeContext,
    item: &ChannelItem,
) -> Outcome<Resolved> {
    let addon = match provider(pool, &item.url).await? {
        Ok(addon) => addon,
        Err(issue) => return Ok(Err(issue)),
    };
    let Some(lease) = ProviderLease::claim(pool, &item.url)
        .await
        .map_err(|_| ResolveError)?
    else {
        return Ok(Err(Issue::Busy));
    };
    let result = enumerate_playlist(pool, &addon.addon_id, &item.url, None, runtime).await;
    lease.release(pool).await.map_err(|_| ResolveError)?;
    let Ok(result) = result else {
        return Ok(Err(Issue::ProviderFailed));
    };
    let Ok([mut entry]) = <[PlaylistEntry; 1]>::try_from(result.entries) else {
        return Ok(Err(Issue::NotSingle));
    };
    if entry.availability == Availability::Unavailable {
        return Ok(Err(Issue::Unavailable));
    }
    if !matches!(entry.effective_liveness(), Ok(RemoteStreamLiveness::Finite))
        || !matches!(entry.duration_seconds, Some(1..))
        || entry.parent_provider_id.is_some()
        || validate_operator_source_url(&entry.url, &addon.manifest.permissions.network_hosts)
            .is_err()
        || entry
            .provider_id
            .as_ref()
            .unwrap_or(&entry.id)
            .contains(['\n', '\r', '\0'])
    {
        return Ok(Err(Issue::Unsupported));
    }
    if let Some(title) = &item.title {
        entry.title.clone_from(title);
    }
    Ok(Ok(Resolved {
        addon_id: addon.addon_id,
        entry,
    }))
}

/// Attempt optional v2 enrichment after discovery. A malformed detail response
/// cannot invalidate a usable enumeration. Unknown availability requires a
/// positive provider answer before scheduling.
///
/// # Errors
/// As for [resolve], a busy host must be retried from this same checkpoint.
pub async fn enrich(
    pool: &DbPool,
    runtime: &AddonRuntimeContext,
    item: &ChannelItem,
    resolved: &mut Resolved,
) -> Outcome<()> {
    let addon = match provider(pool, &item.url).await? {
        Ok(addon) if addon.addon_id == resolved.addon_id => addon,
        Ok(_) => return Ok(Err(Issue::Unsupported)),
        Err(issue) => return Ok(Err(issue)),
    };
    let entry = &mut resolved.entry;
    if addon
        .manifest
        .has_capability(CAPABILITY_REMOTE_STREAM_ITEM_V2)
    {
        let Some(lease) = ProviderLease::claim(pool, &item.url)
            .await
            .map_err(|_| ResolveError)?
        else {
            return Ok(Err(Issue::Busy));
        };
        let id = entry.provider_id.as_ref().unwrap_or(&entry.id);
        let output = request_item_metadata(
            pool,
            &addon.addon_id,
            CAPABILITY_REMOTE_STREAM_ITEM_V2,
            runtime,
            std::slice::from_ref(id),
        )
        .await;
        lease.release(pool).await.map_err(|_| ResolveError)?;
        if let Some(record) = output
            .ok()
            .and_then(|bytes| conform_remote_stream_item_output_for_capability(&bytes, true).ok())
            .and_then(|rows| {
                rows.into_iter()
                    .find(|row| row.provider_id.eq_ignore_ascii_case(id))
            })
        {
            fill_missing(entry, record);
        }
    }
    Ok(match entry.availability {
        Availability::Available => Ok(()),
        Availability::Unavailable => Err(Issue::Unavailable),
        Availability::Unknown => Err(Issue::Unknown),
    })
}

// PlaylistEntryMetadata::apply_to replaces nonempty fields on interactive lists.
// In a package, explicit list metadata must survive a richer detail response.
fn fill_missing(entry: &mut PlaylistEntry, record: PlaylistEntryMetadata) {
    fn fill<T>(target: &mut Vec<T>, value: Vec<T>) {
        if target.is_empty() {
            *target = value;
        }
    }

    entry.plot = entry.plot.take().or(record.plot);
    entry.year = entry.year.or(record.year);
    entry.release_date = entry.release_date.take().or(record.release_date);
    entry.content_rating = entry.content_rating.take().or(record.content_rating);
    entry.collection = entry.collection.take().or(record.collection);
    entry.thumbnail_url = entry.thumbnail_url.take().or(record.thumbnail_url);
    fill(&mut entry.genres, record.genres);
    fill(&mut entry.tags, record.tags);
    fill(&mut entry.people, record.people);
    fill(&mut entry.producers, record.producers);
    fill(
        &mut entry.original_broadcasters,
        record.original_broadcasters,
    );
    fill(&mut entry.broadcasters, record.broadcasters);
    fill(
        &mut entry.additional_image_urls,
        record.additional_image_urls,
    );
    if entry.availability == Availability::Unknown {
        if let Some(availability) = record.availability {
            entry.availability = availability;
            entry.availability_reason = record.availability_reason;
        }
    }
}
