use super::{SqliteJukeboxRepository, SqlxResultExt};
use crate::repositories::common::decode_duration_text;
use async_trait::async_trait;
use ersatzrs_core::repositories::jukebox::JukeboxCatalog;
use ersatzrs_core::repositories::Result;
use ersatzrs_domain::jukebox::CatalogVideo;
use sqlx::{Row, SqliteConnection};

pub(crate) async fn eligible(db: &mut SqliteConnection, channel: i64, media: i64) -> Result<bool> {
    let duration: Option<String> = sqlx::query_scalar(
        r#"SELECT "Duration" FROM "JukeboxCatalog" WHERE "ChannelId"=? AND "MediaItemId"=?"#,
    )
    .bind(channel)
    .bind(media)
    .fetch_optional(db)
    .await
    .repository()?;
    Ok(duration.is_some_and(|text| decode_duration_text(&text).num_milliseconds() > 0))
}

#[async_trait]
impl JukeboxCatalog for SqliteJukeboxRepository {
    async fn configure_collection(
        &self,
        channel_id: i64,
        collection_id: Option<i64>,
    ) -> Result<()> {
        if let Some(id) = collection_id {
            sqlx::query(
                r#"INSERT INTO "JukeboxChannel" ("ChannelId","CollectionId") VALUES (?,?)
                ON CONFLICT ("ChannelId") DO UPDATE SET "CollectionId"=excluded."CollectionId""#,
            )
            .bind(channel_id)
            .bind(id)
            .execute(&self.0)
            .await
            .repository()?;
        } else {
            sqlx::query(r#"DELETE FROM "JukeboxChannel" WHERE "ChannelId"=?"#)
                .bind(channel_id)
                .execute(&self.0)
                .await
                .repository()?;
        }
        Ok(())
    }

    async fn search(&self, channel_id: i64, query: &str, after: i64) -> Result<Vec<CatalogVideo>> {
        use futures_util::TryStreamExt;
        let mut rows = sqlx::query(
            r#"SELECT "MediaItemId","Title","Artist","Duration" FROM "JukeboxCatalog"
            WHERE "ChannelId"=? AND "MediaItemId">? AND
            (INSTR(LOWER("Title"),LOWER(?))>0 OR INSTR(LOWER("Artist"),LOWER(?))>0)
            ORDER BY "MediaItemId""#,
        )
        .bind(channel_id)
        .bind(after)
        .bind(query)
        .bind(query)
        .fetch(&self.0);
        let mut videos = Vec::new();
        while let Some(row) = rows.try_next().await.repository()? {
            let duration_ms =
                decode_duration_text(row.try_get("Duration").repository()?).num_milliseconds();
            if duration_ms > 0 {
                videos.push(CatalogVideo {
                    media_item_id: row.try_get("MediaItemId").repository()?,
                    artist: row.try_get("Artist").repository()?,
                    title: row.try_get("Title").repository()?,
                    duration_ms,
                });
            }
            if videos.len() == 100 {
                break;
            }
        }
        Ok(videos)
    }
}
