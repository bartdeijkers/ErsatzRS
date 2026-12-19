//! File reservations survive a cancelled request or process shutdown. Both
//! publishing and recovery claim them under the same SQLite write lock.

use super::{begin_write, DbPool, ImportError, SqliteConnection, Uuid, ValidatedPackage};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::io::AsyncWriteExt as _;

pub(super) struct Files {
    pub logo: Asset,
    pub images: Vec<Asset>,
}

pub(super) struct Asset {
    pub name: String,
    pub path: PathBuf,
}

impl Asset {
    pub async fn write(&self, bytes: &[u8]) -> Result<(), ImportError> {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&self.path)
            .await?;
        file.write_all(bytes).await?;
        file.flush().await?;
        file.sync_all().await?;
        Ok(())
    }
}

async fn directory(root: &Path, logo: bool) -> Result<PathBuf, ImportError> {
    let mut path = root.to_path_buf();
    let components: &[&str] = if logo {
        &["iptv", "logos"]
    } else {
        &["channel-packages"]
    };
    for component in components {
        path.push(component);
        match fs::create_dir(&path).await {
            Ok(()) => (),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                if !fs::symlink_metadata(&path).await?.is_dir() {
                    return Err(ImportError::Storage);
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Ok(path)
}

pub(super) async fn reserve(
    conn: &mut SqliteConnection,
    root: &Path,
    import_id: &str,
    package: &ValidatedPackage,
) -> Result<Files, ImportError> {
    fs::create_dir_all(root).await?;
    let mut images = Vec::new();
    let logo = reserve_asset(conn, root, import_id, true).await?;
    for _ in &package.manifest.graphics {
        images.push(reserve_asset(conn, root, import_id, false).await?);
    }
    Ok(Files { logo, images })
}

async fn reserve_asset(
    conn: &mut SqliteConnection,
    root: &Path,
    import_id: &str,
    logo: bool,
) -> Result<Asset, ImportError> {
    let name = format!("{}.png", Uuid::new_v4());
    let path = directory(root, logo).await?.join(&name);
    match fs::symlink_metadata(&path).await {
        Err(error) if error.kind() == ErrorKind::NotFound => (),
        _ => return Err(ImportError::Storage),
    }
    sqlx::query(
        r#"INSERT INTO "ChannelPackagePending" ("FileName", "ImportId", "IsLogo") VALUES (?, ?, ?)"#,
    )
    .bind(&name)
    .bind(import_id)
    .bind(logo)
    .execute(conn)
    .await?;
    Ok(Asset { name, path })
}

impl Files {
    pub async fn claim(
        &self,
        conn: &mut SqliteConnection,
        import_id: &str,
    ) -> Result<(), ImportError> {
        let deleted = sqlx::query(r#"DELETE FROM "ChannelPackagePending" WHERE "ImportId" = ?"#)
            .bind(import_id)
            .execute(conn)
            .await?;
        if deleted.rows_affected() != self.images.len() as u64 + 1 {
            return Err(ImportError::Storage);
        }
        Ok(())
    }
}

/// Remove files owned by unpublished imports before accepting new requests.
///
/// # Errors
/// An invalid reservation or failed removal keeps the journal for a retry.
pub async fn recover_channel_package_imports(
    pool: &DbPool,
    data_root: &Path,
) -> Result<(), ImportError> {
    cleanup(pool, data_root, None).await
}

pub(super) async fn cleanup(
    pool: &DbPool,
    root: &Path,
    import_id: Option<&str>,
) -> Result<(), ImportError> {
    let mut tx = begin_write(pool).await?;
    let pending: Vec<(String, bool)> = sqlx::query_as(
        r#"DELETE FROM "ChannelPackagePending" WHERE (? IS NULL OR "ImportId" = ?)
           RETURNING "FileName", "IsLogo""#,
    )
    .bind(import_id)
    .bind(import_id)
    .fetch_all(&mut *tx)
    .await?;
    for (name, logo) in pending {
        let id = name.strip_suffix(".png").ok_or(ImportError::Storage)?;
        if !Uuid::try_parse(id).is_ok_and(|uuid| uuid.to_string() == id) {
            return Err(ImportError::Storage);
        }
        let path = directory(root, logo).await?.join(name);
        match fs::remove_file(path).await {
            Ok(()) => (),
            Err(error) if error.kind() == ErrorKind::NotFound => (),
            Err(error) => return Err(error.into()),
        }
    }
    tx.commit().await?;
    Ok(())
}
