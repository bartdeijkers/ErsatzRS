use super::{encode_datetime, SqliteJukeboxRepository, SqlxResultExt};
use crate::repositories::common::decode_duration_text;
use async_trait::async_trait;
use ersatzrs_core::repositories::jukebox::{JukeboxMetrics, JukeboxMonitoring};
use ersatzrs_core::repositories::Result;
use ersatzrs_time::{DateTime, Duration, Utc};
use sqlx::Row;

#[async_trait]
impl JukeboxMonitoring for SqliteJukeboxRepository {
    async fn metrics(&self, now: DateTime<Utc>) -> Result<JukeboxMetrics> {
        // Read-only transaction: Metrics share one consistent snapshot of requests, grants and handoffs.
        let mut tx = self.0.begin().await.repository()?;
        let timestamp = encode_datetime(now);
        let counts = sqlx::query(
            r#"SELECT
            (SELECT COUNT(*) FROM "JukeboxChannel") AS channels,
            (SELECT COUNT(*) FROM "JukeboxRequest" WHERE "State" IN ('Pending','Accepted') AND "ExpiresAt">?1) AS depth,
            COALESCE((SELECT MAX(0,unixepoch(?1)-unixepoch(MIN("CreatedAt"))) FROM "JukeboxRequest"
                WHERE "State" IN ('Pending','Accepted') AND "ExpiresAt">?1),0) AS age,
            (SELECT COUNT(*) FROM "JukeboxSourceChannel" g WHERE NOT EXISTS (
                SELECT 1 FROM "JukeboxChannel" c WHERE c."ChannelId"=g."ChannelId")) AS invalid,
            (SELECT COUNT(*) FROM "JukeboxViewerBinding" b WHERE NOT EXISTS (
                SELECT 1 FROM "PublishedJukeboxViewer" v WHERE v."ChannelId"=b."ChannelId"
                  AND v."CollectionId"=b."CollectionId")) AS unavailable_viewers,
            (SELECT COUNT(*) FROM "JukeboxRequest" r WHERE r."State" IN ('Queued','Playing') AND
                (julianday(r."ScheduledFinish")<julianday(?1) OR NOT EXISTS
                (SELECT 1 FROM "PlayoutItem" p WHERE p."Id"=r."PlayoutItemId" AND p."JukeboxRequestId" IS NOT NULL AND p."MediaItemId"=r."MediaItemId"))) AS stalled,
            (SELECT COUNT(*) FROM "JukeboxRequest" WHERE "State"='Failed' AND "UpdatedAt">?2 AND
                "Reason" IN ('scheduling_retries_exhausted','playback_failed','completion_unconfirmed')) AS failed"#,
        )
        .bind(&timestamp)
        .bind(encode_datetime(now - Duration::days(1)))
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        let durations: Vec<Option<String>> = sqlx::query_scalar(
            r#"SELECT MIN(c."Duration") FROM "JukeboxRequest" r
            LEFT JOIN "JukeboxRequestCatalog" c ON c."RequestId"=r."Id"
            WHERE (r."State" IN ('Pending','Accepted') AND r."ExpiresAt">?) OR r."State"='Queued'
            GROUP BY r."ChannelId",r."JukeboxCollectionId",r."MediaItemId""#,
        )
        .bind(timestamp)
        .fetch_all(&mut *tx)
        .await
        .repository()?;
        let unavailable_media = durations
            .iter()
            .filter(|duration| {
                duration
                    .as_deref()
                    .is_none_or(|value| decode_duration_text(value).num_milliseconds() <= 0)
            })
            .count();
        let transitions: Vec<(String, i64)> =
            sqlx::query_as(r#"SELECT "State",COUNT(*) FROM "JukeboxEvent" GROUP BY "State""#)
                .fetch_all(&mut *tx)
                .await
                .repository()?;
        tx.commit().await.repository()?;
        Ok(JukeboxMetrics {
            configured_channels: counts.try_get("channels").repository()?,
            queue_depth: counts.try_get("depth").repository()?,
            oldest_wait_seconds: counts.try_get("age").repository()?,
            transitions: transitions.into_iter().collect(),
            invalid_grants: counts.try_get("invalid").repository()?,
            unavailable_viewer_channels: counts.try_get("unavailable_viewers").repository()?,
            unavailable_media: i64::try_from(unavailable_media).unwrap_or(i64::MAX),
            stalled_claims: counts.try_get("stalled").repository()?,
            failed_handoffs_last_day: counts.try_get("failed").repository()?,
        })
    }
}
