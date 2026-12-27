use std::io::{Cursor, Read as _, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use crate::addons::official::{activate, pin, remove, set_enabled, status, tests::archive};

struct Fixture {
    _temp: tempfile::TempDir,
    database: String,
    pool: DbPool,
    root: PathBuf,
    now: i64,
}

impl Fixture {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("snapshots");
        let database = format!("sqlite:{}", temp.path().join("test.db").display());
        let pool = crate::db::init(&database).await.unwrap();
        activate(&pool, &archive(), &root, None).await.unwrap();
        Self {
            _temp: temp,
            database,
            pool,
            root,
            now: Utc::now().timestamp(),
        }
    }

    async fn token(&self) -> String {
        status(&self.pool).await.unwrap().owner_token
    }
    async fn check(&self, remote: &MockCatalog, when: i64) {
        run_due_with(&self.pool, remote, &self.root, &|| when)
            .await
            .unwrap();
    }

    async fn reopen(&mut self) {
        self.pool.close().await;
        self.pool = crate::db::init(&self.database).await.unwrap();
    }
}

struct MockCatalog {
    metadata: Result<Vec<Release>, FetchError>,
    packages: Vec<(Release, Vec<u8>)>,
    requests: AtomicUsize,
    downloads: AtomicUsize,
}

impl MockCatalog {
    fn new(packages: Vec<(Release, Vec<u8>)>) -> Self {
        let metadata = Ok(packages.iter().map(|(r, _)| r.clone()).collect());
        Self {
            metadata,
            packages,
            requests: AtomicUsize::new(0),
            downloads: AtomicUsize::new(0),
        }
    }
}

#[async_trait::async_trait]
impl CatalogTransport for MockCatalog {
    async fn candidates(&self, _: &Version) -> Result<Vec<Release>, FetchError> {
        self.requests.fetch_add(1, Ordering::SeqCst);
        self.metadata.clone()
    }
    async fn download(&self, release: &Release) -> Result<Vec<u8>, FetchError> {
        self.downloads.fetch_add(1, Ordering::SeqCst);
        Ok(self
            .packages
            .iter()
            .find(|(r, _)| r == release)
            .unwrap()
            .1
            .clone())
    }
}

fn package(version: &str, bytes: Vec<u8>) -> (Release, Vec<u8>) {
    (
        Release {
            version: Version::parse(version).unwrap(),
            size: bytes.len() as u64,
            sha256: sha256_hex(&bytes),
        },
        bytes,
    )
}

fn current() -> (Release, Vec<u8>) {
    let pin = pin().unwrap();
    package(
        pin.version.trim_start_matches('v'),
        std::fs::read(archive()).unwrap(),
    )
}

// Repack the real distribution, retaining one unchanged offered package. The
// update legitimately withdraws the installed yt-dlp from future discovery.
fn catalog_bytes(incompatible: bool) -> Vec<u8> {
    repack_catalog(incompatible, false)
}

fn repack_catalog(incompatible: bool, include_update: bool) -> Vec<u8> {
    let mut source = zip::ZipArchive::new(File::open(archive()).unwrap()).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        let mut file = source.by_index(index).unwrap();
        let name = file.name().unwrap();
        let yt_dlp = name.starts_with("addons/org.ersatzrs.addon.yt-dlp/");
        if !(name == "repository.toml"
            || name.starts_with("addons/org.ersatzrs.addon.internet-archive/")
            || (include_update && yt_dlp))
        {
            continue;
        }
        if file.is_dir() {
            continue;
        }
        let options = zip::write::SimpleFileOptions::default()
            .unix_permissions(file.unix_mode().unwrap_or(0o644));
        writer.start_file(name.as_ref(), options).unwrap();
        let manifest = name.ends_with("/addon.toml");
        let mut bytes = vec![];
        file.read_to_end(&mut bytes).unwrap();
        if manifest && include_update {
            let text = std::str::from_utf8(&bytes).unwrap();
            let version = text
                .lines()
                .find(|line| line.starts_with("version ="))
                .unwrap();
            bytes = text.replace(version, r#"version = "3.0.0""#).into_bytes();
        }
        if manifest && incompatible && !yt_dlp {
            let text = std::str::from_utf8(&bytes).unwrap();
            let line = text
                .lines()
                .find(|line| line.starts_with("host_version ="))
                .unwrap();
            bytes = text
                .replace(line, "host_version = \">=999.0.0\"")
                .into_bytes();
        }
        writer.write_all(&bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[tokio::test]
async fn compatible_update_survives_a_sibling_requiring_a_newer_host() {
    let mut f = Fixture::new().await;
    let installed = super::super::tests::insert_installed_offer(&f.pool).await;
    let remote = MockCatalog::new(vec![
        package("1.0.0", repack_catalog(true, true)),
        current(),
    ]);
    f.check(&remote, f.now).await;
    assert_eq!(
        status(&f.pool).await.unwrap().version.as_deref(),
        Some("v1.0.0")
    );
    assert_eq!(
        crate::addons::load_installed_addon(&f.pool, &installed.addon_id)
            .await
            .unwrap()
            .unwrap(),
        installed
    );
    remove(&f.pool, &f.token().await).await.unwrap();
    f.reopen().await;
    activate(
        &f.pool,
        Path::new("missing-host-archive"),
        &f.root,
        Some(&f.token().await),
    )
    .await
    .unwrap();
    let offers = crate::addons::list_local_available_addons(&f.pool)
        .await
        .unwrap();
    let update = offers
        .iter()
        .find(|o| o.addon.id == installed.addon_id)
        .unwrap();
    assert!(update.host_compatible && update.package_available);
    assert!(update.addon.version > installed.version);
    let incompatible = offers.iter().find(|o| !o.host_compatible).unwrap();
    let (path, digest): (String, String) = sqlx::query_as(
        r#"SELECT s."RootPath", o."ContentSha256" FROM "AddonSource" s
           JOIN "AddonSourceOffer" o ON o."SourceId" = s."Id"
           WHERE s."Id" = ? AND o."AddonId" = ?"#,
    )
    .bind(BUNDLED_REPOSITORY_ID)
    .bind(&incompatible.addon.id)
    .fetch_one(&f.pool)
    .await
    .unwrap();
    assert!(matches!(
        crate::addons::stage_reviewed_local_offer(&f.pool, PathBuf::from(path).join("addons").join(&incompatible.addon.id),
            BUNDLED_REPOSITORY_ID, &incompatible.addon.id, &digest, false).await,
        Err(AddonError::Validation(message)) if message.contains("does not support")
    ));
}

#[tokio::test]
async fn manual_and_automatic_share_one_lease_and_policy_changes_fence_the_right_owner() {
    let f = Fixture::new().await;
    let (a, b) = tokio::join!(claim(&f.pool, f.now), claim(&f.pool, f.now));
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_ne!(a.is_some(), b.is_some());
    let automatic = a.or(b).unwrap();
    request_manual(&f.pool, &f.token().await).await.unwrap();
    assert!(claim(&f.pool, f.now).await.unwrap().is_none());
    set_automatic(&f.pool, false, &f.token().await)
        .await
        .unwrap();
    set_automatic(&f.pool, true, &f.token().await)
        .await
        .unwrap();
    finish(&f.pool, &automatic, Ok(None), f.now).await.unwrap();
    assert!(status(&f.pool).await.unwrap().last_success.is_none());
    let manual = claim(&f.pool, f.now).await.unwrap().unwrap();
    set_automatic(&f.pool, false, &f.token().await)
        .await
        .unwrap();
    finish(&f.pool, &manual, Ok(None), f.now).await.unwrap();
    let status = status(&f.pool).await.unwrap();
    assert!(status.last_success.is_some());
    assert!(!status.manual_pending && !status.automatic_updates);
    assert!(claim(&f.pool, f.now + DAY).await.unwrap().is_none());
    request_manual(&f.pool, &f.token().await).await.unwrap();
    assert!(claim(&f.pool, f.now + MANUAL_SPACING - 1)
        .await
        .unwrap()
        .is_none());
    let manual = claim(&f.pool, f.now + MANUAL_SPACING)
        .await
        .unwrap()
        .unwrap();
    set_enabled(&f.pool, false, &f.token().await).await.unwrap();
    finish(
        &f.pool,
        &manual,
        Err(failure("network")),
        f.now + MANUAL_SPACING,
    )
    .await
    .unwrap();
    assert!(super::super::status(&f.pool)
        .await
        .unwrap()
        .refresh_error
        .is_none());
    assert!(request_manual(&f.pool, &f.token().await).await.is_err());
    assert!(claim(&f.pool, f.now + DAY).await.unwrap().is_none());
}

#[tokio::test]
async fn rate_limit_survives_restart_and_manual_requests_then_recovers() {
    let mut f = Fixture::new().await;
    let mut remote = MockCatalog::new(vec![current()]);
    remote.metadata = Err(FetchError {
        code: "rate-limit",
        retry_after_seconds: Some(7200),
    });
    set_automatic(&f.pool, false, &f.token().await)
        .await
        .unwrap();
    request_manual(&f.pool, &f.token().await).await.unwrap();
    f.check(&remote, f.now).await;
    let failed = status(&f.pool).await.unwrap();
    assert_eq!(failed.refresh_error.as_deref(), Some("rate-limit"));
    assert!(failed.last_success.is_none() && failed.manual_pending && !failed.downloaded);
    f.reopen().await;
    request_manual(&f.pool, &f.token().await).await.unwrap();
    f.check(&remote, f.now + 7199).await;
    assert_eq!(remote.requests.load(Ordering::SeqCst), 1);
    let unchanged = MockCatalog::new(vec![current()]);
    f.check(&unchanged, f.now + 7200).await;
    assert_eq!(unchanged.requests.load(Ordering::SeqCst), 1);
    assert_eq!(unchanged.downloads.load(Ordering::SeqCst), 0);
    let recovered = status(&f.pool).await.unwrap();
    assert!(
        recovered.last_success.is_some()
            && !recovered.manual_pending
            && recovered.refresh_error.is_none()
    );
    assert_eq!(recovered.version, failed.version);
}

#[tokio::test]
async fn newest_compatible_offer_updates_atomically_preserving_installed_data_and_offline_readoption(
) {
    let mut f = Fixture::new().await;
    let previous = super::super::tests::insert_installed_offer(&f.pool).await;
    let bytes = f.root.join("installed-package");
    std::fs::write(&bytes, b"running executable").unwrap();
    sqlx::query(r#"UPDATE "AddonInstallation" SET "InstallPath" = ? WHERE "AddonId" = ?"#)
        .bind(bytes.to_str().unwrap())
        .bind(&previous.addon_id)
        .execute(&f.pool)
        .await
        .unwrap();
    let before = crate::addons::load_installed_addon(&f.pool, &previous.addon_id)
        .await
        .unwrap()
        .unwrap();
    let next = package("1.0.0", catalog_bytes(false));
    let remote = MockCatalog::new(vec![
        package("2.0.0", catalog_bytes(true)),
        next.clone(),
        current(),
    ]);
    f.check(&remote, f.now).await;
    assert_eq!(remote.downloads.load(Ordering::SeqCst), 2);
    let result = status(&f.pool).await.unwrap();
    assert!(
        result.downloaded && result.last_success.is_some(),
        "{result:?}"
    );
    assert_eq!(result.version.as_deref(), Some("v1.0.0"));
    assert_eq!(
        crate::addons::list_local_available_addons(&f.pool)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        crate::addons::load_installed_addon(&f.pool, &previous.addon_id)
            .await
            .unwrap()
            .unwrap(),
        before
    );
    assert_eq!(std::fs::read(bytes).unwrap(), b"running executable");
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            r#"SELECT "Value" FROM "AddonSetting" WHERE "AddonId" = ? AND "Key" = 'TEST'"#
        )
        .bind(&previous.addon_id)
        .fetch_one(&f.pool)
        .await
        .unwrap(),
        "preserved"
    );
    // A later catalog tag may legitimately use the exact same archive digest.
    f.check(
        &MockCatalog::new(vec![package("1.1.0", next.1.clone()), next]),
        f.now + DAY,
    )
    .await;
    assert_eq!(
        status(&f.pool).await.unwrap().version.as_deref(),
        Some("v1.1.0")
    );
    remove(&f.pool, &f.token().await).await.unwrap();
    f.reopen().await;
    activate(
        &f.pool,
        Path::new("missing-host-archive"),
        &f.root,
        Some(&f.token().await),
    )
    .await
    .unwrap();
    let restored = status(&f.pool).await.unwrap();
    assert!(restored.downloaded);
    assert_eq!(restored.version.as_deref(), Some("v1.1.0"));
}

#[tokio::test]
async fn expired_attempt_and_uncommitted_rename_recover_without_a_stale_promotion() {
    let mut f = Fixture::new().await;
    let original = status(&f.pool).await.unwrap();
    let stopped = claim(&f.pool, f.now).await.unwrap().unwrap();
    let next = package("1.0.0", catalog_bytes(false));
    let remote = MockCatalog::new(vec![next, current()]);
    let candidate = select_candidate(&remote, &stopped, &f.root)
        .await
        .unwrap()
        .unwrap();
    let orphan = candidate.stage.promote().unwrap();
    drop(candidate);
    f.reopen().await;
    assert_eq!(status(&f.pool).await.unwrap().version, original.version);
    assert!(orphan.is_dir());
    f.check(&remote, f.now + LEASE_SECONDS - 1).await;
    assert_eq!(remote.requests.load(Ordering::SeqCst), 1);
    f.check(&remote, f.now + LEASE_SECONDS).await;
    let promoted = status(&f.pool).await.unwrap();
    assert_eq!(promoted.version.as_deref(), Some("v1.0.0"));
    finish(
        &f.pool,
        &stopped,
        Err(failure("timeout")),
        f.now + LEASE_SECONDS + 1,
    )
    .await
    .unwrap();
    assert_eq!(status(&f.pool).await.unwrap(), promoted);
}

#[tokio::test]
async fn reissue_or_corrupt_archive_never_replaces_offers_or_records_success() {
    let f = Fixture::new().await;
    let original_offers = crate::addons::list_local_available_addons(&f.pool)
        .await
        .unwrap();
    assert!(!original_offers.is_empty());
    let (mut original, bytes) = current();
    original.sha256 = "f".repeat(64);
    let next = package("1.0.0", catalog_bytes(false));
    let conflict = MockCatalog::new(vec![next.clone(), (original, bytes)]);
    f.check(&conflict, f.now).await;
    assert_eq!(conflict.downloads.load(Ordering::SeqCst), 0);
    let corrupt = MockCatalog::new(vec![(next.0, vec![0; 128]), current()]);
    f.check(&corrupt, f.now + DAY).await;
    assert_eq!(corrupt.downloads.load(Ordering::SeqCst), 1);
    let state = status(&f.pool).await.unwrap();
    assert_eq!(state.refresh_error.as_deref(), Some("integrity"));
    assert!(state.last_success.is_none() && !state.downloaded);
    assert_eq!(
        crate::addons::list_local_available_addons(&f.pool)
            .await
            .unwrap(),
        original_offers
    );
}

struct PausedDownload {
    catalog: MockCatalog,
    started: tokio::sync::Notify,
}

#[async_trait::async_trait]
impl CatalogTransport for PausedDownload {
    async fn candidates(&self, installed: &Version) -> Result<Vec<Release>, FetchError> {
        self.catalog.candidates(installed).await
    }

    async fn download(&self, _: &Release) -> Result<Vec<u8>, FetchError> {
        self.started.notify_one();
        std::future::pending().await
    }
}

#[tokio::test]
async fn shutdown_cancels_the_download_and_the_next_process_recovers_the_queued_request() {
    let mut f = Fixture::new().await;
    let original = status(&f.pool).await.unwrap();
    let next = package("1.0.0", catalog_bytes(false));
    let remote = PausedDownload {
        catalog: MockCatalog::new(vec![next, current()]),
        started: tokio::sync::Notify::new(),
    };
    {
        let clock = || f.now;
        let worker = run_due_with(&f.pool, &remote, &f.root, &clock);
        tokio::pin!(worker);
        tokio::select! {
            result = &mut worker => panic!("worker ended before shutdown: {result:?}"),
            () = remote.started.notified() => {}
        }
        request_manual(&f.pool, &f.token().await).await.unwrap();
        // Another tick coalesces with the running automatic check.
        f.check(&remote.catalog, f.now).await;
        assert_eq!(remote.catalog.requests.load(Ordering::SeqCst), 1);
    }
    f.reopen().await;
    let state = status(&f.pool).await.unwrap();
    assert!(state.manual_pending && state.last_success.is_none());
    assert_eq!(state.version, original.version);
    f.check(&remote.catalog, f.now + LEASE_SECONDS).await;
    let recovered = status(&f.pool).await.unwrap();
    assert!(recovered.downloaded && !recovered.manual_pending);
    assert_eq!(recovered.version.as_deref(), Some("v1.0.0"));
}

#[tokio::test]
async fn changed_source_revision_fences_even_a_fully_valid_staged_catalog() {
    let f = Fixture::new().await;
    let original = status(&f.pool).await.unwrap();
    let lease = claim(&f.pool, f.now).await.unwrap().unwrap();
    let remote = MockCatalog::new(vec![package("1.0.0", catalog_bytes(false)), current()]);
    let candidate = select_candidate(&remote, &lease, &f.root).await.unwrap();
    sqlx::query(r#"UPDATE "AddonSource" SET "StateRevision" = "StateRevision" + 1 WHERE "Id" = ?"#)
        .bind(BUNDLED_REPOSITORY_ID)
        .execute(&f.pool)
        .await
        .unwrap();
    finish(&f.pool, &lease, Ok(candidate), f.now).await.unwrap();
    let result = status(&f.pool).await.unwrap();
    assert_eq!(result.version, original.version);
    assert!(!result.downloaded && result.last_success.is_none());
}

#[tokio::test]
async fn completed_attempt_cannot_shorten_a_late_shared_publisher_deadline() {
    let f = Fixture::new().await;
    let cancelled = claim(&f.pool, f.now).await.unwrap().unwrap();
    set_automatic(&f.pool, false, &f.token().await)
        .await
        .unwrap();
    request_manual(&f.pool, &f.token().await).await.unwrap();
    let active = claim(&f.pool, f.now).await.unwrap().unwrap();
    finish(
        &f.pool,
        &cancelled,
        Err(FetchError {
            code: "rate-limit",
            retry_after_seconds: Some(i64::MAX),
        }),
        f.now,
    )
    .await
    .unwrap();
    finish(&f.pool, &active, Ok(None), f.now).await.unwrap();
    let state = status(&f.pool).await.unwrap();
    assert!(state.last_success.is_some() && state.refresh_error.is_none());
    request_manual(&f.pool, &f.token().await).await.unwrap();
    assert!(claim(&f.pool, f.now + DAY).await.unwrap().is_none());
}

#[tokio::test]
async fn confirmed_current_compatible_release_is_successful_and_indeterminate_checks_are_not() {
    let f = Fixture::new().await;
    let incompatible = package("1.0.0", catalog_bytes(true));
    let remote = MockCatalog::new(vec![incompatible.clone(), current()]);
    f.check(&remote, f.now).await;
    let confirmed = status(&f.pool).await.unwrap();
    assert!(
        confirmed.last_success.is_some()
            && confirmed.refresh_error.is_none()
            && !confirmed.downloaded
    );
    f.check(&MockCatalog::new(vec![incompatible]), f.now + DAY)
        .await;
    let unresolved = status(&f.pool).await.unwrap();
    assert_eq!(unresolved.last_success, confirmed.last_success);
    assert_eq!(
        unresolved.refresh_error.as_deref(),
        Some("incompatible-release")
    );
    assert_eq!(unresolved.version, confirmed.version);
}
