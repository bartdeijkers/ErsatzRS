//! Publish only the disabled channel and its local images (ADR 0152).
//! The original archive is retained for later ingestion. No feed is fetched.

use super::{validate_package, ValidatedPackage};
use crate::addons::{review::require_enabled, AddonError};
use crate::db::{begin_write, DbPool};
use crate::repositories::{
    common::encode_datetime, insert_graphics_element, insert_package_channel,
};
use ersatzrs_addon_contract::channel_package::{ChannelGraphic, GraphicPosition};
use ersatzrs_domain::{
    GraphicsElement, GraphicsElementConfig, GraphicsElementKind, ImageGraphicsConfig,
    WatermarkLocation,
};
use ersatzrs_time::Utc;
use sqlx::SqliteConnection;
use std::path::Path;
use uuid::Uuid;

mod assets;
pub use assets::recover_channel_package_imports;

/// Safe error categories for the administrator. Never forward provider,
/// filesystem, archive or database details to the client.
#[derive(Clone, Copy, Debug, thiserror::Error, PartialEq, Eq)]
pub enum ImportError {
    #[error("unknown sources must be enabled")]
    UnknownSourcesDisabled,
    #[error("invalid channel package")]
    InvalidPackage,
    #[error("the reviewed revision has changed")]
    Stale,
    #[error("this package already owns a channel")]
    AlreadyImported,
    #[error("channel package storage unavailable")]
    Storage,
}

impl From<sqlx::Error> for ImportError {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}

impl From<std::io::Error> for ImportError {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}

/// Confirm the exact zip reviewed by the administrator. The caller supplies
/// the same root as `file_system_layout::data_folder()`.
///
/// # Errors
/// Rejects invalid, stale, untrusted or previously installed packages.
/// A storage failure leaves no partially committed channel.
pub async fn import_channel_package(
    pool: &DbPool,
    data_root: &Path,
    bytes: Vec<u8>,
    expected_sha256: &str,
) -> Result<i64, ImportError> {
    let (package, bytes) = tokio::task::spawn_blocking(move || {
        validate_package(&bytes).map(|package| (package, bytes))
    })
    .await
    .map_err(|_| ImportError::Storage)?
    .map_err(|_| ImportError::InvalidPackage)?;
    if package.sha256 != expected_sha256 {
        return Err(ImportError::Stale);
    }
    let import_id = Uuid::new_v4().to_string();
    let mut tx = begin_write(pool).await?;
    check_import(&mut tx, &package.manifest.id).await?;
    let files = assets::reserve(&mut tx, data_root, &import_id, &package).await?;
    tx.commit().await?;

    let result = publish(pool, &import_id, &files, &package, &bytes).await;
    if result.is_err() {
        // Never delete files based only on an uncertain commit result. Recovery
        // checks the durable journal, and can retry at startup if storage is down.
        assets::cleanup(pool, data_root, Some(&import_id)).await?;
    }
    result
}

async fn check_import(conn: &mut SqliteConnection, package_id: &str) -> Result<(), ImportError> {
    require_enabled(conn).await.map_err(|error| match error {
        AddonError::UnknownSourcesDisabled => ImportError::UnknownSourcesDisabled,
        _ => ImportError::Storage,
    })?;
    let present: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackage" WHERE "PackageId" = ?)"#,
    )
    .bind(package_id)
    .fetch_one(conn)
    .await?;
    if present {
        return Err(ImportError::AlreadyImported);
    }
    Ok(())
}

async fn publish(
    pool: &DbPool,
    import_id: &str,
    files: &assets::Files,
    package: &ValidatedPackage,
    bytes: &[u8],
) -> Result<i64, ImportError> {
    let mut tx = begin_write(pool).await?;
    let manifest = &package.manifest;
    check_import(&mut tx, &manifest.id).await?;
    files.claim(&mut tx, import_id).await?;
    let now = encode_datetime(Utc::now());
    let id = insert_package_channel(&mut tx, &manifest.name, &files.logo.name, &now)
        .await
        .map_err(|_| ImportError::Storage)?;
    sqlx::query(
        r#"INSERT INTO "ChannelPackage" ("PackageId", "ChannelId", "Sha256", "Archive", "LogoFile", "ImportedAt", "IsRemote")
           VALUES (?, ?, ?, ?, ?, ?, ?)"#,
    )
    .bind(&manifest.id)
    .bind(id)
    .bind(&package.sha256)
    .bind(bytes)
    .bind(&files.logo.name)
    .bind(now)
    .bind(package.items.is_none())
    .execute(&mut *tx)
    .await?;
    // Only the new confirmation authorizes retrieval. Never backfill jobs
    // for archives reviewed under the earlier identity-only agreement.
    sqlx::query(r#"INSERT INTO "ChannelPackageJob" ("ChannelId", "Sha256") VALUES (?, ?)"#)
        .bind(id)
        .bind(&package.sha256)
        .execute(&mut *tx)
        .await?;
    files.logo.write(&package.assets[&manifest.logo]).await?;
    for (index, (graphic, file)) in manifest.graphics.iter().zip(&files.images).enumerate() {
        let name = graphic_name(&mut tx, &manifest.id, &graphic.id).await?;
        let element = graphic_element(graphic, name, &file.path, index)?;
        let element_id = insert_graphics_element(&mut *tx, &element)
            .await
            .map_err(|_| ImportError::Storage)?;
        sqlx::query(
            r#"INSERT INTO "ChannelPackageGraphic" ("PackageId", "GraphicId", "GraphicsElementId", "ImageFile")
               VALUES (?, ?, ?, ?)"#,
        )
        .bind(&manifest.id)
        .bind(&graphic.id)
        .bind(element_id)
        .bind(&file.name)
        .execute(&mut *tx)
        .await?;
        file.write(&package.assets[&graphic.image]).await?;
    }
    tx.commit().await?;
    Ok(id)
}

async fn graphic_name(
    conn: &mut SqliteConnection,
    package: &str,
    graphic: &str,
) -> Result<String, ImportError> {
    // Both IDs are validated ASCII. Keep the editor's 50-character limit and
    // never attach to another element because its display name happens to match.
    let base = format!("{package:.23} / {graphic:.24}");
    let mut name = base.clone();
    for n in 2.. {
        let exists: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "GraphicsElement" WHERE "Name" = ? COLLATE NOCASE)"#,
        )
        .bind(&name)
        .fetch_one(&mut *conn)
        .await?;
        if !exists {
            return Ok(name);
        }
        let suffix = format!(" ({n})");
        name = format!("{:.width$}{suffix}", base, width = 50 - suffix.len());
    }
    Err(ImportError::Storage)
}

fn graphic_element(
    graphic: &ChannelGraphic,
    name: String,
    path: &Path,
    index: usize,
) -> Result<GraphicsElement, ImportError> {
    let location = match graphic.position {
        GraphicPosition::TopLeft => WatermarkLocation::TopLeft,
        GraphicPosition::TopRight => WatermarkLocation::TopRight,
        GraphicPosition::BottomLeft => WatermarkLocation::BottomLeft,
        GraphicPosition::BottomRight => WatermarkLocation::BottomRight,
    };
    Ok(GraphicsElement {
        name,
        kind: GraphicsElementKind::Image,
        location,
        scale: true,
        scale_width_percent: Some(f64::from(graphic.width_percent)),
        opacity_percent: Some(i32::from(graphic.opacity_percent)),
        z_index: i32::try_from(index).map_err(|_| ImportError::InvalidPackage)?,
        config: GraphicsElementConfig::Image(ImageGraphicsConfig {
            image: Some(path.to_str().ok_or(ImportError::Storage)?.to_owned()),
        }),
        ..Default::default()
    })
}
