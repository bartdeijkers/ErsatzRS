use super::{decode_datetime, encode_datetime, DbPool, SqlxResultExt};
use ersatzrs_core::repositories::Result;
use ersatzrs_core::scheduling::jukebox::{CollectionRotation, JukeboxRotation, RotationRequest};
use ersatzrs_time::{DateTime, Utc};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

/// Read the queue and cooldown facts from one committed database snapshot.
pub(crate) async fn load(
    pool: &DbPool,
    channel: i64,
    now: DateTime<Utc>,
    reference: &ersatzrs_core::scheduling::SchedulingReferenceData,
    movable_after: Option<DateTime<Utc>>,
) -> Result<Option<JukeboxRotation>> {
    // Read-only transaction: Queue order and cooldowns must come from the same scheduling snapshot.
    let mut tx = pool.begin().await.repository()?;
    let requests = rotation_requests(&mut tx, channel, now, movable_after).await?;
    let collections = collection_policies(&mut tx, channel, reference).await?;
    let intervals = collections.values().map(|policy| {
        let minutes = policy.video_minutes.values().copied().max().unwrap_or(0);
        policy
            .defaults
            .lookback()
            .max(ersatzrs_time::Duration::minutes(i64::from(minutes)))
    });
    let Some(lookback) = requests
        .iter()
        .map(|r| r.cooldowns.lookback())
        .chain(intervals)
        .max()
    else {
        return Ok(None);
    };
    let since = encode_datetime(
        now.checked_sub_signed(lookback)
            .unwrap_or(DateTime::MIN_UTC),
    );
    let now_text = encode_datetime(now);
    let videos: Vec<(i64, String)> = sqlx::query_as(
        r#"SELECT media, MAX(start) FROM (
            SELECT pi."MediaItemId" AS media, pi."Start" AS start FROM "PlayoutItem" pi
            JOIN "Playout" p ON p."Id"=pi."PlayoutId" JOIN "MusicVideo" v ON v."Id"=pi."MediaItemId"
            WHERE p."ChannelId"=?1 AND pi."Start" BETWEEN ?2 AND ?3
            UNION ALL
            SELECT "MediaItemId","Start" FROM "JukeboxLastVideoStart"
            WHERE "ChannelId"=?1 AND "Start" BETWEEN ?2 AND ?3)
        GROUP BY media"#,
    )
    .bind(channel)
    .bind(&since)
    .bind(&now_text)
    .fetch_all(&mut *tx)
    .await
    .repository()?;
    let prior_starts = videos
        .into_iter()
        .map(|(id, at)| Ok((id, decode_datetime("last scheduled music video", &at)?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let artists: Vec<(String, String)> = sqlx::query_as(
        r#"SELECT artist, MAX(start) FROM (
            SELECT c."ArtistKey" AS artist, pi."Start" AS start FROM "PlayoutItem" pi
            JOIN "Playout" p ON p."Id"=pi."PlayoutId"
            JOIN "JukeboxArtistCredit" c ON c."MediaItemId"=pi."MediaItemId"
            WHERE p."ChannelId"=?1 AND pi."Start" BETWEEN ?2 AND ?3 AND c."ArtistKey" IS NOT NULL
            UNION ALL
            SELECT "ArtistKey","Start" FROM "JukeboxLastArtistStart"
            WHERE "ChannelId"=?1 AND "Start" BETWEEN ?2 AND ?3)
        GROUP BY artist"#,
    )
    .bind(channel)
    .bind(&since)
    .bind(&now_text)
    .fetch_all(&mut *tx)
    .await
    .repository()?;
    let prior_artist_starts = artists
        .into_iter()
        .map(|(key, at)| Ok((key, decode_datetime("last scheduled artist", &at)?)))
        .collect::<Result<BTreeMap<_, _>>>()?;
    let artist_keys = artist_credits(&mut tx, reference, &requests).await?;
    tx.commit().await.repository()?;
    Ok(Some(JukeboxRotation {
        not_before: now,
        collections,
        requests,
        prior_starts,
        prior_artist_starts,
        artist_keys,
    }))
}

async fn collection_policies(
    db: &mut sqlx::SqliteConnection,
    channel: i64,
    reference: &ersatzrs_core::scheduling::SchedulingReferenceData,
) -> Result<BTreeMap<i64, CollectionRotation>> {
    let mut collections = BTreeMap::new();
    let block_collections: BTreeSet<_> = reference
        .effective_blocks
        .iter()
        .flat_map(|block| &block.items)
        .filter(|item| {
            item.include_in_program_guide
                && item.collection_key.collection_type
                    == ersatzrs_domain::CollectionType::Collection
        })
        .filter_map(|item| item.collection_key.collection_id)
        .collect();
    if !block_collections.is_empty() {
        let published: Vec<i64> = sqlx::query_scalar(
            "SELECT DISTINCT CollectionId FROM PublishedJukeboxViewer WHERE ChannelId=?",
        )
        .bind(channel)
        .fetch_all(&mut *db)
        .await
        .repository()?;
        for id in published
            .into_iter()
            .filter(|id| block_collections.contains(id))
        {
            let policy = crate::jukebox_cooldowns::load(db, id).await.repository()?;
            collections.insert(
                id,
                CollectionRotation {
                    defaults: policy.effective(None),
                    video_minutes: policy.items,
                },
            );
        }
    }
    Ok(collections)
}

async fn artist_credits(
    db: &mut sqlx::SqliteConnection,
    reference: &ersatzrs_core::scheduling::SchedulingReferenceData,
    requests: &[RotationRequest],
) -> Result<BTreeMap<i64, BTreeSet<String>>> {
    // Include actual loaded sources: decorations and global gap filler may use
    // tracks outside the regular block collection.
    let ids: BTreeSet<_> = reference
        .media_by_key
        .values()
        .flatten()
        .map(|m| m.id)
        .chain(
            reference
                .playlist_items_by_key
                .values()
                .flatten()
                .flat_map(|p| p.media_items.iter().map(|m| m.id)),
        )
        .chain(
            reference
                .global_fallback
                .iter()
                .flat_map(|p| p.media_items.iter().map(|m| m.id)),
        )
        .chain(reference.existing_items.iter().map(|i| i.media_item_id))
        .chain(requests.iter().map(|r| r.media_id))
        .collect();
    let ids = serde_json::to_string(&ids).map_err(|error| {
        ersatzrs_core::repositories::RepositoryError::unavailable(
            "jukebox artist credits",
            error.to_string(),
        )
    })?;
    let credits: Vec<(i64, String)> = sqlx::query_as(
        r#"SELECT c."MediaItemId", c."ArtistKey" FROM "JukeboxArtistCredit" c
           WHERE c."MediaItemId" IN (SELECT value FROM json_each(?)) AND c."ArtistKey" IS NOT NULL"#,
    )
    .bind(ids)
    .fetch_all(&mut *db)
    .await
    .repository()?;
    let mut artist_keys = BTreeMap::<i64, BTreeSet<String>>::new();
    for (id, key) in credits {
        artist_keys.entry(id).or_default().insert(key);
    }
    Ok(artist_keys)
}

async fn rotation_requests(
    db: &mut sqlx::SqliteConnection,
    channel: i64,
    now: DateTime<Utc>,
    movable_after: Option<DateTime<Utc>>,
) -> Result<Vec<RotationRequest>> {
    let rows = sqlx::query(
        r#"SELECT r."Id",r."MediaItemId",r."ExpiresAt",c."CollectionId" FROM "JukeboxRequest" r
        JOIN "JukeboxRequestCatalog" c ON c."RequestId"=r."Id"
        WHERE r."ChannelId"=?1 AND r."ExpiresAt">?2 AND (
            (r."State"='Accepted' AND (r."RetryAfter" IS NULL OR r."RetryAfter"<=?2)
             AND NOT EXISTS (SELECT 1 FROM JukeboxActiveReservation slot
                 WHERE slot.ChannelId=r.ChannelId AND slot.MediaItemId=r.MediaItemId))
            OR (r."State"='Queued' AND r."ScheduledStart">?3
                AND EXISTS (SELECT 1 FROM JukeboxActiveReservation slot WHERE slot.Id=r.Id))
        ) ORDER BY r."QueuePosition""#,
    )
    .bind(channel)
    .bind(encode_datetime(now))
    .bind(movable_after.map(encode_datetime))
    .fetch_all(&mut *db)
    .await
    .repository()?;
    let mut settings = BTreeMap::new();
    let mut requests = Vec::with_capacity(rows.len());
    for row in rows {
        let collection_id = row.try_get("CollectionId").repository()?;
        let media_id = row.try_get("MediaItemId").repository()?;
        requests.push(RotationRequest {
            id: row.try_get("Id").repository()?,
            collection_id,
            media_id,
            deferred: Vec::new(),
            cooldowns: cached_cooldowns(db, &mut settings, collection_id, media_id).await?,
            expires_at: decode_datetime("jukebox expiry", row.try_get("ExpiresAt").repository()?)?,
        });
    }
    Ok(requests)
}

/// Reuse each repertoire's settings while reading claims in a single transaction.
pub(crate) async fn cached_cooldowns(
    db: &mut sqlx::SqliteConnection,
    settings: &mut BTreeMap<i64, crate::jukebox_cooldowns::CollectionCooldowns>,
    collection: i64,
    media: i64,
) -> Result<ersatzrs_core::scheduling::jukebox::JukeboxCooldowns> {
    use std::collections::btree_map::Entry;
    let settings = match settings.entry(collection) {
        Entry::Occupied(entry) => entry.into_mut(),
        Entry::Vacant(entry) => entry.insert(
            crate::jukebox_cooldowns::load(db, collection)
                .await
                .repository()?,
        ),
    };
    Ok(settings.effective(Some(media)))
}
