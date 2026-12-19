//! Expiring, profile-scoped file review before explicit installation or import.

use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
};

use ersatzrs_domain::addon_file_review::{AddonFileKind, AddonFileReview};
use sqlx::{Row as _, SqliteConnection};
use uuid::Uuid;

use super::{
    addon_repository_bundles_folder, current_rid, database_error, extract_zip_safely, host_version,
    import_bundle, install_sideload, package_io_error, sha256_hex, validate_extracted_manifest,
    AddonError, AddonManifest, AddonRuntimeContext, DbPool, SourceSnapshot, MAX_PACKAGE_BYTES,
};

type Review = AddonFileReview<AddonManifest>;
const MAX_SLOTS: i64 = 4;
const MAX_STAGED_BYTES: i64 = 512 * 1024 * 1024;
const LIFETIME_SECONDS: i64 = 15 * 60;

fn staging_root() -> PathBuf {
    addon_repository_bundles_folder().with_file_name("file-reviews")
}

fn valid_token(token: &str) -> bool {
    token.len() == 36
        && Uuid::parse_str(token)
            .is_ok_and(|id| id.get_version_num() == 4 && id.to_string() == token)
}

pub(crate) async fn require_enabled(conn: &mut SqliteConnection) -> Result<(), AddonError> {
    let enabled: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "ConfigElement"
        WHERE "Key" = ? AND lower(trim("Value")) IN ('1', 'true', 'yes'))"#,
    )
    .bind(super::ALLOW_UNVERIFIED_SOURCES_KEY)
    .fetch_one(conn)
    .await
    .map_err(database_error)?;
    if enabled {
        Ok(())
    } else {
        Err(AddonError::UnknownSourcesDisabled)
    }
}

/// Delete expired, cancelled or consumed bytes and release their capacity.
/// The host also calls this on startup and during its background maintenance.
///
/// # Errors
/// Returns profile database or staging filesystem errors.
pub async fn cleanup(pool: &DbPool) -> Result<(), AddonError> {
    cleanup_in(pool, &staging_root()).await
}

async fn cleanup_in(pool: &DbPool, root: &Path) -> Result<(), AddonError> {
    let tokens: Vec<String> = sqlx::query_scalar(
        r#"SELECT "Token" FROM "AddonFileReview" WHERE "Expires" <= unixepoch()"#,
    )
    .fetch_all(pool)
    .await
    .map_err(database_error)?;
    if tokens.is_empty() {
        return Ok(());
    }
    // A creator may be between checking expiry and opening its file. Crossing
    // the same writer fence guarantees that it finished opening (or abandoned)
    // the file before cleanup examines its OS lock.
    crate::db::begin_write(pool)
        .await
        .map_err(database_error)?
        .commit()
        .await
        .map_err(database_error)?;
    for token in tokens {
        if !valid_token(&token) {
            return Err(AddonError::InvalidFileReview);
        }
        let directory = root.join(&token);
        let removed = tokio::task::spawn_blocking(move || retire_directory(&directory))
            .await
            .map_err(|_| AddonError::FileReviewBusy)?
            .map_err(package_io_error)?;
        if removed {
            sqlx::query(
                r#"DELETE FROM "AddonFileReview" WHERE "Token" = ? AND "Expires" <= unixepoch()"#,
            )
            .bind(token)
            .execute(pool)
            .await
            .map_err(database_error)?;
        }
    }
    Ok(())
}

fn retire_directory(directory: &Path) -> std::io::Result<bool> {
    // An expired request may still be extracting on a blocking thread. Its
    // file lock is released by cancellation/completion or by process death.
    let archive = match File::open(directory.join("archive.zip")) {
        Ok(file) => Some(file),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return Err(error),
    };
    if let Some(ref file) = archive {
        match file.try_lock() {
            Ok(()) => {}
            Err(std::fs::TryLockError::WouldBlock) => return Ok(false),
            Err(std::fs::TryLockError::Error(error)) => return Err(error),
        }
    }
    // No new opener can reserve an expired token. Close our inspection handle
    // before removing the directory so Windows can finish deleting the file.
    drop(archive);
    match std::fs::remove_dir_all(directory) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(true),
        Err(error) => Err(error),
    }
}

/// Inspect one ZIP using the same safe extraction and manifest rules as installation.
///
/// # Errors
/// Rejects disabled unknown sources, unsafe or ambiguous ZIPs and exhausted profile capacity.
pub async fn prepare(pool: &DbPool, archive: Vec<u8>) -> Result<Review, AddonError> {
    prepare_in(pool, archive, &staging_root()).await
}

async fn prepare_in(pool: &DbPool, archive: Vec<u8>, root: &Path) -> Result<Review, AddonError> {
    let size = i64::try_from(archive.len()).map_err(|_| AddonError::InvalidFileReview)?;
    if !(1..=MAX_STAGED_BYTES).contains(&size) {
        return Err(AddonError::InvalidFileReview);
    }
    cleanup_in(pool, root).await?;
    let token = Uuid::new_v4().to_string();
    let mut tx = crate::db::begin_write(pool).await.map_err(database_error)?;
    require_enabled(&mut tx).await?;
    let slot = sqlx::query(
        r#"INSERT INTO "AddonFileReview" ("Token", "Size", "Expires")
        SELECT ?, ?, unixepoch() + ? WHERE (SELECT COUNT(*) FROM "AddonFileReview") < ?
            AND (SELECT COALESCE(SUM("Size"), 0) FROM "AddonFileReview") <= ?"#,
    )
    .bind(&token)
    .bind(size)
    .bind(LIFETIME_SECONDS)
    .bind(MAX_SLOTS)
    .bind(MAX_STAGED_BYTES - size)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if slot.rows_affected() != 1 {
        return Err(AddonError::FileReviewBusy);
    }
    tx.commit().await.map_err(database_error)?;
    let result = inspect_and_save(pool, root, &token, archive).await;
    if result.is_err() {
        expire(pool, &token).await?;
        cleanup_in(pool, root).await?;
    }
    result
}

async fn inspect_and_save(
    pool: &DbPool,
    root: &Path,
    token: &str,
    archive: Vec<u8>,
) -> Result<Review, AddonError> {
    // Reserve in SQLite before creating anything on disk. A stopped process
    // always leaves a known row that owns its private directory.
    tokio::fs::create_dir_all(root)
        .await
        .map_err(package_io_error)?;
    let directory = root.join(token);
    let mut tx = crate::db::begin_write(pool).await.map_err(database_error)?;
    let live: bool = sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "AddonFileReview" WHERE "Token" = ? AND "Expires" > unixepoch())"#)
        .bind(token).fetch_one(&mut *tx).await.map_err(database_error)?;
    if !live {
        return Err(AddonError::FileReviewExpired);
    }
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)] // Windows inherits the profile owner's directory ACL.
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder
        .recursive(false)
        .create(&directory)
        .map_err(package_io_error)?;
    let mut file = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(directory.join("archive.zip"))
        .map_err(package_io_error)?;
    file.try_lock().map_err(|_| AddonError::FileReviewBusy)?;
    tx.commit().await.map_err(database_error)?;

    let size = archive.len() as u64;
    let (file, extracted, digest) = tokio::task::spawn_blocking(move || {
        file.write_all(&archive).map_err(package_io_error)?;
        let extracted = tempfile::Builder::new()
            .prefix("inspection-")
            .tempdir_in(directory)
            .map_err(package_io_error)?;
        extract_zip_safely(&archive, extracted.path())
            .map_err(|_| AddonError::InvalidFileReview)?;
        Ok::<_, AddonError>((file, extracted, sha256_hex(&archive)))
    })
    .await
    .map_err(|_| AddonError::InvalidFileReview)??;

    let package = inspect_package_kind(extracted.path(), size).await?;
    let mut tx = crate::db::begin_write(pool).await.map_err(database_error)?;
    require_enabled(&mut tx).await?;
    let (id, addon) = identity(&package);
    let previous = previous_state(&mut tx, id, addon).await?;
    let repository_id = (!addon).then(|| id.to_owned());
    let review = Review {
        token: token.to_owned(),
        package,
    };
    let document = serde_json::to_string(&review).map_err(|_| AddonError::InvalidFileReview)?;
    let updated = sqlx::query(
        r#"UPDATE "AddonFileReview" SET "Review" = ?, "Sha256" = ?, "PreviousState" = ?, "RepositoryId" = ?
        WHERE "Token" = ? AND "Expires" > unixepoch() AND "Review" IS NULL"#,
    )
    .bind(document)
    .bind(digest)
    .bind(previous).bind(repository_id)
    .bind(token)
    .execute(&mut *tx)
    .await
    .map_err(database_error)?;
    if updated.rows_affected() != 1 {
        return Err(AddonError::FileReviewExpired);
    }
    tx.commit().await.map_err(database_error)?;
    // Extraction is solely for inspection. Only the original ZIP survives to confirmation.
    tokio::task::spawn_blocking(move || {
        let _owner = file;
        extracted.close()
    })
    .await
    .map_err(|_| AddonError::FileReviewBusy)?
    .map_err(package_io_error)?;
    Ok(review)
}

async fn inspect_package_kind(
    root: &Path,
    size: u64,
) -> Result<AddonFileKind<AddonManifest>, AddonError> {
    match (
        root.join("addon.toml").is_file(),
        root.join("repository.toml").is_file(),
    ) {
        (true, false) if size <= MAX_PACKAGE_BYTES => {
            let manifest = validate_extracted_manifest(root, current_rid()?)
                .await
                .map_err(|_| AddonError::InvalidFileReview)?;
            if !manifest.host_version.matches(&host_version()?) {
                return Err(AddonError::InvalidFileReview);
            }
            Ok(AddonFileKind::Addon {
                manifest: Box::new(manifest),
            })
        }
        (false, true) => {
            let snapshot = SourceSnapshot::read(root)
                .await
                .map_err(|_| AddonError::InvalidFileReview)?;
            Ok(AddonFileKind::Repository {
                id: snapshot.manifest.id,
                name: snapshot.manifest.name,
                offers: snapshot.offers.len(),
            })
        }
        _ => Err(AddonError::InvalidFileReview),
    }
}

fn identity(package: &AddonFileKind<AddonManifest>) -> (&str, bool) {
    match package {
        AddonFileKind::Addon { manifest } => (&manifest.id, true),
        AddonFileKind::Repository { id, .. } => (id, false),
    }
}

async fn previous_state(
    conn: &mut SqliteConnection,
    id: &str,
    addon: bool,
) -> Result<Option<String>, AddonError> {
    if addon {
        sqlx::query_scalar(r#"SELECT "StateRevision" FROM "AddonInstallation" WHERE "AddonId" = ?"#)
            .bind(id)
            .fetch_optional(conn)
            .await
            .map_err(database_error)
    } else {
        sqlx::query_scalar(
            r#"SELECT json_array("Kind", "StateRevision", "RootPath", "ContentSha256")
            FROM "AddonSource" WHERE "Id" = ?"#,
        )
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(database_error)
    }
}

/// Load the reviewed identity and permissions, without reading or executing package files.
///
/// # Errors
/// Rejects invalid, expired or consumed tokens.
pub async fn get(pool: &DbPool, token: &str) -> Result<Review, AddonError> {
    if !valid_token(token) {
        return Err(AddonError::FileReviewExpired);
    }
    let document: String = sqlx::query_scalar(
        r#"SELECT "Review" FROM "AddonFileReview"
        WHERE "Token" = ? AND "Expires" > unixepoch() AND "Review" IS NOT NULL"#,
    )
    .bind(token)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?
    .ok_or(AddonError::FileReviewExpired)?;
    serde_json::from_str(&document).map_err(|_| AddonError::InvalidFileReview)
}

async fn expire(pool: &DbPool, token: &str) -> Result<(), AddonError> {
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Expires" = 0 WHERE "Token" = ?"#)
        .bind(token)
        .execute(pool)
        .await
        .map_err(database_error)?;
    Ok(())
}

/// Discard an unconfirmed file, including after Unknown sources has been turned off.
///
/// # Errors
/// Rejects an active confirmation or a token that is no longer available.
pub async fn cancel(pool: &DbPool, token: &str) -> Result<(), AddonError> {
    cancel_in(pool, token, &staging_root()).await
}

async fn cancel_in(pool: &DbPool, token: &str, root: &Path) -> Result<(), AddonError> {
    get(pool, token).await?;
    let updated = sqlx::query(r#"UPDATE "AddonFileReview" SET "Expires" = 0
        WHERE "Token" = ? AND "Expires" > unixepoch() AND ("Claim" IS NULL OR "ClaimExpires" <= unixepoch())"#)
        .bind(token).execute(pool).await.map_err(database_error)?;
    if updated.rows_affected() != 1 {
        return Err(AddonError::FileReviewBusy);
    }
    cleanup_in(pool, root).await
}

pub(super) struct Publication {
    token: String,
    claim: String,
}

impl Publication {
    pub(super) async fn consume(
        &self,
        conn: &mut SqliteConnection,
        id: &str,
        addon: bool,
    ) -> Result<(), AddonError> {
        require_enabled(conn).await?;
        let current = previous_state(conn, id, addon).await?;
        let updated = sqlx::query(r#"UPDATE "AddonFileReview" SET "Expires" = 0, "Claim" = NULL, "ClaimExpires" = NULL
            WHERE "Token" = ? AND "Claim" = ? AND "Expires" > unixepoch() AND "PreviousState" IS ?"#)
            .bind(&self.token).bind(&self.claim).bind(current).execute(conn).await.map_err(database_error)?;
        if updated.rows_affected() != 1 {
            return Err(AddonError::OfferChanged);
        }
        Ok(())
    }
}

/// Commit the exact reviewed upload via the ordinary package installer or offline importer.
///
/// # Errors
/// Rejects disabled trust, stale ownership, modified staged bytes and duplicate confirmation.
pub async fn confirm(
    pool: &DbPool,
    token: &str,
    runtime: &AddonRuntimeContext,
) -> Result<Review, AddonError> {
    confirm_in(
        pool,
        token,
        runtime,
        &staging_root(),
        &addon_repository_bundles_folder(),
    )
    .await
}

async fn confirm_in(
    pool: &DbPool,
    token: &str,
    runtime: &AddonRuntimeContext,
    root: &Path,
    bundle_root: &Path,
) -> Result<Review, AddonError> {
    let review = get(pool, token).await?;
    let claim = Uuid::new_v4().to_string();
    let mut tx = crate::db::begin_write(pool).await.map_err(database_error)?;
    require_enabled(&mut tx).await?;
    let row = sqlx::query(r#"UPDATE "AddonFileReview" SET "Claim" = ?, "ClaimExpires" = unixepoch() + 180
        WHERE "Token" = ? AND "Expires" > unixepoch() AND ("Claim" IS NULL OR "ClaimExpires" <= unixepoch())
        RETURNING "Size", "Sha256", "PreviousState""#)
        .bind(&claim).bind(token).fetch_optional(&mut *tx).await.map_err(database_error)?.ok_or(AddonError::FileReviewBusy)?;
    let (id, addon) = identity(&review.package);
    if previous_state(&mut tx, id, addon).await?
        != row.try_get("PreviousState").map_err(database_error)?
    {
        return Err(AddonError::OfferChanged);
    }
    tx.commit().await.map_err(database_error)?;
    let publication = Publication {
        token: token.to_owned(),
        claim,
    };
    let result: Result<(), AddonError> = async {
        let path = root.join(token).join("archive.zip");
        let size: i64 = row.try_get("Size").map_err(database_error)?;
        if !(1..=MAX_STAGED_BYTES).contains(&size) {
            return Err(AddonError::InvalidFileReview);
        }
        let digest: String = row.try_get("Sha256").map_err(database_error)?;
        let bytes = tokio::task::spawn_blocking(move || {
            let mut bytes = vec![];
            File::open(path)
                .map_err(package_io_error)?
                .take(u64::try_from(size).map_err(|_| AddonError::InvalidFileReview)? + 1)
                .read_to_end(&mut bytes)
                .map_err(package_io_error)?;
            if usize::try_from(size) != Ok(bytes.len()) || sha256_hex(&bytes) != digest {
                return Err(AddonError::InvalidFileReview);
            }
            Ok(bytes)
        })
        .await
        .map_err(|_| AddonError::InvalidFileReview)??;
        match &review.package {
            AddonFileKind::Addon { .. } => {
                install_sideload(pool, bytes, runtime, Some(&publication)).await?;
            }
            AddonFileKind::Repository { .. } => {
                import_bundle(pool, bytes, bundle_root, Some(&publication)).await?;
            }
        }
        Ok(())
    }
    .await;
    if result.is_err() {
        sqlx::query(r#"UPDATE "AddonFileReview" SET "Claim" = NULL, "ClaimExpires" = NULL WHERE "Token" = ? AND "Claim" = ?"#)
            .bind(token).bind(&publication.claim).execute(pool).await.map_err(database_error)?;
    }
    result?;
    // The writer already committed and invalidated this token. A subsequent
    // maintenance tick retries physical cleanup if the storage is briefly busy.
    if cleanup_in(pool, root).await.is_err() {
        tracing::warn!("deferred cleanup for a committed add-on file review");
    }
    Ok(review)
}

#[cfg(test)]
mod tests;
