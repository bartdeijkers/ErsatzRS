//! Offline official-source initialization and explicit profile adoption (ADR 0118).

pub mod refresh;
pub mod transport;

use std::io::Read;
use std::path::{Path, PathBuf};

use ersatzrs_domain::official_addons::{OfficialAddonSource, OfficialSourceState};
use sqlx::{Row as _, SqliteConnection};

use super::{
    current_rid, database_error, extract_zip_safely, hash_addon_tree_sync, host_version,
    package_io_error, sha256_hex, AddonError, DbPool, SourceSnapshot, Version,
};
use crate::db::begin_write;
use crate::file_system_layout::addon_repository_bundles_folder;

/// Identity declared by the official repository's local manifest.
pub const BUNDLED_REPOSITORY_ID: &str = "org.ersatzrs.repository.official";

#[derive(serde::Deserialize)]
struct Pin {
    repository_id: String,
    version: String,
    sha256: String,
    size: u64,
}

fn pin() -> Result<Pin, AddonError> {
    serde_json::from_str(include_str!("../../../../assets/official-addons/pin.json"))
        .map_err(|_| AddonError::Configuration("invalid bundled official repository pin".into()))
}

/// Read official-source policy and the state the operator will confirm.
///
/// # Errors
/// Returns an error when the persisted profile decision is unavailable.
pub async fn status(pool: &DbPool) -> Result<OfficialAddonSource, AddonError> {
    let mut conn = pool.acquire().await.map_err(database_error)?;
    read_status(&mut conn).await
}

async fn read_status(conn: &mut SqliteConnection) -> Result<OfficialAddonSource, AddonError> {
    let row = sqlx::query(
        r#"SELECT p."State", p."Enabled", p."AutomaticUpdates", p."Version", p."Generation",
                  p."Downloaded", p."ManualPending", p."RefreshError", p."RefreshPolicyRevision",
                  (p."CheckOwner" IS NOT NULL AND p."CheckExpires" > unixepoch()) AS "Checking",
                  strftime('%Y-%m-%dT%H:%M:%SZ', p."LastAttempt", 'unixepoch') AS "AttemptTime",
                  strftime('%Y-%m-%dT%H:%M:%SZ', p."LastSuccess", 'unixepoch') AS "SuccessTime",
                  strftime('%Y-%m-%dT%H:%M:%SZ',
                      CASE WHEN p."State" = 'active' AND p."Enabled" THEN
                          CASE WHEN p."ManualPending" THEN p."RetryAt"
                               WHEN p."AutomaticUpdates" THEN NULLIF(MAX(COALESCE(p."RetryAt", 0), COALESCE(p."NextDue", 0)), 0) END
                      END, 'unixepoch') AS "NextTime",
                  s."Kind", s."RootPath", s."StateRevision", s."ContentSha256"
           FROM "OfficialAddonSource" p
           LEFT JOIN "AddonSource" s ON s."Id" = ? WHERE p."Id" = 1"#,
    )
    .bind(BUNDLED_REPOSITORY_ID)
    .fetch_one(conn)
    .await
    .map_err(database_error)?;
    let owner_kind: Option<String> = row.try_get("Kind").map_err(database_error)?;
    let state: String = row.try_get("State").map_err(database_error)?;
    let token = serde_json::to_vec(&(
        row.try_get::<i64, _>("Generation")
            .map_err(database_error)?,
        row.try_get::<i64, _>("RefreshPolicyRevision")
            .map_err(database_error)?,
        &owner_kind,
        row.try_get::<Option<String>, _>("RootPath")
            .map_err(database_error)?,
        row.try_get::<Option<i64>, _>("StateRevision")
            .map_err(database_error)?,
        row.try_get::<Option<String>, _>("ContentSha256")
            .map_err(database_error)?,
    ))
    .map_err(|_| AddonError::Database("could not identify the source review".into()))?;
    Ok(OfficialAddonSource {
        state: match state.as_str() {
            "pending" => OfficialSourceState::Pending,
            "existing" => OfficialSourceState::Existing,
            "active" => OfficialSourceState::Active,
            "removed" => OfficialSourceState::Removed,
            _ => return Err(AddonError::Database("invalid official source state".into())),
        },
        enabled: row.try_get("Enabled").map_err(database_error)?,
        automatic_updates: row.try_get("AutomaticUpdates").map_err(database_error)?,
        version: row.try_get("Version").map_err(database_error)?,
        downloaded: row.try_get("Downloaded").map_err(database_error)?,
        last_attempt: row.try_get("AttemptTime").map_err(database_error)?,
        last_success: row.try_get("SuccessTime").map_err(database_error)?,
        next_attempt: row.try_get("NextTime").map_err(database_error)?,
        refresh_error: row
            .try_get::<Option<String>, _>("RefreshError")
            .map_err(database_error)?
            .map(|code| refresh::diagnostic(&code).to_owned()),
        checking: row.try_get("Checking").map_err(database_error)?,
        manual_pending: row.try_get("ManualPending").map_err(database_error)?,
        owner_kind,
        owner_token: sha256_hex(&token),
    })
}

/// Expose verified bundled offers on a genuinely new profile. Later starts keep the saved decision.
///
/// # Errors
/// A failed first run remains pending so a corrected installation can retry.
pub async fn initialize(pool: &DbPool, archive: &Path) -> Result<(), AddonError> {
    if status(pool).await?.state != OfficialSourceState::Pending {
        return Ok(());
    }
    activate(pool, archive, &official_root(), None).await
}

/// Adopt the host's bundled offers after reviewing the current source identity.
///
/// # Errors
/// Rejects stale reviews, omitted/older offers and same-version content changes.
pub async fn adopt(pool: &DbPool, archive: &Path, expected_owner: &str) -> Result<(), AddonError> {
    activate(pool, archive, &official_root(), Some(expected_owner)).await
}

fn official_root() -> PathBuf {
    addon_repository_bundles_folder().with_file_name("official")
}

async fn activate(
    pool: &DbPool,
    archive: &Path,
    root: &Path,
    expected_owner: Option<&str>,
) -> Result<(), AddonError> {
    let before = status(pool).await?;
    if let Some(expected) = expected_owner {
        if before.owner_token != expected || before.state == OfficialSourceState::Active {
            return Err(AddonError::OfficialSourceChanged);
        }
    } else if before.state != OfficialSourceState::Pending {
        return Ok(());
    } else if before.owner_kind.is_some() {
        // A checkout or upload was admitted before a fresh profile's first successful
        // seed. Preserve its ownership and make the transition explicit from now on.
        let mut tx = begin_write(pool).await.map_err(database_error)?;
        let current = read_status(&mut tx).await?;
        if current.state == OfficialSourceState::Pending && current.owner_kind.is_some() {
            sqlx::query(r#"UPDATE "OfficialAddonSource" SET "State" = 'existing', "Generation" = "Generation" + 1 WHERE "Id" = 1"#)
                .execute(&mut *tx).await.map_err(database_error)?;
        }
        tx.commit().await.map_err(database_error)?;
        return Ok(());
    }

    let (destination, pinned, downloaded) =
        activation_archive(pool, archive, root, before.downloaded).await?;
    let snapshot = SourceSnapshot::read(&destination).await?;
    if snapshot.manifest.id != BUNDLED_REPOSITORY_ID || snapshot.manifest.id != pinned.repository_id
    {
        return Err(AddonError::Trust(
            "pinned repository identity mismatch".into(),
        ));
    }
    let host = host_version()?;
    let rid = current_rid()?;
    // A downloaded catalog can include offers for other host versions.
    // The bundled snapshot must still support every package on first run.
    let compatible = |(offer, _, _): &(super::AddonManifest, String, String)| {
        offer.host_version.matches(&host) && offer.entrypoint_for(rid).is_some()
    };
    let usable = if downloaded {
        snapshot.offers.iter().any(compatible)
    } else {
        snapshot.offers.iter().all(compatible)
    };
    if !usable {
        return Err(AddonError::Validation(
            "pinned repository has incompatible offers".into(),
        ));
    }
    let mut tx = begin_write(pool).await.map_err(database_error)?;
    let current = read_status(&mut tx).await?;
    if current.owner_token != before.owner_token {
        if expected_owner.is_none() && current.state != OfficialSourceState::Pending {
            return Ok(());
        }
        return Err(AddonError::OfficialSourceChanged);
    }
    if let Some(version) = &current.version {
        if catalog_version(&pinned.version)? < catalog_version(version)? {
            return Err(AddonError::OfficialSourceConflict);
        }
    }
    if current.owner_kind.is_some() {
        verify_replacement(&mut tx, &snapshot, false).await?;
    }
    snapshot.store(&mut tx, "official").await?;
    sqlx::query(r#"UPDATE "OfficialAddonSource" SET "State" = 'active', "Enabled" = 1,
                  "AutomaticUpdates" = CASE WHEN "State" = 'pending' AND ? THEN 1 ELSE "AutomaticUpdates" END,
                  "Version" = ?, "ArchiveSha256" = ?, "Downloaded" = ?, "NextDue" = unixepoch(),
                  "LastSuccess" = NULL, "RefreshError" = NULL, "Generation" = "Generation" + 1
                  WHERE "Id" = 1"#)
        .bind(expected_owner.is_none()).bind(pinned.version).bind(pinned.sha256).bind(downloaded)
        .execute(&mut *tx).await.map_err(database_error)?;
    tx.commit().await.map_err(database_error)
}

fn catalog_version(tag: &str) -> Result<Version, AddonError> {
    Version::parse(tag.trim_start_matches('v')).map_err(|_| AddonError::OfficialSourceConflict)
}

async fn activation_archive(
    pool: &DbPool,
    archive: &Path,
    root: &Path,
    previously_downloaded: bool,
) -> Result<(PathBuf, Pin, bool), AddonError> {
    let bundled = pin()?;
    // A removed official source can be adopted again offline without rolling
    // back to the older bundle shipped by the host.
    let retained = if previously_downloaded {
        let (version, hash): (String, String) = sqlx::query_as(
            r#"SELECT "Version", "ArchiveSha256" FROM "OfficialAddonSource" WHERE "Id" = 1"#,
        )
        .fetch_one(pool)
        .await
        .map_err(database_error)?;
        let saved_version = catalog_version(&version)?;
        let packaged_version = catalog_version(&bundled.version)?;
        if saved_version == packaged_version && hash != bundled.sha256 {
            return Err(AddonError::OfficialSourceConflict);
        }
        (saved_version > packaged_version).then_some((version, hash))
    } else {
        None
    };
    let downloaded = retained.is_some();
    let package = archive.to_path_buf();
    let resources = root.to_path_buf();
    let (destination, pinned) = tokio::task::spawn_blocking(move || {
        let (path, pinned) = if let Some((version, sha256)) = retained {
            if !refresh::is_digest(&sha256) {
                return Err(AddonError::OfficialSourceConflict);
            }
            let saved = resources.join("downloaded").join(&sha256);
            let archive = saved.join("repository.zip");
            let size = std::fs::metadata(&archive).map_err(package_io_error)?.len();
            if size > super::MAX_PACKAGE_BYTES {
                return Err(AddonError::OfficialSourceConflict);
            }
            let pinned = Pin {
                repository_id: BUNDLED_REPOSITORY_ID.to_owned(),
                version,
                sha256,
                size,
            };
            let path = materialize_at(&archive, &resources, &pinned, &saved.join("source"))?;
            (path, pinned)
        } else {
            (materialize(&package, &resources, &bundled)?, bundled)
        };
        Ok::<_, AddonError>((path, pinned))
    })
    .await
    .map_err(|_| AddonError::Package("official repository staging failed".into()))??;
    Ok((destination, pinned, downloaded))
}

async fn verify_replacement(
    conn: &mut SqliteConnection,
    candidate: &SourceSnapshot,
    allow_withdrawn_offers: bool,
) -> Result<(), AddonError> {
    let existing: Vec<(String, String, String)> = sqlx::query_as(
        r#"SELECT "AddonId", "Version", "ContentSha256" FROM "AddonSourceOffer" WHERE "SourceId" = ?"#,
    ).bind(BUNDLED_REPOSITORY_ID).fetch_all(conn).await.map_err(database_error)?;
    for (id, version, digest) in existing {
        let version = Version::parse(&version).map_err(|_| AddonError::OfficialSourceConflict)?;
        let Some((offer, _, candidate_digest)) =
            candidate.offers.iter().find(|(offer, _, _)| offer.id == id)
        else {
            if allow_withdrawn_offers {
                continue;
            }
            return Err(AddonError::OfficialSourceConflict);
        };
        if offer.version < version || (offer.version == version && candidate_digest != &digest) {
            return Err(AddonError::OfficialSourceConflict);
        }
    }
    Ok(())
}

// The lease covers filesystem operations only. Its OS lifetime also covers a detached
// spawn_blocking task after its caller is cancelled. A crash leaves at most one staging
// folder; the next owner rebuilds it from the pinned bytes before publication.
fn materialize(archive: &Path, root: &Path, pin: &Pin) -> Result<PathBuf, AddonError> {
    materialize_at(archive, root, pin, &root.join(&pin.sha256))
}

fn materialize_at(
    archive: &Path,
    root: &Path,
    pin: &Pin,
    destination: &Path,
) -> Result<PathBuf, AddonError> {
    let mut bytes = Vec::new();
    std::fs::File::open(archive)
        .map_err(package_io_error)?
        .take(pin.size + 1)
        .read_to_end(&mut bytes)
        .map_err(package_io_error)?;
    if bytes.len() as u64 != pin.size || sha256_hex(&bytes) != pin.sha256 {
        return Err(AddonError::Trust(
            "bundled official archive does not match the application pin".into(),
        ));
    }
    std::fs::create_dir_all(root).map_err(package_io_error)?;
    let lock = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(".stage.lock"))
        .map_err(package_io_error)?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => return Err(AddonError::OfficialSourceChanged),
        Err(std::fs::TryLockError::Error(error)) => return Err(package_io_error(error)),
    }
    let staging = root.join(".stage");
    if staging.try_exists().map_err(package_io_error)? {
        std::fs::remove_dir_all(&staging).map_err(package_io_error)?;
    }
    std::fs::create_dir(&staging).map_err(package_io_error)?;
    let result = (|| {
        extract_zip_safely(&bytes, &staging)?;
        if destination.try_exists().map_err(package_io_error)? {
            if hash_addon_tree_sync(destination)? != hash_addon_tree_sync(&staging)? {
                return Err(AddonError::Trust(
                    "stored official repository differs from the application pin".into(),
                ));
            }
        } else {
            std::fs::rename(&staging, destination).map_err(package_io_error)?;
        }
        Ok(destination.to_path_buf())
    })();
    if staging.exists() {
        std::fs::remove_dir_all(&staging).map_err(package_io_error)?;
    }
    result
}

/// Disable or re-enable discovery from the official source without changing its saved update policy.
///
/// # Errors
/// Rejects a stale confirmation and an unavailable source.
pub async fn set_enabled(
    pool: &DbPool,
    enabled: bool,
    expected_owner: &str,
) -> Result<(), AddonError> {
    change_activation(pool, Some(enabled), expected_owner).await
}

/// Remove official offers from discovery while retaining installed packages and the decision.
///
/// # Errors
/// Rejects a stale confirmation and an unavailable source.
pub async fn remove(pool: &DbPool, expected_owner: &str) -> Result<(), AddonError> {
    change_activation(pool, None, expected_owner).await
}

async fn change_activation(
    pool: &DbPool,
    enabled: Option<bool>,
    expected_owner: &str,
) -> Result<(), AddonError> {
    let mut tx = begin_write(pool).await.map_err(database_error)?;
    let current = read_status(&mut tx).await?;
    if current.state != OfficialSourceState::Active
        || current.owner_kind.as_deref() != Some("official")
        || current.owner_token != expected_owner
    {
        return Err(AddonError::OfficialSourceChanged);
    }
    sqlx::query(r#"UPDATE "OfficialAddonSource" SET "State" = ?, "Enabled" = ?, "Generation" = "Generation" + 1,
                "ManualPending" = 0, "CheckOwner" = NULL, "CheckExpires" = NULL WHERE "Id" = 1"#)
        .bind(if enabled.is_some() { "active" } else { "removed" }).bind(enabled.unwrap_or(false))
        .execute(&mut *tx).await.map_err(database_error)?;
    if enabled.is_some() {
        sqlx::query(r#"UPDATE "AddonSource" SET "StateRevision" = "StateRevision" + 1 WHERE "Id" = ? AND "Kind" = 'official'"#)
            .bind(BUNDLED_REPOSITORY_ID).execute(&mut *tx).await.map_err(database_error)?;
    } else {
        // Release the manifest ID for manual ZIP/checkout import. Foreign keys
        // discard offers and detach installed packages; the profile keeps its opt-out.
        sqlx::query(r#"DELETE FROM "AddonSource" WHERE "Id" = ? AND "Kind" = 'official'"#)
            .bind(BUNDLED_REPOSITORY_ID)
            .execute(&mut *tx)
            .await
            .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::{
        list_local_addon_sources, list_local_available_addons, scan_local_repository_root,
        unverified_sources_enabled,
    };

    pub(super) fn archive() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/official-addons/ErsatzRS-addons.zip")
    }

    #[tokio::test]
    async fn bundled_jukebox_installs_all_editable_graphics() {
        let temp = tempfile::tempdir().unwrap();
        let db = format!("sqlite:{}", temp.path().join("jukebox.db").display());
        let pool = crate::db::init(&db).await.unwrap();
        let root = temp.path().join("snapshots");
        let checkout = materialize(&archive(), &root, &pin().unwrap()).unwrap();
        let directory = checkout.join("addons/org.ersatzrs.addon.video-jukebox");
        let manifest = super::super::read_extracted_manifest(&directory)
            .await
            .unwrap();
        let staged = super::super::StagedAddonPackage {
            manifest,
            package_sha256: "fixture".into(),
            content_sha256: super::super::hash_addon_tree_sync(&directory).unwrap(),
            destination: directory,
        };
        super::super::persist_sideloaded_addon(&pool, None, &staged, None)
            .await
            .unwrap();
        let elements: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT Name,OpacityExpression FROM GraphicsElement ORDER BY Name")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(elements.len(), 8);
        for (name, expression) in [
            (
                "Jukebox alternating station logo",
                "time_of_day_seconds % 30 < 15",
            ),
            (
                "Jukebox alternating request QR",
                "time_of_day_seconds % 30 >= 15",
            ),
        ] {
            assert!(elements.contains(&(name.into(), Some(expression.into()))));
        }
        let packaged_qr: (i64, String) = sqlx::query_as(
            "SELECT g.Kind,g.Config->>'$.image' FROM JukeboxPackageGraphic p JOIN GraphicsElement g ON g.Id=p.GraphicsElementId WHERE p.Role='qr'"
        ).fetch_one(&pool).await.unwrap();
        assert_eq!(packaged_qr, (0, "qr:{{ JukeboxRequestUrl }}".into()));
        let image_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM GraphicsElement WHERE Kind=0 AND Config->>'$.image'='qr:{{ JukeboxRequestUrl }}'")
            .fetch_one(&pool).await.unwrap();
        assert_eq!(image_count, 2);
        let title: String = sqlx::query_scalar(
            "SELECT Config->>'$.text' FROM GraphicsElement WHERE Name='Jukebox song title'",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        let template = crate::dynamic_text::DynamicTextTemplate::compile(title).unwrap();
        let mut variables = serde_json::json!({"MediaItem_Artist":"Example Artist"});
        for (raw, cleaned) in [
            ("Single (Official Music Video)", "Single"),
            ("Single (Official 4K Video)", "Single"),
            ("Example Artist - Single [OFFICIAL VIDEO]", "Single"),
            ("Official Video Games (Live)", "Official Video Games (Live)"),
        ] {
            variables["MediaItem_Title"] = raw.into();
            let rendered = template
                .render(
                    &variables,
                    crate::dynamic_text::DynamicTextRenderContext {
                        now: ersatzrs_time::Utc::now(),
                        playback_elapsed_seconds: 12.0,
                        playback_duration_seconds: 180.0,
                    },
                )
                .unwrap();
            assert_eq!(rendered, format!("Example Artist\n{cleaned}"));
        }
    }

    #[tokio::test]
    async fn bundled_first_start_retries_and_respects_disabled_or_removed_on_restart() {
        let temp = tempfile::tempdir().unwrap();
        let db = format!("sqlite:{}", temp.path().join("first.db").display());
        let pool = crate::db::init(&db).await.unwrap();
        let root = temp.path().join("snapshots");
        let bad = temp.path().join("incorrect.zip");
        std::fs::write(&bad, b"wrong bytes").unwrap();
        assert!(matches!(
            activate(&pool, &bad, &root, None).await,
            Err(AddonError::Trust(_))
        ));
        assert_eq!(
            status(&pool).await.unwrap().state,
            OfficialSourceState::Pending
        );
        assert!(list_local_available_addons(&pool).await.unwrap().is_empty());

        // Simulate process death before the SQL publication of an extracted snapshot.
        let staged = materialize(&archive(), &root, &pin().unwrap()).unwrap();
        assert!(staged.join("repository.toml").is_file());
        std::fs::create_dir(root.join(".stage")).unwrap();
        std::fs::write(root.join(".stage/interrupted"), b"partial").unwrap();
        activate(&pool, &archive(), &root, None).await.unwrap();
        assert!(!root.join(".stage").exists());
        let initial = status(&pool).await.unwrap();
        assert_eq!(initial.state, OfficialSourceState::Active);
        assert!(initial.enabled && initial.automatic_updates);
        assert_eq!(initial.version, Some(pin().unwrap().version));
        assert!(!unverified_sources_enabled(&pool).await.unwrap());
        let offers = list_local_available_addons(&pool).await.unwrap();
        assert_eq!(offers.len(), 6);
        let xray = offers
            .iter()
            .find(|offer| offer.addon.id == "org.ersatzrs.addon.xray-trivia")
            .expect("X-Ray should be available offline on first start");
        assert!(xray.addon.version >= Version::new(0, 2, 0));
        for id in ["teletext.pages.v3", "media.sidecars.v1"] {
            assert!(xray.addon.capabilities.iter().any(|cap| cap == id));
        }
        assert!(offers
            .iter()
            .all(|offer| offer.host_compatible && offer.package_available));

        assert_eq!(
            sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "AddonInstallation""#)
                .fetch_one(&pool)
                .await
                .unwrap(),
            0
        );
        set_enabled(&pool, false, &initial.owner_token)
            .await
            .unwrap();
        assert!(matches!(
            remove(&pool, &initial.owner_token).await,
            Err(AddonError::OfficialSourceChanged)
        ));
        pool.close().await;
        let reopened = crate::db::init(&db).await.unwrap();
        initialize(&reopened, &bad).await.unwrap();
        assert!(list_local_available_addons(&reopened)
            .await
            .unwrap()
            .is_empty());
        let disabled = status(&reopened).await.unwrap();
        assert!(disabled.automatic_updates && !disabled.enabled);
        remove(&reopened, &disabled.owner_token).await.unwrap();
        initialize(&reopened, &bad).await.unwrap();
        assert_eq!(
            status(&reopened).await.unwrap().state,
            OfficialSourceState::Removed
        );
        assert!(list_local_addon_sources(&reopened)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn existing_profile_requires_review_and_retains_operator_files_with_matching_identity() {
        let temp = tempfile::tempdir().unwrap();
        let db = format!("sqlite:{}", temp.path().join("existing.db").display());
        let conn = sqlx::SqlitePool::connect_with(
            db.parse::<sqlx::sqlite::SqliteConnectOptions>()
                .unwrap()
                .create_if_missing(true),
        )
        .await
        .unwrap();
        sqlx::query("CREATE TABLE OperatorData (Id INTEGER PRIMARY KEY)")
            .execute(&conn)
            .await
            .unwrap();
        conn.close().await;
        let pool = crate::db::init(&db).await.unwrap();
        let root = temp.path().join("snapshots");
        initialize(&pool, Path::new("missing")).await.unwrap();
        let no_owner = status(&pool).await.unwrap();
        assert_eq!(no_owner.state, OfficialSourceState::Existing);
        let checkout = temp.path().join("checkout");
        let old = materialize(&archive(), &checkout, &pin().unwrap()).unwrap();
        let imported = scan_local_repository_root(&pool, &old, "checkout")
            .await
            .unwrap();
        assert_eq!(imported.id, BUNDLED_REPOSITORY_ID);
        assert!(matches!(
            activate(&pool, &archive(), &root, Some(&no_owner.owner_token)).await,
            Err(AddonError::OfficialSourceChanged)
        ));
        let reviewed = status(&pool).await.unwrap();
        let addon_manifest = old.join("addons/org.ersatzrs.addon.yt-dlp/addon.toml");
        let contents = std::fs::read(&addon_manifest).unwrap();
        let mut modified = contents.clone();
        modified.extend_from_slice(b"\n# local changes\n");
        // The extracted fixture has release permissions. Replace the file as
        // a checkout editor would when preparing uncommitted changes.
        std::fs::remove_file(&addon_manifest).unwrap();
        std::fs::write(&addon_manifest, modified).unwrap();
        scan_local_repository_root(&pool, &old, "checkout")
            .await
            .unwrap();
        assert!(matches!(
            activate(&pool, &archive(), &root, Some(&reviewed.owner_token)).await,
            Err(AddonError::OfficialSourceChanged)
        ));
        let changed = status(&pool).await.unwrap();
        assert!(matches!(
            activate(&pool, &archive(), &root, Some(&changed.owner_token)).await,
            Err(AddonError::OfficialSourceConflict)
        ));
        assert_eq!(status(&pool).await.unwrap(), changed);
        std::fs::write(&addon_manifest, &contents).unwrap();
        scan_local_repository_root(&pool, &old, "checkout")
            .await
            .unwrap();
        // A previously installed snapshot belongs to the reviewed repository id.
        // Switching its offers must leave its executable, settings and enablement intact.
        let prior_install = insert_installed_offer(&pool).await;
        let installed_id = prior_install.addon_id.as_str();
        let (old_root, old_revision): (String, i64) = sqlx::query_as(
            r#"SELECT "RootPath", "StateRevision" FROM "AddonSource" WHERE "Id" = ?"#,
        )
        .bind(BUNDLED_REPOSITORY_ID)
        .fetch_one(&pool)
        .await
        .unwrap();
        let matching = status(&pool).await.unwrap();
        activate(&pool, &archive(), &root, Some(&matching.owner_token))
            .await
            .unwrap();
        let adopted_offers = list_local_available_addons(&pool).await.unwrap();
        assert!(!adopted_offers.is_empty());
        // A checkout scan can observe the old owner before this adoption and finish later.
        super::super::mark_missing_checkout(&pool, BUNDLED_REPOSITORY_ID, &old_root, old_revision)
            .await
            .unwrap();
        assert_eq!(
            list_local_available_addons(&pool).await.unwrap(),
            adopted_offers
        );
        assert_eq!(std::fs::read(addon_manifest).unwrap(), contents);
        let installed = super::super::load_installed_addon(&pool, installed_id)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(installed, prior_install);
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                r#"SELECT "Value" FROM "AddonSetting" WHERE "AddonId" = ? AND "Key" = 'TEST'"#
            )
            .bind(installed_id)
            .fetch_one(&pool)
            .await
            .unwrap(),
            "preserved"
        );
        let active = status(&pool).await.unwrap();
        assert!(!active.automatic_updates && active.enabled);
        assert_eq!(active.owner_kind.as_deref(), Some("official"));
        assert!(scan_local_repository_root(&pool, &old, "checkout")
            .await
            .is_err());
    }

    pub(super) async fn insert_installed_offer(pool: &DbPool) -> super::super::InstalledAddon {
        let installed_id = "org.ersatzrs.addon.yt-dlp";
        let document: String = sqlx::query_scalar(
            r#"SELECT "ManifestJson" FROM "AddonSourceOffer" WHERE "SourceId" = ? AND "AddonId" = ?"#,
        )
        .bind(BUNDLED_REPOSITORY_ID)
        .bind(installed_id)
        .fetch_one(pool)
        .await
        .unwrap();
        let manifest = serde_json::from_str(&document).unwrap();
        super::super::tests::insert_fixture_installation(pool, &manifest, true).await;
        sqlx::query(r#"UPDATE "AddonInstallation" SET "SourceId" = ?, "DataNamespace" = 'operator', "TrustTier" = 'local' WHERE "AddonId" = ?"#)
            .bind(BUNDLED_REPOSITORY_ID).bind(installed_id).execute(pool).await.unwrap();
        sqlx::query(r#"INSERT INTO "AddonSetting" ("AddonId","Key","Value") VALUES (?, 'TEST', 'preserved')"#)
            .bind(installed_id).execute(pool).await.unwrap();
        super::super::load_installed_addon(pool, installed_id)
            .await
            .unwrap()
            .unwrap()
    }

    #[tokio::test]
    async fn removing_official_releases_id_for_untrusted_bundle_and_keeps_installation_detached() {
        let temp = tempfile::tempdir().unwrap();
        let db = format!("sqlite:{}", temp.path().join("remove.db").display());
        let pool = crate::db::init(&db).await.unwrap();
        let root = temp.path().join("snapshots");
        activate(&pool, &archive(), &root, None).await.unwrap();
        let prior_install = insert_installed_offer(&pool).await;
        let installed_id = prior_install.addon_id.clone();
        let active = status(&pool).await.unwrap();
        let (revision, generation, content_sha256): (i64, i64, String) = sqlx::query_as(
            r#"SELECT s."StateRevision", p."Generation", o."ContentSha256"
               FROM "AddonSource" s JOIN "AddonSourceOffer" o ON o."SourceId" = s."Id"
               CROSS JOIN "OfficialAddonSource" p WHERE s."Id" = ? AND o."AddonId" = ?"#,
        )
        .bind(BUNDLED_REPOSITORY_ID)
        .bind(&installed_id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let staged = super::super::StagedAddonPackage {
            manifest: prior_install.manifest.clone(),
            package_sha256: prior_install.package_sha256.clone(),
            content_sha256,
            destination: prior_install.install_path.clone(),
        };
        remove(&pool, &active.owner_token).await.unwrap();
        let removed = status(&pool).await.unwrap();
        assert_eq!(removed.state, OfficialSourceState::Removed);
        assert!(removed.owner_kind.is_none());
        let mut detached = prior_install.clone();
        detached.source_id = None;
        assert!(detached.requires_source_adoption());
        let archive_bytes = std::fs::read(archive()).unwrap();
        let upload_dir = temp.path().join("uploads");
        assert!(matches!(
            super::super::install_local_repository_bundle_in(
                &pool,
                archive_bytes.clone(),
                &upload_dir
            )
            .await,
            Err(AddonError::Trust(_))
        ));
        super::super::set_unverified_sources_enabled(&pool, true)
            .await
            .unwrap();
        let imported =
            super::super::install_local_repository_bundle_in(&pool, archive_bytes, &upload_dir)
                .await
                .unwrap();
        assert_eq!(imported.id, BUNDLED_REPOSITORY_ID);
        pool.close().await;

        let reopened = crate::db::init(&db).await.unwrap();
        initialize(&reopened, Path::new("missing")).await.unwrap();
        let local = status(&reopened).await.unwrap();
        assert_eq!(local.state, OfficialSourceState::Removed);
        assert_eq!(local.owner_kind.as_deref(), Some("bundle"));
        assert!(!local.enabled);
        // The ZIP has identical bytes, ID and initial source revision. An install
        // admitted before removal may not commit under the operator-owned source.
        assert!(matches!(
            super::super::persist_local_addon(
                &reopened,
                BUNDLED_REPOSITORY_ID,
                revision,
                Some(generation),
                Some(&prior_install),
                &staged
            )
            .await,
            Err(AddonError::OfferChanged)
        ));
        assert_eq!(
            super::super::load_installed_addon(&reopened, &installed_id)
                .await
                .unwrap(),
            Some(detached.clone())
        );
        assert!(matches!(
            activate(&reopened, &archive(), &root, Some(&removed.owner_token)).await,
            Err(AddonError::OfficialSourceChanged)
        ));
        activate(&reopened, &archive(), &root, Some(&local.owner_token))
            .await
            .unwrap();
        assert_eq!(
            status(&reopened).await.unwrap().owner_kind.as_deref(),
            Some("official")
        );
        assert_eq!(
            super::super::load_installed_addon(&reopened, &installed_id)
                .await
                .unwrap(),
            Some(detached)
        );
        assert_detached_install_requires_adoption_and_retains_settings(&reopened, &installed_id)
            .await;
    }

    async fn assert_detached_install_requires_adoption_and_retains_settings(
        pool: &DbPool,
        installed_id: &str,
    ) {
        let reviewed_offer = list_local_available_addons(pool)
            .await
            .unwrap()
            .into_iter()
            .find(|offer| offer.addon.id == installed_id)
            .unwrap()
            .review_token
            .unwrap();
        assert!(matches!(
            super::super::install_addon_from_local_source(
                pool,
                BUNDLED_REPOSITORY_ID,
                installed_id,
                false,
                &reviewed_offer,
                &super::super::AddonRuntimeContext::default()
            )
            .await,
            Err(AddonError::Trust(reason)) if reason.contains("confirm adoption")
        ));
        assert_eq!(
            sqlx::query_scalar::<_, String>(
                r#"SELECT "Value" FROM "AddonSetting" WHERE "AddonId" = ? AND "Key" = 'TEST'"#
            )
            .bind(installed_id)
            .fetch_one(pool)
            .await
            .unwrap(),
            "preserved"
        );
    }
}
