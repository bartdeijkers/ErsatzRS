use super::{decode_datetime, encode_datetime, DbPool, SqlxResultExt};
use ersatzrs_core::repositories::Result;
use ersatzrs_core::scheduling::jukebox::{JukeboxRotation, RotationRequest};
use ersatzrs_time::{DateTime, Duration, Utc};
use sqlx::Row;
use std::collections::{BTreeMap, BTreeSet};

/// Read the queue and cooldown facts from one committed database snapshot.
pub(crate) async fn load(
    pool: &DbPool,
    channel: i64,
    now: DateTime<Utc>,
) -> Result<Option<JukeboxRotation>> {
    // Read-only transaction: Queue order and cooldowns must come from the same scheduling snapshot.
    let mut tx = pool.begin().await.repository()?;
    let rows = sqlx::query(
        r#"SELECT r."Id",r."MediaItemId",r."ExpiresAt",c."CollectionId" FROM "JukeboxRequest" r
        JOIN "JukeboxRequestCatalog" c ON c."RequestId"=r."Id"
        WHERE r."State"='Accepted' AND r."ChannelId"=? AND r."ExpiresAt">?2
            AND (r."RetryAfter" IS NULL OR r."RetryAfter"<=?2) ORDER BY r."QueuePosition""#,
    )
    .bind(channel)
    .bind(encode_datetime(now))
    .fetch_all(&mut *tx)
    .await
    .repository()?;
    if rows.is_empty() {
        return Ok(None);
    }
    let requests = rows
        .iter()
        .map(|row| {
            Ok(RotationRequest {
                id: row.try_get("Id").repository()?,
                collection_id: row.try_get("CollectionId").repository()?,
                media_id: row.try_get("MediaItemId").repository()?,
                expires_at: decode_datetime(
                    "jukebox expiry",
                    row.try_get("ExpiresAt").repository()?,
                )?,
            })
        })
        .collect::<Result<_>>()?;
    let rows = sqlx::query(
        r#"SELECT pi."MediaItemId", MAX(pi."Start") AS "LastStart" FROM "PlayoutItem" pi
        JOIN "Playout" p ON p."Id"=pi."PlayoutId" JOIN "MusicVideo" v ON v."Id"=pi."MediaItemId"
        WHERE p."ChannelId"=? AND pi."Start">? AND pi."Start"<=? GROUP BY pi."MediaItemId""#,
    )
    .bind(channel)
    .bind(encode_datetime(now - Duration::hours(1)))
    .bind(encode_datetime(now))
    .fetch_all(&mut *tx)
    .await
    .repository()?;
    let prior_starts = rows
        .iter()
        .map(|r| {
            Ok((
                r.try_get("MediaItemId").repository()?,
                decode_datetime(
                    "last scheduled music video",
                    r.try_get("LastStart").repository()?,
                )?,
            ))
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let credits: Vec<(i64, String)> = sqlx::query_as(
        r#"WITH relevant(id) AS (
            SELECT ci."MediaItemId" FROM "CollectionItem" ci
            WHERE ci."CollectionId" IN (
                SELECT c."CollectionId" FROM "JukeboxRequest" r
                JOIN "JukeboxRequestCatalog" c ON c."RequestId"=r."Id"
                WHERE r."State"='Accepted' AND r."ChannelId"=?1 AND r."ExpiresAt">?2
                UNION SELECT bi."CollectionId" FROM "BlockItem" bi
                JOIN "TemplateItem" ti ON ti."BlockId"=bi."BlockId"
                JOIN "PlayoutTemplate" pt ON pt."TemplateId"=ti."TemplateId"
                JOIN "Playout" p ON p."Id"=pt."PlayoutId"
                WHERE p."ChannelId"=?1 AND bi."CollectionId" IS NOT NULL)
            UNION SELECT pi."MediaItemId" FROM "PlayoutItem" pi
                JOIN "Playout" p ON p."Id"=pi."PlayoutId" WHERE p."ChannelId"=?1 AND pi."Finish">?3)
        SELECT c."MediaItemId", c."ArtistKey" FROM relevant t
        JOIN "JukeboxArtistCredit" c ON c."MediaItemId"=t.id"#,
    )
    .bind(channel)
    .bind(encode_datetime(now))
    .bind(encode_datetime(now - Duration::hours(1)))
    .fetch_all(&mut *tx)
    .await
    .repository()?;
    let mut artist_keys = BTreeMap::<i64, BTreeSet<String>>::new();
    for (id, key) in credits {
        artist_keys.entry(id).or_default().insert(key);
    }
    tx.commit().await.repository()?;
    Ok(Some(JukeboxRotation {
        not_before: now,
        requests,
        prior_starts,
        artist_keys,
    }))
}
