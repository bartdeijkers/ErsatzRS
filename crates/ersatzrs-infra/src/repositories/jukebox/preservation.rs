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

/// Check the request's original collection under the playout writer lock.
pub(crate) async fn eligible_claim(
    db: &mut SqliteConnection,
    channel: i64,
    request: i64,
    item: &ersatzrs_domain::PlayoutItem,
) -> Result<bool> {
    let duration: Option<String> = sqlx::query_scalar(
        r#"SELECT c."Duration" FROM "JukeboxRequestCatalog" c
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
    Ok(duration.is_some_and(|text| {
        crate::repositories::common::decode_duration_text(&text).num_milliseconds() > 0
    }))
}

/// Re-evaluate the proposed start after all rows including decorations have
/// been written. The reservation and event roll back with an invalid timeline.
pub(crate) async fn validate_cooldown(
    db: &mut SqliteConnection,
    channel: i64,
    item: &ersatzrs_domain::PlayoutItem,
) -> Result<()> {
    use ersatzrs_core::repositories::jukebox::{DefaultJukeboxPolicy, JukeboxPolicy};
    let (video, artist): (Option<String>, Option<String>) = sqlx::query_as(
        r#"WITH recent AS (
            SELECT pi."Start" AS start, pi."MediaItemId" AS media FROM "PlayoutItem" pi
            JOIN "Playout" p ON p."Id"=pi."PlayoutId" WHERE p."ChannelId"=?1
              AND pi."Start" BETWEEN ?2 AND ?3 AND pi."JukeboxRequestId" IS NOT ?4
        )
        SELECT MAX(CASE WHEN media=?5 THEN start END),
               MAX(CASE WHEN EXISTS (
                   SELECT 1 FROM "JukeboxArtistCredit" other
                   JOIN "JukeboxArtistCredit" requested ON requested."ArtistKey"=other."ArtistKey"
                   WHERE requested."MediaItemId"=?5 AND other."MediaItemId"=recent.media)
                   THEN start END)
        FROM recent"#,
    )
    .bind(channel)
    .bind(encode_datetime(
        item.start - ersatzrs_time::Duration::hours(1),
    ))
    .bind(encode_datetime(item.start))
    .bind(item.jukebox_request_id)
    .bind(item.media_item_id)
    .fetch_one(db)
    .await
    .repository()?;
    let timestamp = |value: Option<String>| {
        value
            .as_deref()
            .map(|s| decode_datetime("jukebox cooldown start", s))
            .transpose()
    };
    if DefaultJukeboxPolicy
        .earliest_repeat(timestamp(video)?, timestamp(artist)?)
        .is_some_and(|earliest| earliest > item.start)
    {
        return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
            "jukebox_cooldown_changed".into(),
        ));
    }
    Ok(())
}
