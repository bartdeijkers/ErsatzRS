use super::{decode_datetime, encode_datetime, DbPool, SqlxResultExt};
use ersatzrs_core::repositories::Result;
use ersatzrs_time::{DateTime, Utc};
use sqlx::SqliteConnection;

/// The refresh can resume at the programme containing the last reserved item,
/// including its rolls. A channel can be disabled after making a reservation.
pub(crate) async fn prepare_refresh(
    pool: &DbPool,
    channel: i64,
    now: DateTime<Utc>,
    request: &mut ersatzrs_core::scheduling::PlayoutBuildRequest,
) -> Result<Option<DateTime<Utc>>> {
    use ersatzrs_core::scheduling::{PlayoutBuildMode, PlayoutPreservation};
    if request.mode != PlayoutBuildMode::Refresh {
        return Ok(None);
    }
    let (enabled, last): (bool,Option<String>) = sqlx::query_as(r#"SELECT
        EXISTS(SELECT 1 FROM "JukeboxChannel" WHERE "ChannelId"=?),
        (SELECT MAX(p."Start") FROM "JukeboxRequest" r JOIN "PlayoutItem" p ON p."Id"=r."PlayoutItemId"
         WHERE r."ChannelId"=? AND r."State" IN ('Queued','Playing') AND p."Finish">?)"#)
        .bind(channel).bind(channel).bind(encode_datetime(now)).fetch_one(pool).await.repository()?;
    let floor = match last {
        Some(start) => Some(decode_datetime("reserved jukebox start", &start)?.max(now)),
        None if enabled => Some(now),
        None => None,
    };
    if floor.is_some() {
        request.preservation = PlayoutPreservation::KeepCurrent;
    }
    Ok(floor)
}

/// Count already committed requests before and immediately after the scheduler
/// removes old rows. A stale build must roll back before writing its new future.
pub(crate) async fn reserved_count(
    db: &mut SqliteConnection,
    playout: i64,
    now: &str,
) -> Result<i64> {
    sqlx::query_scalar(r#"SELECT COUNT(*) FROM "PlayoutItem" p JOIN "JukeboxRequest" r ON r."Id"=p."JukeboxRequestId"
        WHERE p."PlayoutId"=? AND p."JukeboxRequestId" IS NOT NULL AND p."Finish">?
          AND r."State" IN ('Queued','Playing')"#)
        .bind(playout).bind(now).fetch_one(db).await.repository()
}

/// Retire elapsed votes whose occurrence was pruned. A playback receipt can
/// arrive after the planned finish, so leave a still-linked occurrence alone.
/// Several votes may share the same item and only the lead owns its request ID.
pub(crate) async fn retire_pruned_votes(
    db: &mut SqliteConnection,
    channel: i64,
    now: &str,
) -> Result<()> {
    sqlx::query(
        r#"UPDATE "JukeboxRequest"
        SET "State"='Failed', "Reason"='completion_unconfirmed', "UpdatedAt"=?2
        WHERE "ChannelId"=?1 AND "State" IN ('Queued','Playing')
          AND julianday("ScheduledFinish") <= julianday(?2)
          AND NOT EXISTS (
              SELECT 1 FROM "PlayoutItem" p
              WHERE p."Id"="JukeboxRequest"."PlayoutItemId"
                AND p."MediaItemId"="JukeboxRequest"."MediaItemId"
                AND p."JukeboxRequestId" IS NOT NULL
          )"#,
    )
    .bind(channel)
    .bind(now)
    .execute(db)
    .await
    .repository()?;
    Ok(())
}

/// Check the request's original collection under the playout writer lock.
pub(crate) async fn eligible_collection(
    db: &mut SqliteConnection,
    channel: i64,
    request: i64,
    item: &ersatzrs_domain::PlayoutItem,
) -> Result<Option<i64>> {
    let row: Option<(i64, String)> = sqlx::query_as(
        r#"SELECT c."CollectionId",c."Duration" FROM "JukeboxRequestCatalog" c
        JOIN "JukeboxRequest" r ON r."Id"=c."RequestId"
        WHERE r."ChannelId"=?1 AND r."Id"=?2 AND c."MediaItemId"=?3 AND
          CASE WHEN ?4 IS NULL THEN r."JukeboxCollectionId" IS NULL
               WHEN json_valid(?4) THEN json_extract(?4,'$.CollectionType')=0
                  AND json_extract(?4,'$.CollectionId')=c."CollectionId"
               ELSE 0 END"#,
    )
    .bind(channel)
    .bind(request)
    .bind(item.media_item_id)
    .bind(&item.collection_key)
    .fetch_optional(db)
    .await
    .repository()?;
    Ok(row.and_then(|(id, duration)| {
        (crate::repositories::common::decode_duration_text(&duration).num_milliseconds() > 0)
            .then_some(id)
    }))
}

pub(crate) const COOLDOWN_CHANGED: &str = "jukebox_cooldown_changed";

/// Re-evaluate the proposed start after all rows including decorations have
/// been written. The reservation and event roll back with an invalid timeline.
pub(crate) async fn validate_cooldown(
    db: &mut SqliteConnection,
    channel: i64,
    item: &ersatzrs_domain::PlayoutItem,
    cooldowns: ersatzrs_core::scheduling::jukebox::JukeboxCooldowns,
) -> Result<()> {
    if !cooldown_permits(
        db,
        channel,
        item.media_item_id,
        item.jukebox_request_id,
        item.start,
        cooldowns,
    )
    .await?
    {
        return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
            COOLDOWN_CHANGED.into(),
        ));
    }
    Ok(())
}

pub(crate) async fn cooldown_permits(
    db: &mut SqliteConnection,
    channel: i64,
    media_id: i64,
    request_id: Option<i64>,
    start: DateTime<Utc>,
    cooldowns: ersatzrs_core::scheduling::jukebox::JukeboxCooldowns,
) -> Result<bool> {
    Ok(
        cooldown_remaining(db, channel, media_id, request_id, start, cooldowns).await?
            == ersatzrs_time::Duration::zero(),
    )
}

pub(crate) async fn cooldown_remaining(
    db: &mut SqliteConnection,
    channel: i64,
    media_id: i64,
    request_id: Option<i64>,
    start: DateTime<Utc>,
    cooldowns: ersatzrs_core::scheduling::jukebox::JukeboxCooldowns,
) -> Result<ersatzrs_time::Duration> {
    let (video, artist): (Option<String>, Option<String>) = sqlx::query_as(
        r#"WITH recent AS (
            SELECT pi."Start" AS start, pi."MediaItemId" AS media FROM "PlayoutItem" pi
            JOIN "Playout" p ON p."Id"=pi."PlayoutId" WHERE p."ChannelId"=?1
              AND pi."Start" BETWEEN ?2 AND ?3 AND pi."JukeboxRequestId" IS NOT ?4
        ), video_starts AS (
            SELECT start FROM recent WHERE media=?5
            UNION ALL SELECT "Start" FROM "JukeboxLastVideoStart"
              WHERE "ChannelId"=?1 AND "MediaItemId"=?5 AND "Start" BETWEEN ?2 AND ?3
        ), requested_artists AS (
            SELECT "ArtistKey" FROM "JukeboxArtistCredit" WHERE "MediaItemId"=?5
        ), artist_starts AS (
            SELECT recent.start FROM recent JOIN "JukeboxArtistCredit" c ON c."MediaItemId"=recent.media
              WHERE c."ArtistKey" IN requested_artists
            UNION ALL SELECT "Start" FROM "JukeboxLastArtistStart"
              WHERE "ChannelId"=?1 AND "ArtistKey" IN requested_artists AND "Start" BETWEEN ?2 AND ?3
        )
        SELECT (SELECT MAX(start) FROM video_starts), (SELECT MAX(start) FROM artist_starts)"#,
    )
    .bind(channel)
    .bind(encode_datetime(start.checked_sub_signed(cooldowns.lookback()).unwrap_or(DateTime::MIN_UTC)))
    .bind(encode_datetime(start))
    .bind(request_id)
    .bind(media_id)
    .fetch_one(db)
    .await
    .repository()?;
    let timestamp = |value: Option<String>| {
        value
            .as_deref()
            .map(|s| decode_datetime("jukebox cooldown start", s))
            .transpose()
    };
    Ok(cooldowns.remaining(start, timestamp(video)?, timestamp(artist)?))
}
