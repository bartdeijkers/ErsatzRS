//! Image folder overrides and the materialized duration used by playout.
use super::SqlxResultExt as _;
use crate::db::{begin_write, DbPool};
use ersatzrs_core::repositories::{AdminImageFolder, RepositoryError, Result};
use sqlx::{Row, SqliteConnection};

pub(super) async fn list(pool: &DbPool) -> Result<Vec<AdminImageFolder>> {
    sqlx::query(
        r#"SELECT f."Id", f."Path", d."DurationSeconds" FROM "LibraryFolder" f
           JOIN "LibraryPath" p ON p."Id" = f."LibraryPathId"
           JOIN "Library" l ON l."Id" = p."LibraryId"
           LEFT JOIN "ImageFolderDuration" d ON d."LibraryFolderId" = f."Id"
           WHERE l."MediaKind" IN (6, 'Images') AND f."Path" IS NOT NULL
           ORDER BY f."Path", f."Id""#,
    )
    .fetch_all(pool)
    .await
    .repository()?
    .into_iter()
    .map(|row| {
        Ok(AdminImageFolder {
            id: row.try_get("Id").repository()?,
            path: row.try_get("Path").repository()?,
            duration_seconds: row.try_get("DurationSeconds").repository()?,
        })
    })
    .collect()
}

/// Resolve inside the caller's write transaction. UNION stops malformed parent
/// cycles and the path constraint prevents inheriting from another library.
///
/// # Errors
/// Returns a storage error if the folder hierarchy cannot be read.
pub async fn effective_duration(conn: &mut SqliteConnection, folder: i64) -> Result<Option<f64>> {
    sqlx::query_scalar(
        r#"WITH RECURSIVE ancestors("Id", "ParentId", "LibraryPathId", "Seconds") AS (
             SELECT f."Id", f."ParentId", f."LibraryPathId", d."DurationSeconds"
             FROM "LibraryFolder" f LEFT JOIN "ImageFolderDuration" d ON d."LibraryFolderId" = f."Id"
             WHERE f."Id" = ?
             UNION
             SELECT p."Id", p."ParentId", p."LibraryPathId", d."DurationSeconds"
             FROM ancestors a JOIN "LibraryFolder" p
               ON p."Id" = a."ParentId" AND p."LibraryPathId" = a."LibraryPathId"
             LEFT JOIN "ImageFolderDuration" d ON d."LibraryFolderId" = p."Id"
             WHERE a."Seconds" IS NULL
           ) SELECT "Seconds" FROM ancestors WHERE "Seconds" IS NOT NULL LIMIT 1"#,
    )
    .bind(folder)
    .fetch_optional(conn)
    .await
    .repository()
}

pub(super) async fn set(pool: &DbPool, id: i64, seconds: Option<f64>) -> Result<()> {
    let seconds = seconds
        .map(|value| {
            let invalid = || RepositoryError::Validation {
                field: "DurationSeconds",
                message: "Invalid image duration".into(),
            };
            if !value.is_finite() {
                return Err(invalid());
            }
            let seconds = value.max(0.01);
            let duration =
                std::time::Duration::try_from_secs_f64(seconds).map_err(|_| invalid())?;
            ersatzrs_time::Duration::from_std(duration).map_err(|_| invalid())?;
            Ok(seconds)
        })
        .transpose()?;
    let mut tx = begin_write(pool).await.repository()?;
    sqlx::query_scalar::<_, i64>(
        r#"SELECT f."Id" FROM "LibraryFolder" f
           JOIN "LibraryPath" p ON p."Id" = f."LibraryPathId"
           JOIN "Library" l ON l."Id" = p."LibraryId"
           WHERE f."Id" = ? AND l."MediaKind" IN (6, 'Images')"#,
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await
    .repository()?
    .ok_or(RepositoryError::NotFound {
        kind: "image folder",
        id,
    })?;
    if let Some(duration) = seconds {
        sqlx::query(
            r#"INSERT INTO "ImageFolderDuration" ("LibraryFolderId", "DurationSeconds") VALUES (?, ?)
               ON CONFLICT("LibraryFolderId") DO UPDATE SET "DurationSeconds" = excluded."DurationSeconds""#,
        ).bind(id).bind(duration).execute(&mut *tx).await.repository()?;
    } else {
        sqlx::query(r#"DELETE FROM "ImageFolderDuration" WHERE "LibraryFolderId" = ?"#)
            .bind(id)
            .execute(&mut *tx)
            .await
            .repository()?;
    }
    let duration = effective_duration(&mut tx, id).await?;
    // A child's explicit override shields its entire subtree from this edit.
    sqlx::query(
        r#"WITH RECURSIVE affected("Id", "LibraryPathId") AS (
             SELECT "Id", "LibraryPathId" FROM "LibraryFolder" WHERE "Id" = ?
             UNION
             SELECT c."Id", c."LibraryPathId" FROM affected a JOIN "LibraryFolder" c
               ON c."ParentId" = a."Id" AND c."LibraryPathId" = a."LibraryPathId"
             WHERE NOT EXISTS (SELECT 1 FROM "ImageFolderDuration" WHERE "LibraryFolderId" = c."Id")
           )
           UPDATE "ImageMetadata" SET "DurationSeconds" = ?
           WHERE "ImageId" IN (
             SELECT v."ImageId" FROM affected a JOIN "MediaFile" f ON f."LibraryFolderId" = a."Id"
             JOIN "MediaVersion" v ON v."Id" = f."MediaVersionId" WHERE v."ImageId" IS NOT NULL
           )"#,
    )
    .bind(id)
    .bind(duration)
    .execute(&mut *tx)
    .await
    .repository()?;
    tx.commit().await.repository()
}
