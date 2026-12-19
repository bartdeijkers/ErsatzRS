//! Reserve a new programming graph or resume exactly the one we own.

use super::{encode_datetime, BuildError, SqliteConnection, Utc};
use crate::repositories::common::encode_enum;
use ersatzrs_core::scheduling::next_playout_seed;
use ersatzrs_domain::{CollectionType, PlaybackOrder, PlayoutScheduleKind};

pub(super) async fn prepare(
    conn: &mut SqliteConnection,
    channel_id: i64,
    sha256: &str,
    ids: &[i64],
) -> Result<i64, BuildError> {
    let name: String = sqlx::query_scalar(
        r#"SELECT c."Name" FROM "Channel" c JOIN "ChannelPackage" p ON p."ChannelId" = c."Id"
           WHERE c."Id" = ? AND p."Sha256" = ? AND c."IsEnabled" = 0 AND c."ShowInEpg" = 0"#,
    )
    .bind(channel_id)
    .bind(sha256)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or(BuildError::Conflict)?;

    if let Some(id) = sqlx::query_scalar::<_, Option<i64>>(
        r#"SELECT "PlayoutId" FROM "ChannelPackagePlayout" WHERE "ChannelId" = ?"#,
    )
    .bind(channel_id)
    .fetch_optional(&mut *conn)
    .await?
    {
        return id.ok_or(BuildError::Conflict);
    }
    let taken: bool =
        sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "Playout" WHERE "ChannelId" = ?)"#)
            .bind(channel_id)
            .fetch_one(&mut *conn)
            .await?;
    if taken {
        return Err(BuildError::Conflict);
    }
    let name = unique_name(conn, &name, channel_id).await?;
    let ordered = serde_json::to_string(ids).map_err(|_| BuildError::Storage)?;
    let playlist = playlist(conn, &name, &ordered).await?;
    let schedule = schedule(conn, &name, playlist, channel_id).await?;
    let id = sqlx::query(
        r#"INSERT INTO "Playout" ("ChannelId", "ScheduleKind", "ProgramScheduleId", "Seed")
           VALUES (?, ?, ?, ?)"#,
    )
    .bind(channel_id)
    .bind(encode_enum(PlayoutScheduleKind::Classic))
    .bind(schedule)
    .bind(next_playout_seed())
    .execute(&mut *conn)
    .await?
    .last_insert_rowid();
    sqlx::query(
        r#"INSERT INTO "ChannelPackagePlayout" ("ChannelId", "PlayoutId", "ProgramScheduleId", "PlaylistId", "OrderedMedia")
           VALUES (?, ?, ?, ?, ?)"#,
    )
    .bind(channel_id)
    .bind(id)
    .bind(schedule)
    .bind(playlist)
    .bind(ordered)
    .execute(&mut *conn)
    .await?;
    super::refresh::remember_slots(conn, channel_id).await?;
    Ok(id)
}

async fn unique_name(
    conn: &mut SqliteConnection,
    name: &str,
    channel: i64,
) -> Result<String, BuildError> {
    // Shared editor names are limited to 50 characters. A matching name is
    // never a reason to reuse or update someone else's playlist or schedule.
    for index in 1_u32.. {
        let prefix = if index == 1 {
            format!("#{channel} ")
        } else {
            format!("#{channel}.{index} ")
        };
        let candidate = format!("{prefix}{name:.width$}", width = 50 - prefix.len());
        let exists: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ProgramSchedule" WHERE "Name" = ?
               UNION ALL SELECT 1 FROM "PlaylistGroup" WHERE "Name" = ? COLLATE NOCASE)"#,
        )
        .bind(&candidate)
        .bind(&candidate)
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Ok(candidate);
        }
    }
    Err(BuildError::Storage)
}

async fn playlist(
    conn: &mut SqliteConnection,
    name: &str,
    ordered: &str,
) -> Result<i64, BuildError> {
    let group = sqlx::query(r#"INSERT INTO "PlaylistGroup" ("Name", "IsSystem") VALUES (?, 0)"#)
        .bind(name)
        .execute(&mut *conn)
        .await?
        .last_insert_rowid();
    let playlist = sqlx::query(
        r#"INSERT INTO "Playlist" ("Name", "PlaylistGroupId", "IsSystem") VALUES (?, ?, 0)"#,
    )
    .bind(name)
    .bind(group)
    .execute(&mut *conn)
    .await?
    .last_insert_rowid();
    insert_items(conn, playlist, ordered).await?;
    Ok(playlist)
}

async fn insert_items(
    conn: &mut SqliteConnection,
    playlist: i64,
    ordered: &str,
) -> Result<(), BuildError> {
    // Two programme identities may resolve to the same media. Preserve both
    // feed positions without multiplying them by stream or metadata joins.
    sqlx::query(
        r#"INSERT INTO "PlaylistItem" ("Index", "PlaylistId", "CollectionType", "MediaItemId",
               "IncludeInProgramGuide", "PlaybackOrder", "PlayAll")
           SELECT j.key, ?, ?, j.value, 1, ?, 0 FROM json_each(?) j ORDER BY j.key"#,
    )
    .bind(playlist)
    .bind(encode_enum(CollectionType::RemoteStream))
    .bind(encode_enum(PlaybackOrder::Chronological))
    .bind(ordered)
    .execute(conn)
    .await?;
    Ok(())
}

async fn schedule(
    conn: &mut SqliteConnection,
    name: &str,
    playlist: i64,
    channel: i64,
) -> Result<i64, BuildError> {
    let schedule = sqlx::query(
        r#"INSERT INTO "ProgramSchedule" ("Name", "FixedStartTimeBehavior",
               "KeepMultiPartEpisodesTogether", "TreatCollectionsAsShows", "ShuffleScheduleItems", "RandomStartPoint")
           VALUES (?, 0, 0, 0, 0, 0)"#,
    )
    .bind(name)
    .execute(&mut *conn)
    .await?
    .last_insert_rowid();
    let item = sqlx::query(
        r#"INSERT INTO "ProgramScheduleItem" ("ProgramScheduleId", "Index", "CollectionType", "PlaylistId",
               "PlaybackOrder", "FillWithGroupMode", "GuideMode", "MarathonGroupBy", "MarathonShuffleGroups", "MarathonShuffleItems")
           VALUES (?, 0, ?, ?, ?, 0, 0, 0, 0, 0)"#,
    )
    .bind(schedule)
    .bind(encode_enum(CollectionType::Playlist))
    .bind(playlist)
    .bind(encode_enum(PlaybackOrder::Chronological))
    .execute(&mut *conn)
    .await?
    .last_insert_rowid();
    sqlx::query(r#"INSERT INTO "ProgramScheduleOneItem" ("Id") VALUES (?)"#)
        .bind(item)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        r#"INSERT INTO "ProgramScheduleItemGraphicsElement" ("ProgramScheduleItemId", "GraphicsElementId")
           SELECT ?, g."GraphicsElementId" FROM "ChannelPackageGraphic" g
           JOIN "ChannelPackage" p ON p."PackageId" = g."PackageId"
           WHERE p."ChannelId" = ? AND g."GraphicsElementId" IS NOT NULL"#,
    )
    .bind(item)
    .bind(channel)
    .execute(conn)
    .await?;
    Ok(schedule)
}

// A corrected ZIP or a renewed HTTPS feed can replace a failed first
// selection before activation. Only the leased job may do this,
// since a stale build call can carry the same original archive digest.
pub(in crate::channel_package) async fn recover_initial(
    conn: &mut SqliteConnection,
    channel: i64,
    ids: &[i64],
) -> Result<(), BuildError> {
    let ordered = serde_json::to_string(ids).map_err(|_| BuildError::Storage)?;
    let candidate: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackagePlayout" o
           JOIN "ChannelPackage" p ON p."ChannelId"=o."ChannelId"
           WHERE o."ChannelId"=? AND o."Activated"=0 AND o."OrderedMedia"<>?
             AND (p."PendingArchive" IS NOT NULL OR p."IsRemote"=1))"#,
    )
    .bind(channel)
    .bind(&ordered)
    .fetch_one(&mut *conn)
    .await?;
    if !candidate {
        return Ok(());
    }

    let (playout, playlist, previous) = super::owned(conn, channel, false).await?;
    // Refuse to reset any scheduling state or to overwrite an edited row.
    // The failed source may itself no longer be playable, so only verify
    // the old row identities and their original generated values.
    let untouched: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackagePlayout" o WHERE o."PlayoutId"=?1
               AND o."OrderedSlots"=(SELECT json_group_array("Id") FROM (
                   SELECT "Id" FROM "PlaylistItem" WHERE "PlaylistId"=?2 ORDER BY "Index","Id")))
           AND NOT EXISTS(SELECT 1 FROM "PlaylistItem" i WHERE i."PlaylistId"=?2
               AND (i."CollectionType"<>70 OR i."IncludeInProgramGuide"<>1
                 OR i."PlaybackOrder"<>1 OR i."PlayAll"<>0 OR i."Count" IS NOT NULL
                 OR i."CollectionId" IS NOT NULL OR i."MultiCollectionId" IS NOT NULL
                 OR i."SmartCollectionId" IS NOT NULL OR i."PreferredAudioLanguageCode" IS NOT NULL
                 OR i."PreferredAudioTitle" IS NOT NULL OR i."PreferredSubtitleLanguageCode" IS NOT NULL
                 OR i."SubtitleMode" IS NOT NULL OR i."MediaVersionId" IS NOT NULL
                 OR i."VideoStreamIndex" IS NOT NULL OR i."AudioStreamIndex" IS NOT NULL
                 OR i."SubtitleStreamIndex" IS NOT NULL))"#,
    )
    .bind(playout)
    .bind(playlist)
    .fetch_one(&mut *conn)
    .await?;
    let rows: Vec<(i64, Option<i64>)> = sqlx::query_as(
        r#"SELECT "Index","MediaItemId" FROM "PlaylistItem" WHERE "PlaylistId"=? ORDER BY "Index","Id""#,
    )
    .bind(playlist)
    .fetch_all(&mut *conn)
    .await?;
    if !untouched
        || !recoverable_window(conn, playout, &previous).await?
        || rows
            .into_iter()
            .ne((0_i64..).zip(previous.into_iter().map(Some)))
    {
        return Err(BuildError::Conflict);
    }
    sqlx::query(r#"DELETE FROM "PlaylistItem" WHERE "PlaylistId"=?"#)
        .bind(playlist)
        .execute(&mut *conn)
        .await?;
    insert_items(conn, playlist, &ordered).await?;
    super::validate_items(conn, playlist, ids).await?;
    sqlx::query(r#"UPDATE "ChannelPackagePlayout" SET "OrderedMedia"=? WHERE "ChannelId"=?"#)
        .bind(ordered)
        .bind(channel)
        .execute(&mut *conn)
        .await?;
    super::refresh::remember_slots(conn, channel).await
}

// A completed but expired first build may use Classic's ordinary verified
// Refresh. Never rewrite a current or future window, an edited rotation,
// or isolated continuation state without its original timeline.
async fn recoverable_window(
    conn: &mut SqliteConnection,
    playout: i64,
    previous: &[i64],
) -> Result<bool, BuildError> {
    let now = encode_datetime(Utc::now());
    let rows: Vec<(i64, bool)> = sqlx::query_as(
        r#"SELECT "MediaItemId","Finish"<=? FROM "PlayoutItem" WHERE "PlayoutId"=? ORDER BY "Start","Id""#,
    )
    .bind(now)
    .bind(playout)
    .fetch_all(&mut *conn)
    .await?;
    if !rows.is_empty() {
        return Ok(!previous.is_empty()
            && rows
                .iter()
                .zip(previous.iter().cycle())
                .all(|((media, expired), expected)| *expired && media == expected));
    }
    Ok(sqlx::query_scalar(
        r#"SELECT NOT EXISTS(SELECT 1 FROM "PlayoutAnchor" WHERE "PlayoutId"=?1)
           AND NOT EXISTS(SELECT 1 FROM "PlayoutProgramScheduleAnchor" WHERE "PlayoutId"=?1)
           AND NOT EXISTS(SELECT 1 FROM "PlayoutClassicCheckpoint" WHERE "PlayoutId"=?1)
           AND NOT EXISTS(SELECT 1 FROM "PlayoutScheduleItemFillGroupIndex" WHERE "PlayoutId"=?1)"#,
    )
    .bind(playout)
    .fetch_one(conn)
    .await?)
}
