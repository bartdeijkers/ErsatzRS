//! Add-on stylesheets for the public request page (ADR 0146).
use super::{Result, ViewerError};
use crate::db::DbPool;
use ersatzrs_addon_contract::{
    is_jukebox_request_theme_key, is_safe_jukebox_request_stylesheet, AddonManifest,
};
use sqlx::SqliteConnection;

/// One selectable request-page theme from an enabled installation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RequestTheme {
    pub addon_id: String,
    pub key: String,
    pub name: String,
    pub addon_name: String,
}

fn manifest(json: &str) -> Option<AddonManifest> {
    serde_json::from_str(json).ok()
}

/// List the request-page themes of every enabled add-on, ordered by name.
///
/// # Errors
/// Returns a storage error if the installations cannot be read.
pub async fn request_themes(pool: &DbPool) -> Result<Vec<RequestTheme>> {
    let rows: Vec<(String, String)> = sqlx::query_as(
        "SELECT AddonId,ManifestJson FROM AddonInstallation WHERE Enabled=1 ORDER BY AddonId",
    )
    .fetch_all(pool)
    .await?;
    let mut themes = Vec::new();
    for (addon_id, json) in rows {
        let Some(manifest) = manifest(&json) else {
            continue;
        };
        let addon_name = manifest
            .name
            .get("en-US")
            .cloned()
            .unwrap_or_else(|| addon_id.clone());
        for (key, theme) in manifest.jukebox_request_themes {
            if is_jukebox_request_theme_key(&key)
                && is_safe_jukebox_request_stylesheet(&theme.stylesheet)
            {
                themes.push(RequestTheme {
                    addon_id: addon_id.clone(),
                    key,
                    name: theme.name,
                    addon_name: addon_name.clone(),
                });
            }
        }
    }
    themes.sort_by(|a, b| (&a.name, &a.addon_id, &a.key).cmp(&(&b.name, &b.addon_id, &b.key)));
    Ok(themes)
}

async fn stylesheet_of(
    db: &mut SqliteConnection,
    addon_id: &str,
    key: &str,
) -> Result<Option<String>> {
    let json: Option<String> = sqlx::query_scalar(
        "SELECT ManifestJson FROM AddonInstallation WHERE AddonId=? AND Enabled=1",
    )
    .bind(addon_id)
    .fetch_optional(&mut *db)
    .await?;
    Ok(json
        .as_deref()
        .and_then(manifest)
        .and_then(|mut m| m.jukebox_request_themes.remove(key))
        .map(|theme| theme.stylesheet)
        .filter(|css| is_safe_jukebox_request_stylesheet(css)))
}

/// Check that the selected theme exists in an enabled installation.
pub(super) async fn require(db: &mut SqliteConnection, addon_id: &str, key: &str) -> Result<()> {
    if stylesheet_of(db, addon_id, key).await?.is_some() {
        Ok(())
    } else {
        Err(ViewerError::Invalid(
            "Select an available request page theme.",
        ))
    }
}

/// Stylesheet the channel's request page appends to the built-in design.
///
/// A disabled, removed or no longer valid theme yields `None`, so the page falls
/// back to the built-in design instead of failing.
///
/// # Errors
/// Returns a storage error if the binding or installation cannot be read.
pub async fn request_page_stylesheet(pool: &DbPool, channel: i64) -> Result<Option<String>> {
    let mut db = pool.acquire().await?;
    let selected: Option<(String, String)> = sqlx::query_as(
        "SELECT RequestThemeAddonId,RequestThemeKey FROM JukeboxViewerBinding
        WHERE ChannelId=? AND RequestThemeAddonId IS NOT NULL AND RequestThemeKey IS NOT NULL",
    )
    .bind(channel)
    .fetch_optional(&mut *db)
    .await?;
    match selected {
        Some((addon_id, key)) => stylesheet_of(&mut db, &addon_id, &key).await,
        None => Ok(None),
    }
}
