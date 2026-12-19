//! Native adapters for the offline review and confirmed channel identity.

use ersatzrs_addon_contract::channel_package::ChannelFeed;
use ersatzrs_app::channel_packages::{Origin, ReviewError, Summary};
use ersatzrs_infra::channel_package::{identity, validate_package};

pub(super) async fn inspect(bytes: Vec<u8>) -> Result<(Vec<u8>, Summary), ReviewError> {
    tokio::task::spawn_blocking(move || {
        let package = validate_package(&bytes).map_err(|_| ReviewError::Invalid)?;
        let manifest = package.manifest;
        let feed = match (manifest.feed, package.items) {
            (ChannelFeed::File(_), Some(items)) => Origin::Bundled(items.len()),
            (ChannelFeed::Url(url), None) => {
                let url = reqwest::Url::parse(&url).map_err(|_| ReviewError::Invalid)?;
                Origin::Https(url.host_str().ok_or(ReviewError::Invalid)?.to_owned())
            }
            _ => return Err(ReviewError::Invalid),
        };
        let logo = package
            .assets
            .get(&manifest.logo)
            .ok_or(ReviewError::Invalid)?;
        Ok((
            bytes,
            Summary {
                name: manifest.name,
                package_id: manifest.id,
                logo: logo.as_slice().into(),
                feed,
                graphics: manifest.graphics.len(),
                sha256: package.sha256,
            },
        ))
    })
    .await
    .map_err(|_| ReviewError::Unavailable)?
}

pub(super) async fn import(
    pool: &ersatzrs_infra::db::DbPool,
    bytes: Vec<u8>,
    sha256: &str,
) -> Result<i64, ReviewError> {
    identity::import_channel_package(
        pool,
        &ersatzrs_infra::file_system_layout::data_folder(),
        bytes,
        sha256,
    )
    .await
    .map_err(review_error)
}

pub(super) fn review_error(error: identity::ImportError) -> ReviewError {
    use identity::ImportError;
    match error {
        ImportError::UnknownSourcesDisabled => ReviewError::Disabled,
        ImportError::InvalidPackage => ReviewError::Invalid,
        ImportError::Stale => ReviewError::Stale,
        ImportError::AlreadyImported => ReviewError::Conflict,
        ImportError::Storage => ReviewError::Unavailable,
    }
}

#[cfg(feature = "ssr")]
fn item_request(
    code: &str,
) -> Option<(
    i64,
    Option<ersatzrs_app::channel_packages::Availability>,
    i64,
)> {
    use ersatzrs_app::channel_packages::Availability;
    let mut parts = code.split('-');
    let id = parts.next()?.parse::<i64>().ok().filter(|id| *id > 0)?;
    let filter = match parts.next() {
        None => return Some((id, None, 1)),
        Some("all") => None,
        Some("available") => Some(Availability::Available),
        Some("unavailable") => Some(Availability::Unavailable),
        Some("unknown") => Some(Availability::Unknown),
        _ => return None,
    };
    let page = parts.next()?.parse::<i64>().ok()?;
    (page > 0 && parts.next().is_none()).then_some((id, filter, page))
}

#[cfg(feature = "ssr")]
pub(crate) async fn panel(
    state: &super::state::AppState,
    code: &str,
) -> Option<crate::admin::pages::channels::package::PackagePanel> {
    use crate::admin::pages::channels::package::{
        Management, PackageOrigin, PackagePanel as Panel, PackagePreview,
    };
    use base64::Engine as _;
    let app = &state.application;
    if let Some(request) = code
        .strip_prefix("items-")
        .or_else(|| code.strip_prefix("retained-"))
        .or_else(|| code.strip_prefix("retried-"))
    {
        let Some((id, filter, page)) = item_request(request) else {
            return Some(Panel::ManageUnavailable);
        };
        return Some(
            match app
                .channel_package_report(id, filter, page, code.starts_with("retained-"))
                .await
            {
                Ok(report) => Panel::Items(Box::new(report), code.starts_with("retried-")),
                Err(_) => Panel::ManageUnavailable,
            },
        );
    }
    // Managing an existing attachment does not admit a new package. Trust
    // remains mandatory for both initial and replacement archive reviews.
    if let Some(view) = Management::parse(code) {
        return Some(match app.channel_packages().await {
            Ok(rows) => Panel::Manage(view, rows),
            Err(_) => Panel::ManageUnavailable,
        });
    }
    match app.unverified_addon_sources_enabled().await {
        Ok(true) => {}
        Ok(false) => return Some(Panel::Disabled),
        Err(_) => return Some(Panel::Failed),
    }
    Some(match code {
        "upload" => Panel::Upload,
        "invalid" => Panel::Invalid,
        "too-large" => Panel::TooLarge,
        "stale" => Panel::Stale,
        "disabled" => Panel::Disabled,
        "conflict" => Panel::Conflict,
        "failed" => Panel::Failed,
        "cancelled" => Panel::Cancelled,
        _ => {
            if let Some(id) = code.strip_prefix("created-") {
                return id
                    .parse::<i64>()
                    .ok()
                    .filter(|id| *id > 0)
                    .map(Panel::Created);
            }
            let link = uuid::Uuid::try_parse(code).ok()?;
            let (token, summary, target) = match app.channel_package_preview(link).await {
                Ok(review) => review,
                Err(ReviewError::Disabled) => return Some(Panel::Disabled),
                Err(ReviewError::Stale) => return Some(Panel::Stale),
                Err(_) => return Some(Panel::Failed),
            };
            let logo = base64::engine::general_purpose::STANDARD.encode(&summary.logo);
            Panel::Preview(Box::new(PackagePreview {
                target,
                token: token.to_string(),
                sha256: summary.sha256,
                name: summary.name,
                package_id: summary.package_id,
                graphics: summary.graphics,
                logo_src: format!("data:image/png;base64,{logo}"),
                feed: match summary.feed {
                    Origin::Bundled(count) => PackageOrigin::Bundled(count),
                    Origin::Https(host) => PackageOrigin::Https(host),
                },
            }))
        }
    })
}
