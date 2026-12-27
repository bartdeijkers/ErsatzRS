use crate::db::DbRow;
use crate::repositories::SqlxResultExt as _;
use async_trait::async_trait;
use ersatzrs_core::repositories::{MediaItemRepository, Result};
use ersatzrs_domain::{EntityId, MediaItem, MediaItemState};
use sqlx::{Pool, Row};

use super::common::{decode_enum_column, decode_message, encode_enum, not_found, upsert_sql};

#[derive(Clone)]
pub struct SqliteMediaItemRepository(pub Pool<crate::db::Db>);

#[async_trait]
impl MediaItemRepository for SqliteMediaItemRepository {
    async fn release_idle_memory(&self, force: bool) -> Result<()> {
        use sqlx::Connection as _;
        // Only borrow idle connections. Avoid competing with streams for the pool.
        let mut idle = Vec::new();
        for _ in 0..self.0.num_idle() {
            let Some(connection) = self.0.try_acquire() else {
                break;
            };
            idle.push(connection);
            if !force {
                break;
            }
        }
        for mut connection in idle {
            if force {
                connection.clear_cached_statements().await.repository()?;
            }
            sqlx::query("PRAGMA shrink_memory")
                .persistent(false)
                .execute(&mut *connection)
                .await
                .repository()?;
        }
        Ok(())
    }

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
        self.delete_media_items(Deletion::Explicit(ids)).await
    }

    async fn delete_selected_trash_admin(&self, ids: &[EntityId]) -> Result<u64> {
        self.delete_media_items(Deletion::SelectedTrash(ids)).await
    }

    async fn empty_trash_admin(&self) -> Result<u64> {
        self.delete_media_items(Deletion::AllTrash).await
    }
}

enum Deletion<'a> {
    Explicit(&'a [EntityId]),
    SelectedTrash(&'a [EntityId]),
    AllTrash,
}

impl SqliteMediaItemRepository {
    async fn delete_media_items(&self, deletion: Deletion<'_>) -> Result<u64> {
        if matches!(
            deletion,
            Deletion::Explicit([]) | Deletion::SelectedTrash([])
        ) {
            return Ok(0);
        }
        let encode_ids = |ids: &[EntityId]| {
            serde_json::to_string(ids)
                .map_err(|error| decode_message("media deletion IDs", &error.to_string()))
        };
        // Resolve trash membership once under BEGIN IMMEDIATE. A scan may
        // have recovered an item after selection but cannot change the set
        // between detaching shared versions and deleting their projections.
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let missing = encode_enum(MediaItemState::FileNotFound);
        let targets: String = match deletion {
            Deletion::Explicit(ids) => encode_ids(ids)?,
            Deletion::SelectedTrash(ids) => sqlx::query_scalar(
                r#"SELECT json_group_array("Id") FROM "MediaItem"
                   WHERE "State" = ? AND "Id" IN (SELECT "value" FROM json_each(?))"#,
            )
            .bind(missing)
            .bind(encode_ids(ids)?)
            .fetch_one(&mut *tx)
            .await
            .repository()?,
            Deletion::AllTrash => sqlx::query_scalar(
                r#"SELECT json_group_array("Id") FROM "MediaItem" WHERE "State" = ?"#,
            )
            .bind(missing)
            .fetch_one(&mut *tx)
            .await
            .repository()?,
        };
        if targets == "[]" {
            tx.commit().await.repository()?;
            return Ok(0);
        }

        // Bind the same ID set for every subtype without a per-ID variable
        // limit. Explicit removal of a Remote Stream still cascades to its file.
        for column in [
            "MovieId",
            "EpisodeId",
            "MusicVideoId",
            "OtherVideoId",
            "SongId",
            "ImageId",
        ] {
            sqlx::query(sqlx::AssertSqlSafe(format!(
                r#"UPDATE "MediaVersion" SET "{column}" = NULL
                   WHERE "RemoteStreamId" IS NOT NULL
                     AND "{column}" IN (SELECT "value" FROM json_each(?))"#
            )))
            .bind(&targets)
            .execute(&mut *tx)
            .await
            .repository()?;
        }
        let deleted = sqlx::query(
            r#"DELETE FROM "MediaItem" WHERE "Id" IN (SELECT "value" FROM json_each(?))"#,
        )
        .bind(&targets)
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
    async fn selected_trash_rechecks_recovered_sources_and_projections() {
        let repo = trash_fixture().await;
        repo.0
            .execute(r#"UPDATE "MediaItem" SET "State" = 1 WHERE "Id" = 1"#)
            .await
            .unwrap();
        let selection: Vec<i64> =
            sqlx::query_scalar(r#"SELECT "Id" FROM "MediaItem" WHERE "State" = 1 ORDER BY "Id""#)
                .fetch_all(&repo.0)
                .await
                .unwrap();
        assert_eq!(selection, [1, 11, 12, 14]);

        // The scanner recovers the owner and its video before confirmation.
        repo.0
            .execute(r#"UPDATE "MediaItem" SET "State" = 0 WHERE "Id" IN (1, 11)"#)
            .await
            .unwrap();
        assert_eq!(
            repo.delete_selected_trash_admin(&selection).await.unwrap(),
            2
        );
        assert_eq!(
            playback_links(&repo).await,
            [
                (21, Some(1), Some(11)),
                (22, Some(2), None),
                (23, Some(3), Some(13)),
            ]
        );
        assert_eq!(
            repo.delete_selected_trash_admin(&selection).await.unwrap(),
            0
        );
    }

    #[tokio::test]
    async fn empty_trash_does_not_rescan_the_library_for_each_subtype() {
        use std::sync::{
            atomic::{AtomicUsize, Ordering},
            Arc,
        };

        let repo = trash_fixture().await;
        repo.0
            .execute(
                r#"WITH RECURSIVE items(id) AS (
                       VALUES (100) UNION ALL SELECT id + 1 FROM items WHERE id < 20100
                   ) INSERT INTO "MediaItem" ("Id", "LibraryPathId", "State")
                     SELECT id, 1, 0 FROM items"#,
            )
            .await
            .unwrap();

        // Compare SQLite VM work against one scan on the same connection.
        // This avoids relying on the machine's speed or wall-clock timings.
        let ticks = Arc::new(AtomicUsize::new(0));
        let counter = ticks.clone();
        let mut connection = repo.0.acquire().await.unwrap();
        connection
            .lock_handle()
            .await
            .unwrap()
            .set_progress_handler(100, move || {
                counter.fetch_add(1, Ordering::Relaxed);
                true
            });
        let count: i64 =
            sqlx::query_scalar(r#"SELECT COUNT(*) FROM "MediaItem" WHERE "State" = 1"#)
                .fetch_one(&mut *connection)
                .await
                .unwrap();
        assert_eq!(count, 3);
        let scan = ticks.swap(0, Ordering::Relaxed);
        drop(connection);
        assert_eq!(repo.empty_trash_admin().await.unwrap(), 3);
        let total = ticks.load(Ordering::Relaxed);
        assert!(
            total < 2 * scan,
            "empty trash took {total} ticks, one scan took {scan}"
        );
    }

    #[tokio::test]
    async fn trash_preserves_shared_playback_links_and_removes_local_versions() {
        let repo = trash_fixture().await;
        assert_eq!(repo.delete_selected_trash_admin(&[]).await.unwrap(), 0);
        assert_eq!(
            repo.delete_selected_trash_admin(&[11, 11, 999])
                .await
                .unwrap(),
            1
        );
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
        assert_eq!(repo.empty_trash_admin().await.unwrap(), 0);
        // Explicit source removal still cascades even for an active owner.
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
        assert!(repo.delete_selected_trash_admin(&[11]).await.is_err());
        assert_eq!(playback_links(&repo).await, before);
        assert!(repo.empty_trash_admin().await.is_err());
        assert_eq!(playback_links(&repo).await, before);
    }
}
