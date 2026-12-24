use crate::db::DbRow;
use crate::repositories::SqlxResultExt as _;
use async_trait::async_trait;
use ersatzrs_core::repositories::{MediaItemRepository, Result};
use ersatzrs_domain::{EntityId, MediaItem};
use sqlx::{Pool, Row};

use super::common::upsert_sql;
use super::common::{decode_enum_column, encode_enum, not_found};

#[derive(Clone)]
pub struct SqliteMediaItemRepository(pub Pool<crate::db::Db>);

#[async_trait]
impl MediaItemRepository for SqliteMediaItemRepository {
    async fn get_with_version(&self, id: EntityId) -> Result<MediaItem> {
        let row = sqlx::query(r#"SELECT * FROM "MediaItem" WHERE "Id" = ?"#)
            .bind(id)
            .fetch_one(&self.0)
            .await
            .map_err(|error| not_found("media item", id, error))?;
        map_media_item(&row)
    }

    async fn list_for_library_path(&self, path_id: EntityId) -> Result<Vec<MediaItem>> {
        let rows =
            sqlx::query(r#"SELECT * FROM "MediaItem" WHERE "LibraryPathId" = ? ORDER BY "Id""#)
                .bind(path_id)
                .fetch_all(&self.0)
                .await
                .repository()?;
        rows.iter().map(map_media_item).collect()
    }

    async fn find_by_path(&self, path: &str) -> Result<MediaItem> {
        let row = sqlx::query(
            r#"SELECT "mi".*
             FROM "MediaItem" AS "mi"
             JOIN "MediaVersion" AS "mv" ON (
                 "mv"."MovieId" = "mi"."Id"
                 OR "mv"."EpisodeId" = "mi"."Id"
                 OR "mv"."MusicVideoId" = "mi"."Id"
                 OR "mv"."OtherVideoId" = "mi"."Id"
                 OR "mv"."SongId" = "mi"."Id"
                 OR "mv"."ImageId" = "mi"."Id"
                 OR "mv"."RemoteStreamId" = "mi"."Id"
             )
             JOIN "MediaFile" AS "mf" ON "mf"."MediaVersionId" = "mv"."Id"
             WHERE "mf"."Path" = ?"#,
        )
        .bind(path)
        .fetch_one(&self.0)
        .await
        .repository()?;
        map_media_item(&row)
    }

    async fn upsert(&self, item: &MediaItem) -> Result<()> {
        sqlx::query(upsert_sql!(
            r#"INSERT INTO "MediaItem" (
                "Id", "LibraryPathId", "State", "ContentKind", "SubKind", "ParentMediaItemId"
            ) VALUES (?, ?, ?, ?, ?, ?)"#,
            &[&["Id"]],
        ))
        .bind(item.id)
        .bind(item.library_path_id)
        .bind(encode_enum(item.state))
        .bind(encode_enum(item.content_kind))
        .bind(item.sub_kind.as_deref())
        .bind(item.parent_media_item_id)
        .execute(&self.0)
        .await
        .repository()?;
        Ok(())
    }

    async fn delete_admin(&self, ids: &[EntityId]) -> Result<u64> {
        if ids.is_empty() {
            return Ok(0);
        }
        self.delete_media_items(Some(ids)).await
    }

    async fn empty_trash_admin(&self) -> Result<u64> {
        self.delete_media_items(None).await
    }
}

impl SqliteMediaItemRepository {
    async fn delete_media_items(&self, ids: Option<&[EntityId]>) -> Result<u64> {
        let predicate = match ids {
            Some(ids) => format!(r#""Id" IN ({})"#, vec!["?"; ids.len()].join(",")),
            None => r#""State" = 1"#.to_owned(),
        };
        let bind_ids = |sql: String| {
            let mut query = sqlx::query(sqlx::AssertSqlSafe(sql));
            for id in ids.unwrap_or_default() {
                query = query.bind(*id);
            }
            query
        };
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        // A projected item shares its Remote Stream's version. Detach just
        // the selected projection before the subtype's delete cascade reaches
        // the version and its file. Deleting the source still cascades.
        for column in [
            "MovieId",
            "EpisodeId",
            "MusicVideoId",
            "OtherVideoId",
            "SongId",
            "ImageId",
        ] {
            bind_ids(format!(
                r#"UPDATE "MediaVersion" SET "{column}" = NULL
                   WHERE "RemoteStreamId" IS NOT NULL
                     AND "{column}" IN (SELECT "Id" FROM "MediaItem" WHERE {predicate})"#
            ))
            .execute(&mut *tx)
            .await
            .repository()?;
        }
        let deleted = bind_ids(format!(r#"DELETE FROM "MediaItem" WHERE {predicate}"#))
            .execute(&mut *tx)
            .await
            .repository()?
            .rows_affected();
        tx.commit().await.repository()?;
        Ok(deleted)
    }
}

fn map_media_item(row: &DbRow) -> Result<MediaItem> {
    Ok(MediaItem {
        id: row.try_get("Id").repository()?,
        library_path_id: row.try_get("LibraryPathId").repository()?,
        collection_ids: Vec::new(),
        addon_media_list_item_ids: Vec::new(),
        state: decode_enum_column("media item state", row, "State")?,
        content_kind: decode_enum_column("content kind", row, "ContentKind")?,
        sub_kind: row.try_get("SubKind").repository()?,
        parent_media_item_id: row.try_get("ParentMediaItemId").repository()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::{sqlite::SqlitePoolOptions, Executor as _};

    async fn trash_fixture() -> SqliteMediaItemRepository {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        pool.execute(
            r#"PRAGMA foreign_keys = ON;
               INSERT INTO "MediaSource" ("Id") VALUES (1);
               INSERT INTO "Library" ("Id", "MediaKind", "MediaSourceId") VALUES (1, 7, 1);
               INSERT INTO "LibraryPath" ("Id", "LibraryId") VALUES (1, 1);
               INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State") VALUES
                   (1, 1, 0), (2, 1, 0), (3, 1, 0), (4, 1, 0),
                   (11, 1, 1), (12, 1, 1), (13, 1, 0), (14, 1, 1);
               INSERT INTO "RemoteStream" ("Id") VALUES (1), (2), (3);
               INSERT INTO "Artist" ("Id") VALUES (4);
               INSERT INTO "MusicVideo" ("Id", "ArtistId") VALUES (11, 4);
               INSERT INTO "OtherVideo" ("Id") VALUES (12), (13), (14);
               INSERT INTO "MediaVersion" ("Id", "RemoteStreamId", "MusicVideoId", "OtherVideoId",
                   "DateAdded", "DateUpdated", "Duration", "Height", "Width", "VideoScanKind")
               VALUES
                   (21, 1, 11, NULL, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '00:02:00', 0, 0, 0),
                   (22, 2, NULL, 12, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '00:03:00', 0, 0, 0),
                   (23, 3, NULL, 13, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '00:04:00', 0, 0, 0),
                   (24, NULL, NULL, 14, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '00:05:00', 0, 0, 0);
               INSERT INTO "MediaFile" ("MediaVersionId", "Path", "PathHash") VALUES
                   (21, 'music.yml', 1), (22, 'short.yml', 2),
                   (23, 'other.yml', 3), (24, 'local.mkv', 4);"#,
        )
        .await
        .unwrap();
        SqliteMediaItemRepository(pool)
    }

    async fn playback_links(
        repo: &SqliteMediaItemRepository,
    ) -> Vec<(i64, Option<i64>, Option<i64>)> {
        sqlx::query_as(
            r#"SELECT "v"."Id", "v"."RemoteStreamId", COALESCE("v"."MusicVideoId", "v"."OtherVideoId")
               FROM "MediaVersion" AS "v"
               JOIN "MediaFile" AS "f" ON "f"."MediaVersionId" = "v"."Id"
               ORDER BY "v"."Id""#,
        )
        .fetch_all(&repo.0)
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn trash_preserves_shared_playback_links_and_removes_local_versions() {
        let repo = trash_fixture().await;
        assert_eq!(repo.delete_admin(&[11]).await.unwrap(), 1);
        assert_eq!(
            playback_links(&repo).await,
            [
                (21, Some(1), None),
                (22, Some(2), Some(12)),
                (23, Some(3), Some(13)),
                (24, None, Some(14)),
            ]
        );
        assert_eq!(repo.empty_trash_admin().await.unwrap(), 2);
        assert_eq!(
            playback_links(&repo).await,
            [
                (21, Some(1), None),
                (22, Some(2), None),
                (23, Some(3), Some(13))
            ]
        );
        assert_eq!(repo.delete_admin(&[3, 13]).await.unwrap(), 2);
        assert_eq!(playback_links(&repo).await.len(), 2);
    }

    #[tokio::test]
    async fn failed_trash_delete_rolls_back_projection_detach() {
        let repo = trash_fixture().await;
        let before = playback_links(&repo).await;
        repo.0
            .execute(
                r#"CREATE TRIGGER "RejectDelete" BEFORE DELETE ON "MediaItem"
               BEGIN SELECT RAISE(ABORT, 'delete blocked'); END;"#,
            )
            .await
            .unwrap();
        assert!(repo.empty_trash_admin().await.is_err());
        assert_eq!(playback_links(&repo).await, before);
    }
}
