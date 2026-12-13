//! Offline profile identity and first-run settings for ADR 0149.
use crate::db::{DbPool, DEFAULT_SQLITE_FILE_NAME};
use ersatzrs_domain::{
    CONFIG_KEY_FIRST_CHANNEL_SETUP, CONFIG_KEY_HDHR_UUID, CONFIG_KEY_PAGES_LANGUAGE,
};
use sqlx::{sqlite::SqliteConnectOptions, Connection, SqliteConnection};
use std::path::Path;
use uuid::Uuid;

/// Check an existing server without creating a database or migrating it.
///
/// # Errors
/// Returns an error for an unreadable or unrecognized database.
pub async fn identity(root: &Path) -> Result<Uuid, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(root.join(DEFAULT_SQLITE_FILE_NAME))
        .read_only(true)
        .immutable(true);
    let mut connection = SqliteConnection::connect_with(&options).await?;
    let value = sqlx::query_scalar::<_, String>(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" IN (?, 'HDHR.DeviceUuid')
           AND EXISTS (SELECT 1 FROM "_sqlx_migrations" WHERE "success" = 1)
           ORDER BY "Key" = ? DESC LIMIT 1"#,
    )
    .bind(CONFIG_KEY_HDHR_UUID)
    .bind(CONFIG_KEY_HDHR_UUID)
    .fetch_one(&mut connection)
    .await?;
    connection.close().await?;
    Uuid::parse_str(value.trim()).map_err(|_| sqlx::Error::RowNotFound)
}

/// Re-enter the library step only in the database created for this selection.
///
/// # Errors
/// Rejects databases without the initial invitation and rolls back both writes.
pub async fn resume_new(pool: &DbPool, language: &str) -> Result<(), sqlx::Error> {
    let mut tx = crate::db::begin_write(pool).await?;
    let changed = sqlx::query(
        r#"UPDATE "ConfigElement" SET "Value" = 'new' WHERE "Key" = ? AND "Value" = 'welcome'"#,
    )
    .bind(CONFIG_KEY_FIRST_CHANNEL_SETUP)
    .execute(&mut *tx)
    .await?;
    if changed.rows_affected() != 1 {
        return Err(sqlx::Error::RowNotFound);
    }
    sqlx::query(r#"UPDATE "ConfigElement" SET "Value" = ? WHERE "Key" = ?"#)
        .bind(language)
        .bind(CONFIG_KEY_PAGES_LANGUAGE)
        .execute(&mut *tx)
        .await?;
    tx.commit().await
}
