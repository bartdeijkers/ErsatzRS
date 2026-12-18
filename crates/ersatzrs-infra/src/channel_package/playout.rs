//! First publication of a package uses a normal ordered playlist and Classic
//! schedule. Persist ownership before asking the scheduler to build. Only the
//! job's final transaction may expose the result to viewers (ADR 0152).

use crate::db::{begin_write, DbPool};
use crate::maintenance::run_requested_playout_build;
use crate::repositories::common::encode_datetime;
use ersatzrs_core::locking::EntityLocker;
use ersatzrs_core::scheduling::{PlayoutBuildMode, PlayoutBuildRequest};
use ersatzrs_time::Utc;
use sqlx::{Row as _, SqliteConnection};

mod refresh;
mod stage;
pub use refresh::refresh;
pub(super) use stage::recover_initial;

/// Redacted import diagnostics, independent of the database or provider.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum BuildError {
    #[error("package or channel programming changed")]
    Conflict,
    #[error("package has no complete playable selection")]
    NoPlayableItems,
    #[error("playout is locked")]
    Busy,
    #[error("package playout did not produce the expected lineup")]
    Failed,
    #[error("channel package storage unavailable")]
    Storage,
}

impl From<sqlx::Error> for BuildError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

/// Build one disabled channel from scanned remote streams, in feed order.
/// A retry can resume only the same unactivated playlist. Never reset a live
/// lineup, or adopt an existing playout by channel number or display name.
///
/// # Errors
/// Returns a conflict for a stale revision or local edits, or a redacted
/// readiness, contention, scheduling or persistence failure.
pub async fn build(
    pool: &DbPool,
    locker: &EntityLocker,
    channel_id: i64,
    sha256: &str,
    media_ids: &[i64],
) -> Result<i64, BuildError> {
    if media_ids.is_empty() {
        return Err(BuildError::NoPlayableItems);
    }
    let mut tx = begin_write(pool).await?;
    let id = stage::prepare(&mut tx, channel_id, sha256, media_ids).await?;
    let expected = pending(&mut tx, channel_id, id).await?;
    if expected != media_ids {
        return Err(BuildError::Conflict);
    }
    let ready = match delivery(&mut tx, id, media_ids).await {
        Ok(()) => true,
        Err(BuildError::Failed) => false,
        Err(error) => return Err(error),
    };
    // Continue appends to expired rows, leaving the old first rotation in
    // place. An approved update can use the normal checkpoint-checked
    // Classic Refresh on a fully expired timeline. Never use Reset here.
    let expired: bool = !ready
        && sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackage" p WHERE p."ChannelId"=?
              AND (p."PendingArchive" IS NOT NULL OR p."IsRemote"=1))
           AND COALESCE((SELECT MAX("Finish") FROM "PlayoutItem" WHERE "PlayoutId"=?)<=?,0)"#,
        )
        .bind(channel_id)
        .bind(id)
        .bind(encode_datetime(Utc::now()))
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    if !ready {
        let mode = if expired {
            PlayoutBuildMode::Refresh
        } else {
            PlayoutBuildMode::Continue
        };
        let request = PlayoutBuildRequest::new(id, mode);
        if !Box::pin(run_requested_playout_build(
            pool,
            locker,
            request,
            Utc::now(),
            None,
        ))
        .await
        .map_err(|_| BuildError::Failed)?
        {
            return Err(BuildError::Busy);
        }
        let mut connection = pool.acquire().await?;
        delivery(&mut connection, id, media_ids).await?;
    }
    Ok(id)
}

/// Enable the new channel and its guide only in the worker's final write
/// transaction, alongside its own source-generation and completion checks.
///
/// # Errors
/// Roll back the transaction on error. Local scheduling changes or a lost
/// active interval between the scheduler commit and activation fail closed.
pub async fn activate(
    conn: &mut SqliteConnection,
    channel_id: i64,
    playout_id: i64,
) -> Result<(), BuildError> {
    let ids = pending(conn, channel_id, playout_id).await?;
    delivery(conn, playout_id, &ids).await?;
    sqlx::query(r#"UPDATE "ChannelPackagePlayout" SET "Activated" = 1 WHERE "ChannelId" = ?"#)
        .bind(channel_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query(r#"UPDATE "Channel" SET "IsEnabled" = 1, "ShowInEpg" = 1 WHERE "Id" = ?"#)
        .bind(channel_id)
        .execute(conn)
        .await?;
    Ok(())
}

async fn pending(
    conn: &mut SqliteConnection,
    channel_id: i64,
    id: i64,
) -> Result<Vec<i64>, BuildError> {
    let (playout, playlist, expected) = owned(conn, channel_id, false).await?;
    if playout != id {
        return Err(BuildError::Conflict);
    }
    validate_items(conn, playlist, &expected).await?;
    Ok(expected)
}

async fn owned(
    conn: &mut SqliteConnection,
    channel_id: i64,
    activated: bool,
) -> Result<(i64, i64, Vec<i64>), BuildError> {
    let (playout, playlist, ordered): (i64, i64, String) = sqlx::query_as(
        r#"SELECT o."PlayoutId", o."PlaylistId", o."OrderedMedia"
           FROM "ChannelPackagePlayout" o
           JOIN "Channel" c ON c."Id" = o."ChannelId"
           JOIN "Playout" p ON p."ChannelId" = c."Id" AND p."Id" = o."PlayoutId"
           JOIN "ProgramSchedule" s ON s."Id" = o."ProgramScheduleId" AND s."Id" = p."ProgramScheduleId"
           JOIN "ProgramScheduleItem" i ON i."ProgramScheduleId" = s."Id" AND i."PlaylistId" = o."PlaylistId"
           JOIN "ProgramScheduleOneItem" oneItem ON oneItem."Id" = i."Id"
           WHERE o."ChannelId" = ? AND o."Activated" = ?
             AND (o."Activated" = 1 OR (c."IsEnabled" = 0 AND c."ShowInEpg" = 0))
             AND c."PlayoutSource" = 0 AND c."PlayoutMode" = 0
             AND p."ScheduleKind" = 1 AND s."RandomStartPoint" = 0
             AND i."CollectionType" = 6 AND i."PlaybackOrder" = 1
             AND NOT EXISTS (SELECT 1 FROM "ProgramScheduleItem" other
                             WHERE other."ProgramScheduleId" = s."Id" AND other."Id" <> i."Id")
             AND NOT EXISTS (SELECT 1 FROM "ProgramScheduleAlternate" a WHERE a."PlayoutId" = p."Id")"#,
    )
    .bind(channel_id)
    .bind(activated)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(BuildError::Conflict)?;
    let expected: Vec<i64> = serde_json::from_str(&ordered).map_err(|_| BuildError::Storage)?;
    Ok((playout, playlist, expected))
}

async fn validate_items(
    conn: &mut SqliteConnection,
    playlist: i64,
    expected: &[i64],
) -> Result<(), BuildError> {
    let actual = sqlx::query(
        r#"SELECT CASE WHEN i."CollectionType" = 70 THEN i."MediaItemId" END AS "Media",
                  r."Id" AS "Stream", NULL AS "ImageId", r."Duration" AS "RemoteDuration",
                  (SELECT v."Duration" FROM "MediaVersion" v
                   WHERE v."RemoteStreamId" = r."Id" ORDER BY v."Id" LIMIT 1) AS "Duration"
           FROM "PlaylistItem" i
           LEFT JOIN "MediaItem" m ON m."Id" = i."MediaItemId" AND m."State" IN (0, 3)
           LEFT JOIN "RemoteStream" r ON r."Id" = m."Id" AND r."Liveness" = 1
           WHERE i."PlaylistId" = ? ORDER BY i."Index", i."Id""#,
    )
    .bind(playlist)
    .fetch_all(conn)
    .await?;
    if expected.is_empty() || actual.len() != expected.len() {
        return Err(BuildError::Conflict);
    }
    for (row, media) in actual.iter().zip(expected) {
        if row.try_get::<Option<i64>, _>("Media")? != Some(*media) {
            return Err(BuildError::Conflict);
        }
        if row.try_get::<Option<i64>, _>("Stream")?.is_none()
            || !crate::playout_duration::from_row(row).is_ok_and(|duration| !duration.is_zero())
        {
            return Err(BuildError::NoPlayableItems);
        }
    }
    Ok(())
}

async fn delivery(
    conn: &mut SqliteConnection,
    id: i64,
    expected: &[i64],
) -> Result<(), BuildError> {
    // A successful build alone can still have no current interval. Check
    // both the active guide window and the prefix of this first rotation.
    let now = encode_datetime(Utc::now());
    let current: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "PlayoutItem" i
           JOIN "PlayoutBuildStatus" b ON b."PlayoutId" = i."PlayoutId" AND b."Success" = 1
           WHERE i."PlayoutId" = ? AND i."Start" <= ? AND i."Finish" > ?)"#,
    )
    .bind(id)
    .bind(&now)
    .bind(&now)
    .fetch_one(&mut *conn)
    .await?;
    if !current {
        return Err(BuildError::Failed);
    }
    let actual: Vec<i64> = sqlx::query_scalar(
        r#"SELECT "MediaItemId" FROM "PlayoutItem" WHERE "PlayoutId" = ?
           ORDER BY "Start", "Id" LIMIT ?"#,
    )
    .bind(id)
    .bind(i64::try_from(expected.len()).map_err(|_| BuildError::Failed)?)
    .fetch_all(conn)
    .await?;
    if !expected.starts_with(&actual) {
        return Err(BuildError::Failed);
    }
    Ok(())
}
