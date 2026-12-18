//! Reconcile slots by publisher item ID. A media ID alone is ambiguous when
//! the same clip occurs twice with different track selections.
use super::{owned, validate_items, BuildError};
use ersatzrs_domain::ScanPlayoutRefreshReason as Reason;
use sqlx::{Sqlite, SqliteConnection, Transaction};
use std::collections::{BTreeMap, BTreeSet};

/// Change the owned playlist and queue a normal Classic Refresh. The current
/// timeline remains available until the builder commits its verified window.
///
/// # Errors
/// Roll back the caller's write transaction on any error. The caller must
/// replace the active package item snapshot only after this call succeeds.
pub async fn refresh(
    tx: &mut Transaction<'_, Sqlite>,
    channel: i64,
    media: &[(&str, i64)],
) -> Result<(), BuildError> {
    if media.is_empty() {
        return Err(BuildError::NoPlayableItems);
    }
    let (playout, playlist, expected) = owned(tx, channel, true).await?;
    let previous = active(tx, channel, playlist, &expected).await?;
    let desired: Vec<_> = media.iter().map(|(_, id)| *id).collect();
    let mut keys = BTreeSet::new();
    if media.iter().any(|(key, _)| !keys.insert(*key)) {
        return Err(BuildError::Conflict);
    }
    if media
        .iter()
        .map(|(key, _)| *key)
        .eq(previous.iter().map(|s| s.key.as_str()))
        && expected == desired
    {
        return validate_items(tx, playlist, &desired).await;
    }

    let removed: Vec<_> = previous
        .iter()
        .filter(|s| !keys.contains(s.key.as_str()))
        .map(|s| (&s.key, s.id))
        .collect();
    if !removed.is_empty() {
        suspend(tx, channel, playlist, &encode(&removed)?).await?;
    }
    let slots: BTreeMap<_, _> = previous.iter().map(|s| (s.key.as_str(), s.id)).collect();
    let changes: Vec<_> = media
        .iter()
        .map(|(key, id)| (key, id, slots.get(key)))
        .collect();
    reconcile(tx, channel, playlist, &encode(&changes)?).await?;
    validate_items(tx, playlist, &desired).await?;
    sqlx::query(r#"UPDATE "ChannelPackagePlayout" SET "OrderedMedia"=? WHERE "ChannelId"=?"#)
        .bind(encode(&desired)?)
        .bind(channel)
        .execute(&mut **tx)
        .await?;
    remember_slots(tx, channel).await?;
    crate::scan_refresh::persist_unowned_refresh_intents(
        tx,
        reason(&expected, &desired),
        &[playout],
    )
    .await?;
    Ok(())
}

fn encode(value: &impl serde::Serialize) -> Result<String, BuildError> {
    serde_json::to_string(value).map_err(|_| BuildError::Storage)
}

fn reason(before: &[i64], after: &[i64]) -> Reason {
    let mut counts = BTreeMap::<i64, i32>::new();
    for id in before {
        *counts.entry(*id).or_default() -= 1;
    }
    for id in after {
        *counts.entry(*id).or_default() += 1;
    }
    let added = counts.values().any(|n| *n > 0);
    let removed = counts.values().any(|n| *n < 0);
    match (added, removed) {
        (true, false) => Reason::RemoteStreamMembershipAdded,
        (false, true) => Reason::RemoteStreamMembershipRemoved,
        (false, false) => Reason::RemoteStreamMembershipReordered,
        (true, true) if before.len() == after.len() => Reason::RemoteStreamMembershipReplaced,
        (true, true) => Reason::RemoteStreamMembershipMixed,
    }
}

// Capture row identity in the transaction that creates or reconciles the
// playlist. A normal editor save may change preferences but never this proof.
pub(super) async fn remember_slots(
    conn: &mut SqliteConnection,
    channel: i64,
) -> Result<(), BuildError> {
    sqlx::query(
        r#"UPDATE "ChannelPackagePlayout" AS p SET "OrderedSlots" = (
            SELECT json_group_array("Id") FROM (
                SELECT "Id" FROM "PlaylistItem" WHERE "PlaylistId" = p."PlaylistId"
                ORDER BY "Index", "Id"
            )
        ) WHERE p."ChannelId" = ?"#,
    )
    .bind(channel)
    .execute(conn)
    .await?;
    Ok(())
}

struct Slot {
    key: String,
    id: i64,
}

async fn active(
    conn: &mut SqliteConnection,
    channel: i64,
    playlist: i64,
    expected: &[i64],
) -> Result<Vec<Slot>, BuildError> {
    let saved: Option<String> = sqlx::query_scalar(
        r#"SELECT "OrderedSlots" FROM "ChannelPackagePlayout" WHERE "ChannelId"=?"#,
    )
    .bind(channel)
    .fetch_one(&mut *conn)
    .await?;
    let ids: Vec<i64> = serde_json::from_str(&saved.ok_or(BuildError::Conflict)?)
        .map_err(|_| BuildError::Conflict)?;
    let items: Vec<(String, i64)> = sqlx::query_as(
        r#"SELECT "ItemId","MediaItemId" FROM "ChannelPackageItem"
           WHERE "ChannelId"=? AND "Active"=1 AND "Issue" IS NULL ORDER BY "Position""#,
    )
    .bind(channel)
    .fetch_all(&mut *conn)
    .await?;
    let slots: Vec<(i64, i64, Option<i64>)> = sqlx::query_as(
        r#"SELECT "Id","Index",CASE WHEN "CollectionType"=70 THEN "MediaItemId" END
           FROM "PlaylistItem" WHERE "PlaylistId"=? ORDER BY "Index","Id""#,
    )
    .bind(playlist)
    .fetch_all(conn)
    .await?;
    if items.len() != expected.len()
        || slots.len() != expected.len()
        || slots.iter().map(|(id, _, _)| id).ne(&ids)
    {
        return Err(BuildError::Conflict);
    }
    items
        .into_iter()
        .zip(slots)
        .zip(expected)
        .enumerate()
        .map(|(position, (((key, media), (id, index, actual)), prior))| {
            if usize::try_from(index).ok() != Some(position)
                || media != *prior
                || actual != Some(media)
            {
                return Err(BuildError::Conflict);
            }
            Ok(Slot { key, id })
        })
        .collect()
}

// The bulk queries keep the number of SQLite statements bounded even for
// a full 10,000-entry replacement. Removed tuples are [item key, row id].
// Drive both joins from json_each. A PlaylistId index scan on the outer side
// would parse the entire desired JSON once for every existing playlist row.
async fn suspend(
    conn: &mut SqliteConnection,
    channel: i64,
    playlist: i64,
    removed: &str,
) -> Result<(), BuildError> {
    sqlx::query(r#"INSERT INTO "ChannelPackageInactiveSlot" (
          "ChannelId","ItemId","PlaylistItemId","MediaItemId","IncludeInProgramGuide","PlaybackOrder",
          "PlayAll","Count","PreferredAudioLanguageCode","PreferredAudioTitle",
          "PreferredSubtitleLanguageCode","SubtitleMode","MediaVersionId","VideoStreamIndex",
          "AudioStreamIndex","SubtitleStreamIndex")
        SELECT ?,json_extract(j.value,'$[0]'),i."Id",i."MediaItemId",i."IncludeInProgramGuide",
          i."PlaybackOrder",i."PlayAll",i."Count",i."PreferredAudioLanguageCode",i."PreferredAudioTitle",
          i."PreferredSubtitleLanguageCode",i."SubtitleMode",i."MediaVersionId",
          i."VideoStreamIndex",i."AudioStreamIndex",i."SubtitleStreamIndex"
        FROM json_each(?) j CROSS JOIN "PlaylistItem" i ON i."Id"=json_extract(j.value,'$[1]')
        WHERE i."PlaylistId"=?"#)
        .bind(channel).bind(removed).bind(playlist).execute(&mut *conn).await?;
    sqlx::query(
        r#"DELETE FROM "PlaylistItem" WHERE "PlaylistId"=? AND "Id" IN
         (SELECT json_extract(value,'$[1]') FROM json_each(?))"#,
    )
    .bind(playlist)
    .bind(removed)
    .execute(conn)
    .await?;
    Ok(())
}

// Desired tuples are [publisher ID, media ID, existing active row ID or null].
// Never apply a version or track index to a different media source.
async fn reconcile(
    conn: &mut SqliteConnection,
    channel: i64,
    playlist: i64,
    changes: &str,
) -> Result<(), BuildError> {
    let pinned: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(
        SELECT 1 FROM json_each(?) j
        LEFT JOIN "PlaylistItem" i ON i."Id"=json_extract(j.value,'$[2]')
        LEFT JOIN "ChannelPackageInactiveSlot" s
          ON s."ChannelId"=? AND s."ItemId"=json_extract(j.value,'$[0]')
        WHERE COALESCE(i."MediaItemId",s."MediaItemId")<>json_extract(j.value,'$[1]')
          AND COALESCE(i."MediaVersionId",i."VideoStreamIndex",i."AudioStreamIndex",i."SubtitleStreamIndex",
              s."MediaVersionId",s."VideoStreamIndex",s."AudioStreamIndex",s."SubtitleStreamIndex") IS NOT NULL)"#,
    )
    .bind(changes)
    .bind(channel)
    .fetch_one(&mut *conn)
    .await?;
    if pinned {
        return Err(BuildError::Conflict);
    }
    sqlx::query(
        r#"UPDATE "PlaylistItem" NOT INDEXED
          SET "Index"=j.key, "MediaItemId"=json_extract(j.value,'$[1]')
          FROM json_each(?) j WHERE "PlaylistId"=? AND "PlaylistItem"."Id"=json_extract(j.value,'$[2]')"#,
    )
    .bind(changes)
    .bind(playlist)
    .execute(&mut *conn)
    .await?;
    sqlx::query(r#"INSERT INTO "PlaylistItem" (
          "Id","Index","PlaylistId","CollectionType","MediaItemId","IncludeInProgramGuide",
          "PlaybackOrder","PlayAll","Count","PreferredAudioLanguageCode","PreferredAudioTitle",
          "PreferredSubtitleLanguageCode","SubtitleMode","MediaVersionId","VideoStreamIndex",
          "AudioStreamIndex","SubtitleStreamIndex")
        SELECT s."PlaylistItemId",j.key,?,70,json_extract(j.value,'$[1]'),
          COALESCE(s."IncludeInProgramGuide",1),COALESCE(s."PlaybackOrder",1),COALESCE(s."PlayAll",0),
          s."Count",s."PreferredAudioLanguageCode",s."PreferredAudioTitle",
          s."PreferredSubtitleLanguageCode",s."SubtitleMode",s."MediaVersionId",
          s."VideoStreamIndex",s."AudioStreamIndex",s."SubtitleStreamIndex"
        FROM json_each(?) j LEFT JOIN "ChannelPackageInactiveSlot" s
          ON s."ChannelId"=? AND s."ItemId"=json_extract(j.value,'$[0]')
        WHERE json_extract(j.value,'$[2]') IS NULL"#)
        .bind(playlist).bind(changes).bind(channel).execute(&mut *conn).await?;
    sqlx::query(
        r#"DELETE FROM "ChannelPackageInactiveSlot" WHERE "ChannelId"=? AND "ItemId" IN
        (SELECT json_extract(value,'$[0]') FROM json_each(?))"#,
    )
    .bind(channel)
    .bind(changes)
    .execute(conn)
    .await?;
    Ok(())
}
