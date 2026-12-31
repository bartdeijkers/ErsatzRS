//! An editor publishes one add-on edition per collection. Channels share the
//! edition, but retain independent queues, moderation policies and viewers.
mod codes;
mod themes;
pub use codes::{
    apply_code_draft, code_islands, delete_island, rearrange_codes, renumber, save_island,
    swap_codes, CodeIsland,
};
pub use themes::{request_page_stylesheet, request_themes, RequestTheme};

use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::addons::{self, AddonInvocation, AddonRuntimeContext};
use crate::db::{begin_write, DbPool};
use crate::repositories::{
    common::decode_duration_text, jukebox, SqliteChannelRepository, SqliteFfmpegProfileRepository,
};
use ersatzrs_addon_contract::CAPABILITY_JUKEBOX_VIEWER_V1;
use ersatzrs_core::repositories::{
    jukebox::SubmitOutcome, ChannelRepository, FfmpegProfileRepository, RepositoryError,
};
use ersatzrs_domain::{
    jukebox::{Admission, CatalogVideo, Submission},
    FFmpegProfileVideoFormat, StreamingEngine,
};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use sqlx::{Row, SqliteConnection};
use uuid::Uuid;

// The dot is outside the operator API's source-name alphabet.
pub const VIEWER_SOURCE: &str = "jukebox.viewer";

// Each server process binds its public viewer listener before starting playback.
static VIEWER_BASE_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// Record the public listener's concrete address, including its assigned port.
pub fn configure_viewer_address(address: std::net::SocketAddr) {
    let _ = VIEWER_BASE_URL.set(format!("http://{address}"));
}

/// Instance default shared by the add-on settings screen and on-air request links.
pub fn default_viewer_base_url() -> Option<&'static str> {
    VIEWER_BASE_URL.get().map(String::as_str)
}

#[derive(Debug, thiserror::Error)]
pub enum ViewerError {
    #[error("{0}")]
    Invalid(&'static str),
    #[error("The edition has changed. Open the current edition and try again.")]
    Changed,
    #[error("A destination code is occupied by another video.")]
    Occupied,
    #[error("Choose a free range inside one island or outside all islands (001–999).")]
    Range,
    #[error("This jukebox is unavailable.")]
    Unavailable,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    #[error(transparent)]
    Package(#[from] addons::AddonError),
    #[error("Invalid jukebox edition data")]
    Document(#[from] serde_json::Error),
}
type Result<T> = std::result::Result<T, ViewerError>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerEntry {
    pub code: String,
    pub media_item_id: i64,
    pub title: String,
    pub artist: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerEdition {
    pub generation: String,
    #[serde(default)]
    pub collection_name: String,
    pub title: String,
    pub prompt: String,
    pub entries: Vec<ViewerEntry>,
}
#[derive(Debug, sqlx::FromRow)]
pub struct ViewerBinding {
    pub addon_id: String,
    pub collection_id: i64,
    pub automatic_approval: bool,
    pub catalogue_graphic_id: Option<i64>,
    pub request_graphic_id: Option<i64>,
    pub show_request_qr: bool,
    pub request_theme_addon_id: Option<String>,
    pub request_theme_key: Option<String>,
}
#[derive(Debug)]
pub struct JukeboxCollection {
    pub collection_id: i64,
    pub addon_id: String,
    pub code_count: i64,
    pub channels: Vec<i64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Assignment {
    code: String,
    media_item_id: i64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    title: String,
    prompt: String,
    entries: Vec<Assignment>,
}

/// Preview the same eligible videos that the producer will receive at publication.
///
/// # Errors
/// Returns a storage or capacity error if the repertoire cannot be published.
pub async fn preview_repertoire(pool: &DbPool, collection: i64) -> Result<Vec<CatalogVideo>> {
    repertoire(&mut *pool.acquire().await?, collection).await
}

async fn repertoire(db: &mut SqliteConnection, collection: i64) -> Result<Vec<CatalogVideo>> {
    let mut rows = sqlx::query(
        "SELECT MediaItemId,Title,Artist,Duration FROM JukeboxCollectionCatalog
        WHERE CollectionId=? ORDER BY MediaItemId",
    )
    .bind(collection)
    .fetch(db);
    let mut videos = Vec::new();
    while let Some(row) = rows.try_next().await? {
        let duration_ms = decode_duration_text(row.try_get("Duration")?).num_milliseconds();
        if duration_ms > 0 {
            if videos.len() == 999 {
                return Err(ViewerError::Invalid(
                    "A jukebox collection supports up to 999 playable music videos.",
                ));
            }
            videos.push(CatalogVideo {
                media_item_id: row.try_get("MediaItemId")?,
                title: row.try_get("Title")?,
                artist: row.try_get("Artist")?,
                duration_ms,
            });
        }
    }
    Ok(videos)
}

fn valid_copy(value: &str, max_chars: usize) -> bool {
    !value.trim().is_empty()
        && value.chars().count() <= max_chars
        && !value.chars().any(char::is_control)
}
fn edition(
    proposed: Proposal,
    catalog: &[CatalogVideo],
    previous: &[Assignment],
    islands: &[CodeIsland],
) -> Result<ViewerEdition> {
    let bad = || ViewerError::Invalid("The add-on returned an invalid jukebox edition.");
    if !valid_copy(&proposed.title, 80)
        || !valid_copy(&proposed.prompt, 160)
        || proposed.entries.len() != catalog.len()
    {
        return Err(bad());
    }
    let mut videos: BTreeMap<_, _> = catalog.iter().map(|v| (v.media_item_id, v)).collect();
    let retained: BTreeMap<_, _> = previous
        .iter()
        .map(|a| (a.media_item_id, a.code.as_str()))
        .collect();
    let mut used = BTreeSet::new();
    let mut entries = Vec::new();
    for a in proposed.entries {
        if a.code.len() != 3
            || !a.code.bytes().all(|c| c.is_ascii_digit())
            || a.code == "000"
            || !used.insert(a.code.clone())
            || retained.get(&a.media_item_id).is_some_and(|s| *s != a.code)
        {
            return Err(bad());
        }
        let number = a.code.parse::<u16>().map_err(|_| bad())?;
        if !retained.contains_key(&a.media_item_id)
            && islands.iter().any(|i| (i.first..=i.last).contains(&number))
        {
            return Err(ViewerError::Range);
        }
        let video = videos.remove(&a.media_item_id).ok_or_else(bad)?;
        entries.push(ViewerEntry {
            code: a.code,
            media_item_id: a.media_item_id,
            title: video.title.clone(),
            artist: video.artist.clone(),
        });
    }
    entries.sort_by(|a, b| a.code.cmp(&b.code));
    Ok(ViewerEdition {
        collection_name: String::new(),
        generation: Uuid::new_v4().to_string(),
        title: proposed.title,
        prompt: proposed.prompt,
        entries,
    })
}

/// Read the last saved edition, including one whose producer is currently disabled.
///
/// # Errors
/// Returns a storage or document error when the edition cannot be read.
pub async fn collection_catalog(pool: &DbPool, collection: i64) -> Result<Option<ViewerEdition>> {
    let doc: Option<String> =
        sqlx::query_scalar("SELECT Document FROM JukeboxEdition WHERE CollectionId=?")
            .bind(collection)
            .fetch_optional(pool)
            .await?;
    Ok(doc.map(|s| serde_json::from_str(&s)).transpose()?)
}

/// Publish outside the database writer lock, then compare the catalogue, package
/// revision and previous generation under the lock before replacing the edition.
///
/// # Errors
/// Rejects unavailable producers, invalid assignments, capacity overflow and concurrent changes.
pub async fn publish_collection(pool: &DbPool, collection: i64, addon_id: &str) -> Result<()> {
    let package = addons::load_installed_addon(pool, addon_id)
        .await?
        .ok_or(ViewerError::Unavailable)?;
    let previous = collection_catalog(pool, collection).await?;
    let previous_generation = previous.as_ref().map(|p| p.generation.clone());
    let previous_codes = previous
        .into_iter()
        .flat_map(|p| p.entries)
        .map(|e| Assignment {
            code: e.code,
            media_item_id: e.media_item_id,
        })
        .collect::<Vec<_>>();
    let catalog = repertoire(&mut *pool.acquire().await?, collection).await?;
    let islands = code_islands(pool, collection).await?;
    let unreserved = 999usize
        - islands
            .iter()
            .map(|i| usize::from(i.last - i.first + 1))
            .sum::<usize>();
    let reserved_retained = previous_codes
        .iter()
        .filter(|a| {
            let n = a.code.parse::<u16>().unwrap_or_default();
            catalog
                .binary_search_by_key(&a.media_item_id, |v| v.media_item_id)
                .is_ok()
                && islands.iter().any(|i| (i.first..=i.last).contains(&n))
        })
        .count();
    if catalog.len() > unreserved + reserved_retained {
        return Err(ViewerError::Range);
    }
    let input = serde_json::to_vec(
        &serde_json::json!({"collection_id":collection,"catalog":catalog,"previous":previous_codes,"islands":islands}),
    )?;
    if input.len() > 4 * 1024 * 1024 {
        return Err(ViewerError::Invalid(
            "Collection metadata exceeds the add-on input limit.",
        ));
    }
    let response = addons::invoke_enabled_addon_with_input(
        pool,
        addon_id,
        AddonInvocation {
            capability: CAPABILITY_JUKEBOX_VIEWER_V1,
            operation: "viewer",
            runtime: &AddonRuntimeContext::default(),
            extra_environment: &BTreeMap::new(),
            timeout: Duration::from_secs(10),
            max_output_bytes: 128 * 1024,
        },
        &input,
    )
    .await?;
    let mut doc = edition(
        serde_json::from_slice(&response)?,
        &catalog,
        &previous_codes,
        &islands,
    )?;
    let mut tx = begin_write(pool).await?;
    doc.collection_name = sqlx::query_scalar("SELECT COALESCE(Name,'') FROM Collection WHERE Id=?")
        .bind(collection)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(ViewerError::Invalid("Choose an existing collection."))?;
    let current: Option<String> =
        sqlx::query_scalar("SELECT Generation FROM JukeboxEdition WHERE CollectionId=?")
            .bind(collection)
            .fetch_optional(&mut *tx)
            .await?;
    let package_current:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM AddonInstallation WHERE AddonId=? AND Enabled=1 AND StateRevision=?)")
        .bind(addon_id).bind(&package.state_revision).fetch_one(&mut *tx).await?;
    if !package_current
        || current != previous_generation
        || repertoire(&mut tx, collection).await? != catalog
    {
        return Err(ViewerError::Changed);
    }
    sqlx::query("INSERT INTO JukeboxEdition (CollectionId,AddonId,ContentSha256,Generation,Document) VALUES (?,?,?,?,?)
        ON CONFLICT(CollectionId) DO UPDATE SET AddonId=excluded.AddonId, ContentSha256=excluded.ContentSha256, Generation=excluded.Generation, Document=excluded.Document")
        .bind(collection).bind(addon_id).bind(package.content_sha256).bind(&doc.generation).bind(serde_json::to_string(&doc)?).execute(&mut *tx).await?;
    let channels: Vec<i64> =
        sqlx::query_scalar("SELECT ChannelId FROM JukeboxViewerBinding WHERE CollectionId=?")
            .bind(collection)
            .fetch_all(&mut *tx)
            .await?;
    for channel in channels {
        jukebox::request_refresh(&mut tx, channel).await?;
    }
    sqlx::query(r#"UPDATE "Collection" SET "IsJukebox" = 1 WHERE "Id" = ?"#)
        .bind(collection)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Enable jukebox artist additions for an existing repertoire before publication.
///
/// # Errors
/// Returns an error when the collection no longer exists or the write fails.
pub async fn prepare_collection(pool: &DbPool, collection: i64) -> Result<()> {
    let result = sqlx::query(r#"UPDATE "Collection" SET "IsJukebox" = 1 WHERE "Id" = ?"#)
        .bind(collection)
        .execute(pool)
        .await?;
    if result.rows_affected() == 0 {
        return Err(ViewerError::Invalid("Choose an existing collection."));
    }
    Ok(())
}

/// Find prepared collections which still need their first edition.
///
/// # Errors
/// Returns a storage error if the inventory cannot be read.
pub async fn unpublished_collections(pool: &DbPool) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar("SELECT Id FROM Collection c WHERE IsJukebox=1 AND NOT EXISTS (SELECT 1 FROM JukeboxEdition e WHERE e.CollectionId=c.Id) ORDER BY Name,Id")
        .fetch_all(pool).await?)
}

/// List published repertoires and the channels using them as their default.
///
/// # Errors
/// Returns a storage error if the edition inventory cannot be read.
pub async fn list_collections(pool: &DbPool) -> Result<Vec<JukeboxCollection>> {
    let rows=sqlx::query("SELECT e.CollectionId,e.AddonId,json_array_length(e.Document,'$.entries') AS Codes,b.ChannelId FROM JukeboxEdition e
        LEFT JOIN JukeboxViewerBinding b ON b.CollectionId=e.CollectionId ORDER BY e.CollectionId,b.ChannelId").fetch_all(pool).await?;
    let mut collections = BTreeMap::new();
    for row in rows {
        let collection_id = row.try_get("CollectionId")?;
        let c = collections
            .entry(collection_id)
            .or_insert(JukeboxCollection {
                collection_id,
                addon_id: row.try_get("AddonId")?,
                code_count: row.try_get("Codes")?,
                channels: vec![],
            });
        if let Some(channel) = row.try_get("ChannelId")? {
            c.channels.push(channel);
        }
    }
    Ok(collections.into_values().collect())
}

/// Read the channel’s saved default edition and moderation policy.
///
/// # Errors
/// Returns a storage error if the binding cannot be read.
pub async fn binding(pool: &DbPool, channel: i64) -> Result<Option<ViewerBinding>> {
    Ok(sqlx::query_as("SELECT e.AddonId AS addon_id,b.CollectionId AS collection_id,b.AutomaticApproval AS automatic_approval,b.CatalogueGraphicId AS catalogue_graphic_id,b.ShowRequestQr AS show_request_qr,b.RequestGraphicId AS request_graphic_id,b.RequestThemeAddonId AS request_theme_addon_id,b.RequestThemeKey AS request_theme_key
        FROM JukeboxViewerBinding b JOIN JukeboxEdition e USING(CollectionId) WHERE ChannelId=?").bind(channel).fetch_optional(pool).await?)
}

/// Attach a published edition to a channel after checking its playback capabilities.
///
/// # Errors
/// Rejects unavailable editions, unsupported profiles, incompatible workers and failed writes.
pub async fn bind(
    pool: &DbPool,
    channel: i64,
    collection: i64,
    addon_id: &str,
    automatic_approval: bool,
) -> Result<()> {
    bind_graphic(
        pool,
        channel,
        collection,
        addon_id,
        automatic_approval,
        ChannelGraphics::default(),
    )
    .await
}

/// Channel selection of editable on-air templates.
#[derive(Debug, Default)]
pub struct ChannelGraphics {
    pub catalogue: Option<i64>,
    pub request: Option<i64>,
    pub show_request_qr: bool,
    /// Add-on identity and key of the request-page theme; `None` keeps the built-in design.
    pub request_theme: Option<(String, String)>,
}

/// Bind an edition and an optional catalogue presentation in one transaction.
///
/// # Errors
/// Returns an error when the edition or selected graphics element is unavailable.
pub async fn bind_graphic(
    pool: &DbPool,
    channel: i64,
    collection: i64,
    addon_id: &str,
    automatic_approval: bool,
    graphics: ChannelGraphics,
) -> Result<()> {
    let settings = SqliteChannelRepository(pool.clone())
        .get_with_profile(channel)
        .await?;
    let profile = SqliteFfmpegProfileRepository(pool.clone())
        .get(settings.ffmpeg_profile_id)
        .await?;
    if !profile.transcode_video || profile.video_format == FFmpegProfileVideoFormat::Copy {
        return Err(ViewerError::Invalid(
            "Select a video encoding profile that can render the jukebox ticker.",
        ));
    }
    if settings.streaming_engine == StreamingEngine::Next
        && crate::next_engine::indexed_runtime::validate_jukebox_worker()
            .await
            .is_err()
    {
        return Err(ViewerError::Invalid(
            "Select a Next worker that reports jukebox playback.",
        ));
    }
    let mut tx = begin_write(pool).await?;
    let available:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM JukeboxEdition e JOIN AddonInstallation a USING(AddonId) WHERE e.CollectionId=? AND e.AddonId=? AND a.Enabled=1 AND e.ContentSha256=a.ContentSha256)")
        .bind(collection).bind(addon_id).fetch_one(&mut *tx).await?;
    if !available {
        return Err(ViewerError::Invalid(
            "Publish the collection with an enabled jukebox add-on first.",
        ));
    }
    for (id, marker) in [
        (graphics.catalogue, "{{ JukeboxCrawl }}"),
        (graphics.request, "; JukeboxRequest:"),
    ] {
        if let Some(id) = id {
            if !sqlx::query_scalar::<_, bool>("SELECT EXISTS(SELECT 1 FROM GraphicsElement WHERE Id=? AND Kind=2 AND instr(Config->>'$.template',?)>0)")
                .bind(id).bind(marker).fetch_one(&mut *tx).await? {
                return Err(ViewerError::Invalid("Select a compatible jukebox graphics element."));
            }
        }
    }
    if let Some((addon_id, key)) = &graphics.request_theme {
        themes::require(&mut tx, addon_id, key).await?;
    }
    let (theme_addon, theme_key) = graphics.request_theme.unzip();
    sqlx::query("INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES (?,?) ON CONFLICT(ChannelId) DO UPDATE SET CollectionId=excluded.CollectionId").bind(channel).bind(collection).execute(&mut *tx).await?;
    // The standalone QR is legacy: it can be turned off but not on. Attach the
    // request QR graphic through the channel's decoration instead.
    sqlx::query(
        "INSERT INTO JukeboxViewerBinding
         (ChannelId,CollectionId,AutomaticApproval,CatalogueGraphicId,ShowRequestQr,
          RequestGraphicId,RequestThemeAddonId,RequestThemeKey)
         VALUES (?1,?2,?3,?4,0,?6,?7,?8)
         ON CONFLICT(ChannelId) DO UPDATE SET CollectionId=excluded.CollectionId,
             AutomaticApproval=excluded.AutomaticApproval, CatalogueGraphicId=excluded.CatalogueGraphicId,
             ShowRequestQr=JukeboxViewerBinding.ShowRequestQr AND ?5,
             RequestGraphicId=excluded.RequestGraphicId, RequestThemeAddonId=excluded.RequestThemeAddonId,
             RequestThemeKey=excluded.RequestThemeKey",
    )
    .bind(channel)
    .bind(collection)
    .bind(automatic_approval)
    .bind(graphics.catalogue)
    .bind(graphics.show_request_qr)
    .bind(graphics.request)
    .bind(theme_addon)
    .bind(theme_key)
    .execute(&mut *tx)
    .await?;
    jukebox::request_refresh(&mut tx, channel).await?;
    tx.commit().await?;
    Ok(())
}

/// Withdraw the viewer and ticker for the channel while retaining its ledger.
///
/// # Errors
/// Returns a storage error if the binding or refresh intent cannot be updated.
pub async fn unbind(pool: &DbPool, channel: i64) -> Result<()> {
    let mut tx = begin_write(pool).await?;
    sqlx::query("DELETE FROM JukeboxViewerBinding WHERE ChannelId=?")
        .bind(channel)
        .execute(&mut *tx)
        .await?;
    jukebox::request_refresh(&mut tx, channel).await?;
    tx.commit().await?;
    Ok(())
}

// Block items carry the regular collection's identity on the materialized occurrence.
// Evaluate the half-open interval at the reader's clock (including encoder prefetch).
// An unrelated current Block source has no viewer edition. Before a first item
// exists, operators can inspect the channel's configured default.
macro_rules! active_edition_query {
    ($projection:literal, $suffix:literal) => { active_edition_query!($projection, "", $suffix) };
    ($projection:literal, $joins:literal, $suffix:literal) => { concat!($projection, " FROM PublishedJukeboxViewer v ", $joins, " WHERE v.ChannelId=?1 AND v.CollectionId=COALESCE((
    SELECT CASE WHEN pi.FillerKind=0 AND json_valid(pi.CollectionKey) THEN
        CASE WHEN json_extract(pi.CollectionKey,'$.CollectionType')=0 THEN COALESCE(json_extract(pi.CollectionKey,'$.CollectionId'),-1) ELSE -1 END ELSE -1 END
    FROM PlayoutItem pi JOIN Playout p ON p.Id=pi.PlayoutId
    WHERE p.ChannelId=?1 AND p.ScheduleKind=2 AND pi.Start<=?2 AND pi.Finish>?2
    ORDER BY pi.Start DESC,pi.Id DESC LIMIT 1),v.DefaultCollectionId)", $suffix) };
}

/// Read the optional output channel source independently of the TV guide's channel list.
///
/// # Errors
/// Returns a storage or decoding error if source identity or timing cannot be established.
pub async fn teletext_source(
    db: &mut SqliteConnection,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<ersatzrs_core::repositories::JukeboxTeletextSource>> {
    let bound:bool=sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM ChannelTeletextBinding b JOIN AddonInstallation a ON a.AddonId=b.AddonId AND a.Enabled=1
        WHERE b.Enabled=1 AND b.ChannelId=? AND EXISTS(SELECT 1 FROM json_each(a.ManifestJson,'$.capabilities') cap WHERE json_extract(cap.value,'$.id')=?))")
        .bind(channel).bind(ersatzrs_addon_contract::CAPABILITY_JUKEBOX_TELETEXT_CATALOG_V1).fetch_one(&mut *db).await?;
    if !bound {
        return Ok(None);
    }
    let clock = crate::repositories::common::encode_datetime(at);
    let version: Option<String> =
        sqlx::query_scalar(active_edition_query!("SELECT Generation", ""))
            .bind(channel)
            .bind(&clock)
            .fetch_optional(&mut *db)
            .await?;
    let boundary:Option<String>=sqlx::query_scalar("SELECT MIN(boundary) FROM (
        SELECT MIN(pi.Start) AS boundary FROM PlayoutItem pi JOIN Playout p ON p.Id=pi.PlayoutId WHERE p.ChannelId=?1 AND p.ScheduleKind=2 AND pi.Start>?2
        UNION ALL SELECT MIN(pi.Finish) AS boundary FROM PlayoutItem pi JOIN Playout p ON p.Id=pi.PlayoutId WHERE p.ChannelId=?1 AND p.ScheduleKind=2 AND pi.Start<=?2 AND pi.Finish>?2)")
        .bind(channel).bind(clock).fetch_one(db).await?;
    Ok(Some(ersatzrs_core::repositories::JukeboxTeletextSource {
        channel_id: channel,
        generation: version
            .map(|v| Uuid::parse_str(&v))
            .transpose()
            .map_err(|_| ViewerError::Unavailable)?,
        next_boundary: boundary
            .as_deref()
            .map(|s| crate::repositories::common::decode_datetime("jukebox block boundary", s))
            .transpose()?,
    }))
}
/// Match the official page producer's effective edition in the group review
/// transaction without loading private clip metadata into the planner.
pub(crate) async fn teletext_entry_count(
    db: &mut SqliteConnection,
    channel: i64,
) -> sqlx::Result<u16> {
    let count = sqlx::query_scalar(active_edition_query!(
        "SELECT json_array_length(v.Document, '$.entries')",
        ""
    ))
    .bind(channel)
    .bind(crate::repositories::common::encode_datetime(
        ersatzrs_time::Utc::now(),
    ))
    .fetch_optional(db)
    .await?;
    Ok(count.unwrap_or(0))
}

/// Provide only on-air code and public clip metadata to a selected text producer.
///
/// # Errors
/// Rejects missing channel authority, invalid edition data and database failures.
pub async fn teletext_catalog(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<ersatzrs_addon_contract::TeletextJukeboxCatalog>> {
    // Read-only transaction: the opted-in binding and its published edition must agree.
    let mut tx = pool.begin().await?;
    if teletext_source(&mut tx, channel, at).await?.is_none() {
        return Err(ViewerError::Unavailable);
    }
    let row = active_edition(&mut tx, channel, at).await?;
    let Some((_, _, json)) = row else {
        return Ok(None);
    };
    let edition: ViewerEdition = serde_json::from_str(&json)?;
    Ok(Some(ersatzrs_addon_contract::TeletextJukeboxCatalog {
        title: if edition.collection_name.is_empty() {
            edition.title
        } else {
            edition.collection_name
        },
        entries: edition
            .entries
            .into_iter()
            .map(|e| ersatzrs_addon_contract::TeletextJukeboxEntry {
                code: e.code,
                title: e.title,
                artist: e.artist,
            })
            .collect(),
    }))
}

/// Keep the viewer's receipt available while an unrelated block is on air.
///
/// # Errors
/// Returns a storage error if the channel binding cannot be checked.
pub async fn viewer_channel_enabled(pool: &DbPool, channel: i64) -> Result<bool> {
    Ok(sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM PublishedJukeboxViewer WHERE ChannelId=? AND CollectionId=DefaultCollectionId)").bind(channel).fetch_one(pool).await?)
}

/// Check whether a published collection supplies the ticker at a broadcast instant.
///
/// # Errors
/// Returns a storage error if the scheduled occurrence cannot be resolved.
pub async fn ticker_enabled_at(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<bool> {
    ticker_enabled_at_connection(&mut *pool.acquire().await?, channel, at).await
}
/// Inspect the same occurrence inside an unpublished playout transaction.
///
/// # Errors
/// Returns a storage error if the candidate occurrence cannot be resolved.
pub async fn ticker_enabled_at_connection(
    db: &mut SqliteConnection,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<bool> {
    let sql = active_edition_query!(
        "SELECT EXISTS(SELECT 1",
        "JOIN JukeboxChannelGraphics g ON g.CollectionId=v.CollectionId AND g.ChannelId=v.ChannelId",
        ")"
    );
    Ok(sqlx::query_scalar(sql)
        .bind(channel)
        .bind(crate::repositories::common::encode_datetime(at))
        .fetch_one(db)
        .await?)
}
#[derive(sqlx::FromRow)]
pub(crate) struct TickerSource {
    pub collection_id: i64,
    #[sqlx(json)]
    pub edition: ViewerEdition,
    pub element_id: i64,
    pub template: String,
    pub z_index: i32,
    pub request: Option<String>,
    pub packaged: bool,
    pub qr_id: Option<i64>,
}

/// Read the editable overlay and its active catalogue in one `SQLite` snapshot.
pub(crate) async fn ticker_source(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<TickerSource>> {
    let sql = active_edition_query!(
        "SELECT v.CollectionId AS collection_id,v.Document AS edition,g.Id AS element_id,g.Template AS template,g.ZIndex AS z_index,g.RequestTemplate AS request,g.Packaged AS packaged,g.QrId AS qr_id",
        "JOIN JukeboxChannelGraphics g ON g.CollectionId=v.CollectionId AND g.ChannelId=v.ChannelId",
        ""
    );
    Ok(sqlx::query_as(sql)
        .bind(channel)
        .bind(crate::repositories::common::encode_datetime(at))
        .fetch_optional(pool)
        .await?)
}

/// Operator-editable catalogue elements for the channel configuration form.
///
/// # Errors
/// Returns a storage error if graphics cannot be listed.
pub async fn catalogue_graphics(pool: &DbPool, request: bool) -> Result<Vec<(i64, String)>> {
    Ok(sqlx::query_as("SELECT Id,Name FROM GraphicsElement WHERE Kind=2 AND instr(Config->>'$.template',?)>0 ORDER BY Name,Id").bind(if request {"; JukeboxRequest:"} else {"{{ JukeboxCrawl }}"}).fetch_all(pool).await?)
}

pub(crate) async fn request_url(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<String>> {
    let edition: Option<Option<String>> = sqlx::query_scalar(active_edition_query!("SELECT s.Value",
        "JOIN JukeboxEdition e ON e.CollectionId=v.CollectionId LEFT JOIN AddonSetting s ON s.AddonId=e.AddonId AND s.Key='PUBLIC_BASE_URL'", ""))
        .bind(channel).bind(crate::repositories::common::encode_datetime(at)).fetch_optional(pool).await?;
    Ok(edition.and_then(|setting| {
        setting
            .as_deref()
            .or(default_viewer_base_url())
            .and_then(|base| public_request_url(base, channel))
    }))
}

pub(crate) fn public_request_url(base: &str, channel: i64) -> Option<String> {
    if channel <= 0 || base.len() > 900 {
        return None;
    }
    let mut url = url::Url::parse(base.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.has_host()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return None;
    }
    url.path_segments_mut()
        .ok()?
        .pop_if_empty()
        .extend(["jukebox", "watch", &channel.to_string()]);
    Some(url.into())
}

#[cfg(test)]
pub(crate) async fn on_air_code(
    pool: &DbPool,
    channel_id: i64,
    collection_id: i64,
    now_ms: i64,
) -> Result<Option<String>> {
    Ok(on_air_request(pool, channel_id, collection_id, now_ms)
        .await?
        .map(|(code, _, _, _)| code))
}

pub(crate) async fn on_air_request(
    pool: &DbPool,
    channel_id: i64,
    collection_id: i64,
    now_ms: i64,
) -> Result<Option<(String, String, String, i64)>> {
    Ok(sqlx::query_as(
        "SELECT n.Code,n.Artist,n.Title,?3-n.StartMs FROM JukeboxOnAirRequest n JOIN JukeboxRequest r ON r.Id=n.RequestId
         WHERE n.ChannelId=?1 AND n.CollectionId=?2 AND n.StartMs<=?3
             AND n.StartMs + n.DurationMs > ?3
             AND r.State NOT IN ('Cancelled','Rejected','Expired')
         ORDER BY n.StartMs DESC LIMIT 1",
    )
    .bind(channel_id)
    .bind(collection_id)
    .bind(now_ms)
    .fetch_optional(pool)
    .await?)
}

/// Check ticker availability on the channel now.
///
/// # Errors
/// Returns a storage error if the active occurrence cannot be resolved.
pub async fn ticker_enabled(pool: &DbPool, channel: i64) -> Result<bool> {
    ticker_enabled_at(pool, channel, ersatzrs_time::Utc::now()).await
}

async fn active_edition(
    db: &mut SqliteConnection,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<(i64, bool, String)>> {
    let sql = active_edition_query!("SELECT CollectionId,AutomaticApproval,Document", "");
    Ok(sqlx::query_as(sql)
        .bind(channel)
        .bind(crate::repositories::common::encode_datetime(at))
        .fetch_optional(db)
        .await?)
}

/// Resolve the published repertoire for an output frame or an editor-supplied instant.
///
/// # Errors
/// Returns an error if the scheduled collection or saved edition cannot be read.
pub async fn published_catalog_at(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) -> Result<Option<ViewerEdition>> {
    let row = active_edition(&mut *pool.acquire().await?, channel, at).await?;
    Ok(row
        .map(|(_, _, doc)| serde_json::from_str(&doc))
        .transpose()?)
}
/// Check whether the channel has an active published viewer edition.
///
/// # Errors
/// Returns a storage error if the active occurrence cannot be resolved.
pub async fn viewer_available(pool: &DbPool, channel: i64) -> Result<bool> {
    Ok(
        sqlx::query_scalar(active_edition_query!("SELECT EXISTS(SELECT 1", ")"))
            .bind(channel)
            .bind(crate::repositories::common::encode_datetime(
                ersatzrs_time::Utc::now(),
            ))
            .fetch_one(pool)
            .await?,
    )
}

/// Read the edition currently available to viewers.
///
/// # Errors
/// Returns a storage or decoding error if the active edition cannot be read.
pub async fn published_catalog(pool: &DbPool, channel: i64) -> Result<Option<ViewerEdition>> {
    published_catalog_at(pool, channel, ersatzrs_time::Utc::now()).await
}

/// Resolve the displayed code and current channel moderation policy under the
/// same writer lock used for queue admission, so stale forms cannot change clips.
///
/// # Errors
/// Rejects stale editions, unknown codes and unavailable channels before admission.
pub async fn submit_code(
    pool: &DbPool,
    channel: i64,
    generation: &str,
    code: &str,
    requester: &str,
    nonce: Uuid,
) -> Result<SubmitOutcome> {
    let mut tx = begin_write(pool).await?;
    let now = ersatzrs_time::Utc::now();
    let (collection, automatic, json) = active_edition(&mut tx, channel, now)
        .await?
        .ok_or(ViewerError::Unavailable)?;
    let doc: ViewerEdition = serde_json::from_str(&json)?;
    if doc.generation != generation {
        return Err(ViewerError::Changed);
    }
    let clip = doc
        .entries
        .iter()
        .find(|e| e.code == code)
        .ok_or(ViewerError::Invalid(
            "This code is not in the published collection.",
        ))?;
    let admission = if automatic {
        Admission::AutoApprove
    } else {
        Admission::Moderate
    };
    let submission = Submission {
        channel_id: channel,
        source_id: VIEWER_SOURCE.into(),
        media_item_id: clip.media_item_id,
        requester_id: requester.into(),
        idempotency_key: format!("{requester}.{nonce}"),
    };
    let outcome =
        jukebox::submit_in_transaction(&mut tx, &submission, admission, now, Some(collection))
            .await?;
    tx.commit().await?;
    Ok(outcome)
}

/// Private request details shown to the submitting browser.
#[derive(Debug)]
pub struct ViewerReceipt {
    pub request: ersatzrs_domain::jukebox::VideoRequest,
    pub title: String,
    pub scheduled_start: Option<ersatzrs_time::DateTime<ersatzrs_time::Utc>>,
    pub retrying: bool,
    pub cooldown_left: ersatzrs_time::Duration,
}

/// Read the requesting browser's receipt and wait reason from a single snapshot.
///
/// # Errors
/// Returns a storage error if the request or its scheduling state cannot be read.
pub async fn receipt(
    pool: &DbPool,
    channel: i64,
    id: i64,
    requester: &str,
) -> Result<Option<ViewerReceipt>> {
    let now = ersatzrs_time::Utc::now();
    jukebox::expire_due(pool, channel, now).await?;
    // Read-only transaction keeps the receipt, edition policy and recent starts consistent.
    let mut tx = pool.begin().await?;
    let row = sqlx::query(
        "SELECT r.*, COALESCE((SELECT NULLIF(m.Title, '') FROM MusicVideoMetadata m
        WHERE m.MusicVideoId=r.MediaItemId ORDER BY m.Id LIMIT 1), CAST(r.MediaItemId AS TEXT)) AS Title
        FROM JukeboxRequest r WHERE r.ChannelId=? AND r.Id=? AND r.SourceId=? AND r.RequesterId=?",
    )
    .bind(channel)
    .bind(id)
    .bind(VIEWER_SOURCE)
    .bind(requester)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        return Ok(None);
    };
    let request = jukebox::decode(&row)?;
    let scheduled_start = row
        .try_get::<Option<&str>, _>("ScheduledStart")?
        .map(|s| crate::repositories::common::decode_datetime("jukebox scheduled start", s))
        .transpose()?;
    let accepted = request.state == ersatzrs_domain::jukebox::RequestState::Accepted;
    let retrying = accepted && row.try_get::<i64, _>("SchedulingAttempts")? > 0;
    let mut cooldown_left = ersatzrs_time::Duration::zero();
    if let Some(collection) = row
        .try_get::<Option<i64>, _>("JukeboxCollectionId")?
        .filter(|_| {
            !retrying
                && (accepted
                    || scheduled_start.is_some_and(|at| at > now)
                        && request.state == ersatzrs_domain::jukebox::RequestState::Queued)
        })
    {
        let policy = crate::jukebox_cooldowns::load(&mut tx, collection)
            .await?
            .effective(Some(request.media_item_id));
        cooldown_left = jukebox::preservation::cooldown_remaining(
            &mut tx,
            channel,
            request.media_item_id,
            Some(id),
            now,
            policy,
        )
        .await?;
    }
    tx.commit().await?;
    Ok(Some(ViewerReceipt {
        request,
        title: row.try_get("Title")?,
        scheduled_start,
        retrying,
        cooldown_left,
    }))
}

/// One of the requesting browser's recent requests on this channel.
#[derive(Debug)]
pub struct ViewerHistoryEntry {
    pub request: ersatzrs_domain::jukebox::VideoRequest,
    pub scheduled_start: Option<ersatzrs_time::DateTime<ersatzrs_time::Utc>>,
}

/// List the requesting browser's newest requests created since `since`.
///
/// # Errors
/// Returns a storage error if the ledger cannot be read.
pub async fn viewer_history(
    pool: &DbPool,
    channel: i64,
    requester: &str,
    since: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
    limit: i64,
) -> Result<Vec<ViewerHistoryEntry>> {
    let rows = sqlx::query(
        "SELECT r.* FROM JukeboxRequest r
        WHERE r.ChannelId=? AND r.SourceId=? AND r.RequesterId=? AND r.CreatedAt>=?
        ORDER BY r.Id DESC LIMIT ?",
    )
    .bind(channel)
    .bind(VIEWER_SOURCE)
    .bind(requester)
    .bind(crate::repositories::common::encode_datetime(since))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    rows.iter()
        .map(|row| {
            Ok(ViewerHistoryEntry {
                request: jukebox::decode(row)?,
                scheduled_start: row
                    .try_get::<Option<&str>, _>("ScheduledStart")?
                    .map(|s| {
                        crate::repositories::common::decode_datetime("jukebox scheduled start", s)
                    })
                    .transpose()?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn video(id: i64) -> CatalogVideo {
        CatalogVideo {
            media_item_id: id,
            title: format!("Video {id}"),
            artist: String::new(),
            duration_ms: 1000,
        }
    }
    fn codes(rows: &[(&str, i64)]) -> Vec<Assignment> {
        rows.iter()
            .map(|(code, id)| Assignment {
                code: (*code).into(),
                media_item_id: *id,
            })
            .collect()
    }
    fn proposal(rows: &[(&str, i64)]) -> Proposal {
        Proposal {
            title: "Jukebox".into(),
            prompt: "Choose a video".into(),
            entries: codes(rows),
        }
    }
    #[test]
    fn edition_accepts_both_limits_and_preserves_every_retained_assignment() {
        let catalog = [video(5), video(11)];
        let previous = codes(&[("999", 11), ("001", 3)]);
        let doc = edition(
            proposal(&[("999", 11), ("001", 5)]),
            &catalog,
            &previous,
            &[],
        )
        .unwrap();
        assert_eq!(doc.entries[0].code, "001");
        assert_eq!(doc.entries[1].title, "Video 11");
        for invalid in [
            [("999", 5), ("001", 11)],
            [("001", 5), ("001", 11)],
            [("000", 5), ("999", 11)],
            [("01", 5), ("999", 11)],
            [("1000", 5), ("999", 11)],
            [("001", 3), ("999", 11)],
            [("001", 5), ("999", 5)],
        ] {
            assert!(edition(proposal(&invalid), &catalog, &previous, &[]).is_err());
        }
    }
}
