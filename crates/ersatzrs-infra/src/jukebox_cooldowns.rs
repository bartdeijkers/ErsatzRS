//! Resolve and edit repeat intervals for one jukebox collection (ADR 0143).
use crate::{
    db::{begin_write, DbPool},
    jukebox_viewer::ViewerError,
};
use ersatzrs_addon_contract::{
    parse_jukebox_cooldown_minutes, ARTIST_COOLDOWN_MINUTES_KEY, CAPABILITY_JUKEBOX_VIEWER_V1,
    VIDEO_COOLDOWN_MINUTES_KEY,
};
use ersatzrs_core::scheduling::jukebox::JukeboxCooldowns;
use sqlx::SqliteConnection;
use std::collections::BTreeMap;

pub use ersatzrs_addon_contract::MAX_JUKEBOX_COOLDOWN_MINUTES as MAX_MINUTES;

/// Sparse policy for one repertoire. Missing values inherit, including when
/// rendering the effective values for clips without an explicit override.
#[derive(Debug, Default)]
pub struct CollectionCooldowns {
    pub addon_video: Option<u32>,
    pub addon_artist: Option<u32>,
    pub collection_video: Option<u32>,
    pub collection_artist: Option<u32>,
    pub items: BTreeMap<i64, u32>,
}

impl CollectionCooldowns {
    /// Resolve both independent intervals using their respective precedence.
    #[must_use]
    pub fn effective(&self, media: Option<i64>) -> JukeboxCooldowns {
        let defaults = JukeboxCooldowns::default();
        JukeboxCooldowns {
            video_minutes: media
                .and_then(|id| self.items.get(&id).copied())
                .or(self.collection_video)
                .or(self.addon_video)
                .unwrap_or(defaults.video_minutes),
            artist_minutes: self
                .collection_artist
                .or(self.addon_artist)
                .unwrap_or(defaults.artist_minutes),
        }
    }
}

/// Read the settings inside an existing scheduling or admin transaction.
/// Add-on values are taken only from integer definitions of the selected
/// enabled producer. Adapter-only catalogues have no edition or overrides.
///
/// # Errors
/// Returns an error when the persisted settings cannot be read.
pub async fn load(
    db: &mut SqliteConnection,
    collection: i64,
) -> Result<CollectionCooldowns, sqlx::Error> {
    let mut policy = CollectionCooldowns::default();
    let edition: Option<(Option<u32>, Option<u32>, String)> = sqlx::query_as(
        "SELECT VideoCooldownMinutes, ArtistCooldownMinutes, AddonId
         FROM JukeboxEdition WHERE CollectionId=?",
    )
    .bind(collection)
    .fetch_optional(&mut *db)
    .await?;
    let Some((video, artist, producer)) = edition else {
        return Ok(policy);
    };
    policy.collection_video = video;
    policy.collection_artist = artist;

    for setting in producer_settings(db, Some(&producer)).await? {
        let value = setting.minutes();
        if setting.key == VIDEO_COOLDOWN_MINUTES_KEY {
            policy.addon_video = value;
        } else {
            policy.addon_artist = value;
        }
    }

    let items: Vec<(i64, u32)> = sqlx::query_as(
        "SELECT MediaItemId, VideoCooldownMinutes FROM JukeboxItemCooldown WHERE CollectionId=?",
    )
    .bind(collection)
    .fetch_all(db)
    .await?;
    policy.items = items.into_iter().collect();
    Ok(policy)
}

#[derive(sqlx::FromRow)]
struct ProducerSetting {
    key: String,
    integer_kind: bool,
    value: Option<String>,
}

impl ProducerSetting {
    fn minutes(&self) -> Option<u32> {
        self.value
            .as_deref()
            .and_then(parse_jukebox_cooldown_minutes)
    }

    fn invalid(&self) -> bool {
        !self.integer_kind || (self.value.is_some() && self.minutes().is_none())
    }
}

async fn producer_settings(
    db: &mut SqliteConnection,
    producer: Option<&str>,
) -> Result<Vec<ProducerSetting>, sqlx::Error> {
    sqlx::query_as(
        "SELECT d.value->>'$.key' AS key, d.value->>'$.kind'='integer' AS integer_kind,
                CASE WHEN d.value->>'$.kind'='integer'
                     THEN COALESCE(s.Value,d.value->>'$.default') END AS value
         FROM AddonInstallation a JOIN json_each(a.ManifestJson,'$.settings') d
         LEFT JOIN AddonSetting s ON s.AddonId=a.AddonId AND s.Key=d.value->>'$.key'
         WHERE a.Enabled=1 AND json_valid(a.ManifestJson) AND (?1 IS NULL OR a.AddonId=?1)
           AND d.type='object'
           AND d.value->>'$.key' IN (?2,?3)
           AND EXISTS (SELECT 1 FROM json_each(a.ManifestJson,'$.capabilities') cap
                       WHERE cap.type='object' AND cap.value->>'$.id'=?4)",
    )
    .bind(producer)
    .bind(VIDEO_COOLDOWN_MINUTES_KEY)
    .bind(ARTIST_COOLDOWN_MINUTES_KEY)
    .bind(CAPABILITY_JUKEBOX_VIEWER_V1)
    .fetch_all(db)
    .await
}

/// Report settings whose effective add-on value cannot be used as a cooldown.
pub(crate) async fn invalid_producer_settings(pool: &DbPool) -> Result<i64, sqlx::Error> {
    let settings = producer_settings(&mut *pool.acquire().await?, None).await?;
    Ok(settings
        .iter()
        .filter(|setting| setting.invalid())
        .count()
        .try_into()
        .unwrap_or(i64::MAX))
}

/// Load the editor's effective intervals and their sources at one snapshot.
///
/// # Errors
/// Returns a storage error when the snapshot cannot be read.
pub async fn for_editor(
    pool: &DbPool,
    collection: i64,
) -> Result<CollectionCooldowns, sqlx::Error> {
    // Read-only transaction: render collection, add-on and item values together.
    let mut tx = pool.begin().await?;
    let policy = load(&mut tx, collection).await?;
    tx.commit().await?;
    Ok(policy)
}

fn validate_minutes(minutes: Option<u32>) -> Result<(), ViewerError> {
    if minutes.is_some_and(|minutes| minutes > MAX_MINUTES) {
        return Err(ViewerError::Invalid("Invalid jukebox cooldown interval."));
    }
    Ok(())
}

/// Save the two collection overrides only if both still match the form.
///
/// # Errors
/// Rejects invalid intervals, stale values, stale editions or failed writes.
pub async fn save_collection(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    expected: (Option<u32>, Option<u32>),
    desired: (Option<u32>, Option<u32>),
) -> Result<(), ViewerError> {
    validate_minutes(desired.0)?;
    validate_minutes(desired.1)?;
    let mut tx = begin_write(pool).await?;
    let updated = sqlx::query(
        "UPDATE JukeboxEdition SET VideoCooldownMinutes=?, ArtistCooldownMinutes=?
         WHERE CollectionId=? AND Generation=?
           AND VideoCooldownMinutes IS ? AND ArtistCooldownMinutes IS ?",
    )
    .bind(desired.0)
    .bind(desired.1)
    .bind(collection)
    .bind(generation)
    .bind(expected.0)
    .bind(expected.1)
    .execute(&mut *tx)
    .await?;
    if updated.rows_affected() != 1 {
        return Err(ViewerError::Changed);
    }
    tx.commit().await?;
    Ok(())
}

/// Set or clear one published member's override, checking the displayed
/// generation, media identity, and previous value under the same write lock.
///
/// # Errors
/// Rejects invalid intervals, stale edits, missing members or failed writes.
pub async fn save_item(
    pool: &DbPool,
    collection: i64,
    generation: &str,
    media_id: i64,
    expected: Option<u32>,
    desired: Option<u32>,
) -> Result<(), ViewerError> {
    validate_minutes(desired)?;
    let mut tx = begin_write(pool).await?;
    let current: Option<Option<u32>> = sqlx::query_scalar(
        "SELECT i.VideoCooldownMinutes FROM JukeboxEdition e
         LEFT JOIN JukeboxItemCooldown i ON i.CollectionId=e.CollectionId AND i.MediaItemId=?1
         WHERE e.CollectionId=?2 AND e.Generation=?3
           AND EXISTS (SELECT 1 FROM json_each(e.Document,'$.entries') entry
                       WHERE entry.value->>'$.media_item_id'=?1)
           AND EXISTS (SELECT 1 FROM CollectionItem c
                       WHERE c.CollectionId=e.CollectionId AND c.MediaItemId=?1)",
    )
    .bind(media_id)
    .bind(collection)
    .bind(generation)
    .fetch_optional(&mut *tx)
    .await?;
    if current != Some(expected) {
        return Err(ViewerError::Changed);
    }
    if let Some(minutes) = desired {
        sqlx::query(
            "INSERT INTO JukeboxItemCooldown(CollectionId,MediaItemId,VideoCooldownMinutes)
             VALUES (?,?,?) ON CONFLICT(CollectionId,MediaItemId)
             DO UPDATE SET VideoCooldownMinutes=excluded.VideoCooldownMinutes",
        )
        .bind(collection)
        .bind(media_id)
        .bind(minutes)
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query("DELETE FROM JukeboxItemCooldown WHERE CollectionId=? AND MediaItemId=?")
            .bind(collection)
            .bind(media_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(())
}
