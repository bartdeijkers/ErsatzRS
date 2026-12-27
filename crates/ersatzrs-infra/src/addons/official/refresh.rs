//! Restart-safe release checks for the official offer catalog (ADR 0118).
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ersatzrs_domain::official_addons::OfficialSourceState;
use ersatzrs_time::Utc;
use sqlx::Row as _;
use uuid::Uuid;

use super::transport::{CatalogTransport, FetchError, Release};
use super::{
    begin_write, current_rid, database_error, extract_zip_safely, host_version, official_root,
    read_status, sha256_hex, AddonError, DbPool, SourceSnapshot, Version, BUNDLED_REPOSITORY_ID,
};

const DAY: i64 = 86_400;
const ATTEMPT_TIMEOUT: Duration = Duration::from_mins(2);
const LEASE_SECONDS: i64 = 180;
const MAX_CHECK_DOWNLOADS: usize = 6;
const MAX_CHECK_BYTES: u64 = 128 * 1024 * 1024;
const MANUAL_SPACING: i64 = 60;

/// Set automatic checking on the reviewed official source. Opting out invalidates
/// an automatic lease. An explicitly requested check remains eligible.
///
/// # Errors
/// Returns an error for a stale source review, unavailable source or SQL failure.
pub async fn set_automatic(
    pool: &DbPool,
    enabled: bool,
    expected_owner: &str,
) -> Result<(), AddonError> {
    let mut tx = begin_write(pool).await.map_err(database_error)?;
    let source = read_status(&mut tx).await?;
    if source.state != OfficialSourceState::Active
        || !source.enabled
        || source.owner_kind.as_deref() != Some("official")
        || source.owner_token != expected_owner
    {
        return Err(AddonError::OfficialSourceChanged);
    }
    if enabled != source.automatic_updates {
        sqlx::query(r#"UPDATE "OfficialAddonSource" SET "AutomaticUpdates" = ?,
                "RefreshPolicyRevision" = "RefreshPolicyRevision" + 1,
                "CheckOwner" = CASE WHEN NOT ? AND NOT "CheckManual" THEN NULL ELSE "CheckOwner" END,
                "CheckExpires" = CASE WHEN NOT ? AND NOT "CheckManual" THEN NULL ELSE "CheckExpires" END
                WHERE "Id" = 1"#)
            .bind(enabled).bind(enabled).bind(enabled).execute(&mut *tx).await.map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)
}

/// Persist one coalesced manual check. The worker observes any publisher cooldown.
///
/// # Errors
/// Returns an error if the reviewed source changed, is disabled or could not be queued.
pub async fn request_manual(pool: &DbPool, expected_owner: &str) -> Result<(), AddonError> {
    let mut tx = begin_write(pool).await.map_err(database_error)?;
    let source = read_status(&mut tx).await?;
    if source.state != OfficialSourceState::Active
        || !source.enabled
        || source.owner_kind.as_deref() != Some("official")
        || source.owner_token != expected_owner
    {
        return Err(AddonError::OfficialSourceChanged);
    }
    sqlx::query(r#"UPDATE "OfficialAddonSource" SET "ManualPending" = 1 WHERE "Id" = 1"#)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    tx.commit().await.map_err(database_error)
}

struct Claim {
    owner: String,
    generation: i64,
    source_revision: i64,
    installed: Version,
    sha256: String,
}

async fn claim(pool: &DbPool, now: i64) -> Result<Option<Claim>, AddonError> {
    let owner = Uuid::new_v4().to_string();
    // UPDATE is the admission point for automatic and manual starts, including
    // expired attempts after process death. It cannot reset a publisher deadline.
    let row = sqlx::query(
        r#"UPDATE "OfficialAddonSource" SET
            "CheckOwner" = ?, "CheckExpires" = ?, "CheckManual" = "ManualPending", "LastAttempt" = ?
            WHERE "Id" = 1 AND "State" = 'active' AND "Enabled" AND
              EXISTS (SELECT 1 FROM "AddonSource" WHERE "Kind" = 'official' AND "Id" = ?) AND
              ("CheckOwner" IS NULL OR "CheckExpires" <= ?) AND COALESCE("RetryAt", 0) <= ? AND
              ("ManualPending" OR ("AutomaticUpdates" AND COALESCE("NextDue", 0) <= ?))
            RETURNING "Generation", "Version", "ArchiveSha256",
              (SELECT "StateRevision" FROM "AddonSource" WHERE "Id" = ?) AS "SourceRevision""#,
    )
    .bind(&owner)
    .bind(now + LEASE_SECONDS)
    .bind(now)
    .bind(BUNDLED_REPOSITORY_ID)
    .bind(now)
    .bind(now)
    .bind(now)
    .bind(BUNDLED_REPOSITORY_ID)
    .fetch_optional(pool)
    .await
    .map_err(database_error)?;
    row.map(|row| {
        let version: String = row.try_get("Version").map_err(database_error)?;
        Ok(Claim {
            owner,
            installed: Version::parse(version.trim_start_matches('v')).map_err(|_| {
                AddonError::Configuration("invalid official catalog version".into())
            })?,
            sha256: row.try_get("ArchiveSha256").map_err(database_error)?,
            generation: row.try_get("Generation").map_err(database_error)?,
            source_revision: row.try_get("SourceRevision").map_err(database_error)?,
        })
    })
    .transpose()
}

/// Run one due catalog check; returns immediately when disabled, owned or within a cooldown.
/// The caller may drop the future at shutdown; a new owner recovers it after lease expiry.
///
/// # Errors
/// Returns storage failures. Recoverable publisher and validation failures are
/// recorded on the source for Health and for the next eligible attempt.
pub async fn run_due(
    pool: &DbPool,
    transport: &(impl CatalogTransport + ?Sized),
) -> Result<(), AddonError> {
    run_due_with(pool, transport, &official_root(), &|| {
        Utc::now().timestamp()
    })
    .await
}

async fn run_due_with(
    pool: &DbPool,
    transport: &(impl CatalogTransport + ?Sized),
    root: &Path,
    clock: &(impl Fn() -> i64 + Sync),
) -> Result<(), AddonError> {
    let Some(claim) = claim(pool, clock()).await? else {
        return Ok(());
    };
    // Recover an interrupted extraction/rename even when the publisher has no
    // newer release or is unreachable after restart.
    let attempt = async {
        cleanup_interrupted(pool, root)
            .await
            .map_err(|_| failure("staging"))?;
        select_candidate(transport, &claim, root).await
    };
    let result = tokio::time::timeout(ATTEMPT_TIMEOUT, attempt)
        .await
        .unwrap_or_else(|_| Err(failure("timeout")));
    finish(pool, &claim, result, clock()).await
}

fn failure(code: &'static str) -> FetchError {
    FetchError {
        code,
        retry_after_seconds: None,
    }
}

struct Candidate {
    release: Release,
    snapshot: SourceSnapshot,
    stage: Stage,
}

async fn select_candidate(
    transport: &(impl CatalogTransport + ?Sized),
    claim: &Claim,
    root: &Path,
) -> Result<Option<Candidate>, FetchError> {
    let releases = transport.candidates(&claim.installed).await?;
    if releases
        .iter()
        .any(|r| r.version == claim.installed && r.sha256 != claim.sha256)
    {
        return Err(failure("integrity"));
    }
    let mut bytes_remaining = MAX_CHECK_BYTES;
    for (index, release) in releases.into_iter().enumerate() {
        if release.version == claim.installed {
            return Ok(None);
        }
        if release.version < claim.installed {
            break;
        }
        if index >= MAX_CHECK_DOWNLOADS || release.size > bytes_remaining {
            return Err(failure("check-limit"));
        }
        if release.size == 0 || !is_digest(&release.sha256) || !release.version.pre.is_empty() {
            return Err(failure("invalid-release"));
        }
        bytes_remaining -= release.size;
        let bytes = transport.download(&release).await?;
        let storage_root = root.join("downloaded");
        let digest = release.sha256.clone();
        let size = release.size;
        let stage = tokio::task::spawn_blocking(move || {
            Stage::prepare(&storage_root, &bytes, size, &digest)
        })
        .await
        .map_err(|_| failure("staging"))??;
        let snapshot = SourceSnapshot::read(&stage.scratch.join("source"))
            .await
            .map_err(|_| failure("invalid-release"))?;
        if snapshot.manifest.id != BUNDLED_REPOSITORY_ID {
            return Err(failure("integrity"));
        }
        for (addon, relative_path, _) in &snapshot.offers {
            let directory = snapshot.root.join(relative_path);
            if addon
                .entrypoints
                .values()
                .any(|entry| !directory.join(&entry.path).is_file())
            {
                return Err(failure("invalid-release"));
            }
        }
        let host = host_version().map_err(|_| failure("invalid-release"))?;
        let rid = current_rid().map_err(|_| failure("invalid-release"))?;
        // Preserve the complete validated catalog for integrity checks.
        // Installation independently enforces the selected package's range
        // and platform, so a newer sibling cannot block a compatible update.
        if !snapshot.offers.iter().any(|(addon, _, _)| {
            addon.host_version.matches(&host) && addon.entrypoint_for(rid).is_some()
        }) {
            continue;
        }
        return Ok(Some(Candidate {
            release,
            snapshot,
            stage,
        }));
    }
    Err(failure("incompatible-release"))
}

pub(super) fn is_digest(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// A single, owned scratch directory is recoverable after cancellation or
// process death. The immutable active directory remains readable during preparation.
struct Stage {
    scratch: PathBuf,
    destination: PathBuf,
    _owner: File,
}

impl Stage {
    fn prepare(root: &Path, bytes: &[u8], size: u64, hash: &str) -> Result<Self, FetchError> {
        if bytes.len() as u64 != size || sha256_hex(bytes) != hash {
            return Err(failure("integrity"));
        }
        let stage_error = |_| failure("staging");
        std::fs::create_dir_all(root).map_err(stage_error)?;
        let owner = lock_storage(root).map_err(stage_error)?;
        let scratch = root.join(".candidate");
        if scratch.exists() {
            std::fs::remove_dir_all(&scratch).map_err(stage_error)?;
        }
        std::fs::create_dir(&scratch).map_err(stage_error)?;
        let payload = scratch.join("source");
        std::fs::create_dir(&payload).map_err(stage_error)?;
        extract_zip_safely(bytes, &payload).map_err(|_| failure("invalid-release"))?;
        std::fs::write(scratch.join("repository.zip"), bytes).map_err(stage_error)?;
        let destination = root.join(hash);
        if destination.try_exists().map_err(stage_error)?
            && (super::hash_addon_tree_sync(&destination.join("source"))
                .map_err(|_| failure("integrity"))?
                != super::hash_addon_tree_sync(&payload).map_err(|_| failure("integrity"))?
                || !saved_archive_matches(&destination.join("repository.zip"), bytes)
                    .map_err(stage_error)?)
        {
            return Err(failure("integrity"));
        }
        Ok(Self {
            scratch,
            destination,
            _owner: owner,
        })
    }

    fn promote(&self) -> Result<PathBuf, AddonError> {
        if !self
            .destination
            .try_exists()
            .map_err(super::package_io_error)?
        {
            std::fs::rename(&self.scratch, &self.destination).map_err(super::package_io_error)?;
        }
        dunce::canonicalize(self.destination.join("source")).map_err(super::package_io_error)
    }
}

fn lock_storage(root: &Path) -> std::io::Result<File> {
    let owner = File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(".lock"))?;
    owner.try_lock()?;
    Ok(owner)
}

fn prune_retired(root: &Path, retained: &str) -> std::io::Result<()> {
    for entry in std::fs::read_dir(root)? {
        let entry = entry?;
        if entry.file_type()?.is_dir()
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| name == ".candidate" || (is_digest(name) && name != retained))
        {
            std::fs::remove_dir_all(entry.path())?;
        }
    }
    Ok(())
}

async fn cleanup_interrupted(pool: &DbPool, root: &Path) -> Result<(), AddonError> {
    let root = root.join("downloaded");
    if !root.try_exists().map_err(super::package_io_error)? {
        return Ok(());
    }
    // A cancelled spawn_blocking extraction can still own the directory. It
    // cannot publish without the matching SQL lease. Let that owner finish.
    let Ok(owner) = lock_storage(&root) else {
        return Ok(());
    };
    let retained: String =
        sqlx::query_scalar(r#"SELECT "ArchiveSha256" FROM "OfficialAddonSource" WHERE "Id" = 1"#)
            .fetch_one(pool)
            .await
            .map_err(database_error)?;
    tokio::task::spawn_blocking(move || {
        let _owner = owner;
        prune_retired(&root, &retained)
    })
    .await
    .map_err(|_| AddonError::Package("official repository cleanup interrupted".into()))?
    .map_err(super::package_io_error)
}

fn saved_archive_matches(path: &Path, expected: &[u8]) -> std::io::Result<bool> {
    use std::io::Read as _;
    let mut reader = std::io::BufReader::new(File::open(path)?);
    let mut buffer = [0; 8192];
    for chunk in expected.chunks(buffer.len()) {
        reader.read_exact(&mut buffer[..chunk.len()])?;
        if &buffer[..chunk.len()] != chunk {
            return Ok(false);
        }
    }
    Ok(reader.read(&mut buffer[..1])? == 0)
}

/// The health and admin surfaces expose classifications, never remote or filesystem text.
pub(super) fn diagnostic(code: &str) -> &'static str {
    const CODES: &[&str] = &[
        "rate-limit",
        "network",
        "timeout",
        "metadata",
        "http",
        "origin",
        "invalid-release",
        "integrity",
        "incompatible-release",
        "staging",
        "check-limit",
    ];
    CODES
        .iter()
        .copied()
        .find(|&known| known == code)
        .unwrap_or("check-failed")
}

async fn finish(
    pool: &DbPool,
    claim: &Claim,
    mut result: Result<Option<Candidate>, FetchError>,
    now: i64,
) -> Result<(), AddonError> {
    let mut tx = begin_write(pool).await.map_err(database_error)?;
    // Publisher throttling applies to this shared origin even if the operator
    // cancelled the lease while a response was in flight. A stale owner never
    // changes offer contents, the new owner's lease, or its reported result.
    if let Err(FetchError {
        retry_after_seconds: Some(delay),
        ..
    }) = &result
    {
        sqlx::query(r#"UPDATE "OfficialAddonSource" SET "RetryAt" = MAX(COALESCE("RetryAt", 0), ?) WHERE "Id" = 1"#)
            .bind(now.saturating_add((*delay).max(0))).execute(&mut *tx).await.map_err(database_error)?;
    }
    let Some(failures): Option<i64> = sqlx::query_scalar(
        r#"SELECT p."FailureCount" FROM "OfficialAddonSource" p, "AddonSource" s
           WHERE p."Id" = 1 AND p."Generation" = ? AND p."CheckOwner" = ? AND p."CheckExpires" > ?
              AND p."State" = 'active' AND p."Enabled" AND (p."CheckManual" OR p."AutomaticUpdates")
              AND s."Id" = ? AND s."Kind" = 'official' AND s."StateRevision" = ?"#,
    )
    .bind(claim.generation)
    .bind(&claim.owner)
    .bind(now)
    .bind(BUNDLED_REPOSITORY_ID)
    .bind(claim.source_revision)
    .fetch_optional(&mut *tx)
    .await
    .map_err(database_error)?
    else {
        return tx.commit().await.map_err(database_error);
    };

    let mut promoted = None;
    if let Ok(Some(mut candidate)) = result {
        result = match super::verify_replacement(&mut tx, &candidate.snapshot, true).await {
            Err(AddonError::OfficialSourceConflict) => Err(failure("integrity")),
            Err(error) => return Err(error),
            Ok(()) => match candidate.stage.promote() {
                Err(_) => Err(failure("staging")),
                Ok(path) => {
                    candidate.snapshot.root = path;
                    candidate.snapshot.store(&mut tx, "official").await?;
                    sqlx::query(r#"UPDATE "OfficialAddonSource" SET "Downloaded" = 1,
                        "Version" = ?, "ArchiveSha256" = ?, "Generation" = "Generation" + 1 WHERE "Id" = 1"#)
                        .bind(format!("v{}", candidate.release.version)).bind(candidate.release.sha256)
                        .execute(&mut *tx).await.map_err(database_error)?;
                    promoted = Some(candidate.stage);
                    Ok(None)
                }
            },
        };
    }

    if let Err(error) = result {
        // Three short retries (5, 10 and 20 minutes plus positive jitter), then
        // return to the daily schedule. A publisher deadline is always a floor.
        let failures = failures.saturating_add(1).clamp(1, 4);
        let backoff = if failures < 4 {
            300 << (failures - 1)
        } else {
            DAY
        };
        let jitter = i64::from(Uuid::new_v4().as_bytes()[0] % 60);
        let delay = (backoff + jitter).max(error.retry_after_seconds.unwrap_or_default());
        sqlx::query(r#"UPDATE "OfficialAddonSource" SET "CheckOwner" = NULL, "CheckExpires" = NULL, "CheckManual" = 0,
            "ManualPending" = CASE WHEN ? >= 4 THEN 0 ELSE "ManualPending" END,
            "RetryAt" = MAX(COALESCE("RetryAt", 0), ?), "FailureCount" = ?, "RefreshError" = ? WHERE "Id" = 1"#)
            .bind(failures).bind(now.saturating_add(delay)).bind(failures).bind(diagnostic(error.code))
            .execute(&mut *tx).await.map_err(database_error)?;
    } else {
        sqlx::query(
            r#"UPDATE "OfficialAddonSource" SET "LastSuccess" = ?, "NextDue" = ?, "RetryAt" = MAX(COALESCE("RetryAt", 0), ?),
            "CheckOwner" = NULL, "CheckExpires" = NULL, "CheckManual" = 0, "ManualPending" = 0,
            "FailureCount" = 0, "RefreshError" = NULL WHERE "Id" = 1"#,
        )
        .bind(now)
        .bind(now + DAY)
        .bind(now + MANUAL_SPACING)
        .execute(&mut *tx)
        .await
        .map_err(database_error)?;
    }
    tx.commit().await.map_err(database_error)?;
    if let Some(stage) = promoted {
        tokio::task::spawn_blocking(move || {
            let destination = &stage.destination;
            let result = prune_retired(
                destination.parent().expect("digest directory has a parent"),
                destination
                    .file_name()
                    .and_then(|name| name.to_str())
                    .expect("validated digest directory"),
            );
            if result.is_err() {
                tracing::warn!("could not clean up retired official repository snapshots");
            }
        })
        .await
        .map_err(|_| AddonError::Package("official repository cleanup interrupted".into()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
