use anyhow::Context;
use clap::{Parser, ValueEnum};
use ersatzrs_core::repositories::{
    ConfigRepository, ManagedLibraryOperationClaim, ManagedLibraryOperationRepository,
    ManagedLibraryScanSpec,
};
use ersatzrs_domain::{ManagedLibraryOperationKind, ManagedLibraryOperationState, MediaSourceKind};
use ersatzrs_infra::db;
use ersatzrs_infra::db::DbPool;
use ersatzrs_infra::ffprobe::LocalProbeCleanupScope;
use ersatzrs_infra::repositories::{
    SqliteConfigRepository, SqliteManagedLibraryOperationRepository,
};
use ersatzrs_infra::{emby, jellyfin, plex};
use ersatzrs_scanner::{scan_local_library, LocalScanConfig};
use std::future::Future;
use tracing::info;

#[derive(Debug, Parser)]
#[command(about = "Run one ErsatzRS media library scan")]
struct Args {
    #[arg(long, value_enum)]
    provider: Provider,
    #[arg(long)]
    library_id: i64,
    #[arg(long)]
    ffprobe_path: Option<String>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long)]
    deep_scan: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Provider {
    Local,
    Jellyfin,
    Plex,
    Emby,
}

impl Provider {
    const fn label(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Plex => "plex",
            Self::Jellyfin => "jellyfin",
            Self::Emby => "emby",
        }
    }
}

#[tokio::main]
#[allow(clippy::disallowed_methods)]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let startup = db::open_startup_database()
        .await
        .context("initialize database")?;
    init_logging(&startup.pool).await;

    run_scanner(&startup.pool, &args).await
}

async fn run_scanner(pool: &DbPool, args: &Args) -> anyhow::Result<()> {
    if args.dry_run {
        info!(
            library_id = args.library_id,
            provider = args.provider.label(),
            "dry run"
        );
        return Ok(());
    }

    let provider = match args.provider {
        Provider::Local => MediaSourceKind::Local,
        Provider::Jellyfin => MediaSourceKind::Jellyfin,
        Provider::Plex => MediaSourceKind::Plex,
        Provider::Emby => MediaSourceKind::Emby,
    };
    let operations = SqliteManagedLibraryOperationRepository(pool.clone());
    let operation = operations
        .enqueue_scan(
            ManagedLibraryOperationKind::ManualScan,
            args.library_id,
            ManagedLibraryScanSpec {
                provider,
                show_id: None,
                deep_scan: args.deep_scan,
            },
            false,
        )
        .await?
        .context("persist scanner operation")?;
    let claim = loop {
        if let Some(claim) = operations
            .claim_operation(operation.id, ersatzrs_time::Utc::now())
            .await?
        {
            break claim;
        }
        match operations.operation(operation.id).await? {
            Some(current) if current.state == ManagedLibraryOperationState::Completed => {
                info!(
                    operation_id = operation.id,
                    "scan completed by the active host worker"
                );
                return Ok(());
            }
            Some(current) if current.state == ManagedLibraryOperationState::Failed => {
                anyhow::bail!("persisted scan operation failed in the active host worker");
            }
            None => anyhow::bail!("persisted scan operation disappeared while waiting"),
            Some(_) => tokio::time::sleep(std::time::Duration::from_millis(250)).await,
        }
    };
    let heartbeat_operations = operations.clone();
    let heartbeat_claim = claim.clone();
    let heartbeat = async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(30));
        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            interval.tick().await;
            let current = heartbeat_operations
                .heartbeat(&heartbeat_claim, ersatzrs_time::Utc::now())
                .await
                .context("refresh standalone scanner lease")?;
            if !current {
                anyhow::bail!("standalone scanner lease is no longer current");
            }
        }
    };

    let scan = scan_claimed_library(pool, args, &claim);
    let result = Box::pin(run_while_lease_current(scan, heartbeat)).await;
    let result = match result? {
        ForegroundScanOutcome::Finished(result) => result,
        ForegroundScanOutcome::LeaseLost(error) => return Err(error),
    };
    match result {
        Ok(()) => {
            if !operations.complete_operation(&claim).await? {
                anyhow::bail!("scanner lease expired before completion could be persisted");
            }
        }
        Err(error) => {
            let _ = operations
                .fail_operation(&claim, "scan_failed", "standalone scanner operation failed")
                .await;
            return Err(error);
        }
    }

    Ok(())
}

#[derive(Debug)]
enum ForegroundScanOutcome {
    Finished(anyhow::Result<()>),
    LeaseLost(anyhow::Error),
}

async fn run_while_lease_current<Scan, Heartbeat>(
    scan: Scan,
    heartbeat: Heartbeat,
) -> anyhow::Result<ForegroundScanOutcome>
where
    Scan: Future<Output = anyhow::Result<()>>,
    Heartbeat: Future<Output = anyhow::Result<()>>,
{
    let scope = LocalProbeCleanupScope::new();
    tokio::pin!(heartbeat);
    let mut heartbeat_owned = true;
    let mut outcome = {
        let scan = scope.scope(scan);
        tokio::pin!(scan);
        let outcome = tokio::select! {
            result = &mut scan => ForegroundScanOutcome::Finished(result),
            result = &mut heartbeat => {
                heartbeat_owned = false;
                ForegroundScanOutcome::LeaseLost(heartbeat_error(result))
            },
        };
        scope.close();
        outcome
    };
    let cleanup = scope.wait_cleanup();
    tokio::pin!(cleanup);
    loop {
        tokio::select! {
            biased;
            result = &mut cleanup => {
                result.map_err(|_| anyhow::anyhow!("Local probe cleanup was not confirmed"))?;
                return Ok(outcome);
            }
            result = &mut heartbeat, if heartbeat_owned => {
                heartbeat_owned = false;
                outcome = ForegroundScanOutcome::LeaseLost(heartbeat_error(result));
            }
        }
    }
}

fn heartbeat_error(result: anyhow::Result<()>) -> anyhow::Error {
    result
        .err()
        .unwrap_or_else(|| anyhow::anyhow!("standalone scanner heartbeat stopped unexpectedly"))
}

#[allow(clippy::disallowed_methods)]
async fn init_logging(pool: &DbPool) {
    let base_filter = std::env::var("RUST_LOG")
        .unwrap_or_else(|_| ersatzrs_infra::logging::default_filter().to_owned());
    let filter = ersatzrs_infra::logging::logging_filter_from_database(pool, base_filter)
        .await
        .unwrap_or_else(|_| ersatzrs_infra::logging::default_filter().to_owned());

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_new(filter).unwrap_or_else(|_| {
                tracing_subscriber::EnvFilter::new(ersatzrs_infra::logging::default_filter())
            }),
        )
        .init();
}

async fn scan_claimed_library(
    pool: &DbPool,
    args: &Args,
    claim: &ManagedLibraryOperationClaim,
) -> anyhow::Result<()> {
    let count = match args.provider {
        Provider::Local => return scan_local(pool, args, claim).await,
        Provider::Jellyfin => {
            jellyfin::sync_library_by_id_with_managed_claim(
                pool,
                args.library_id,
                args.deep_scan,
                None,
                Some(claim),
            )
            .await?
        }
        Provider::Plex => {
            plex::sync_library_by_id_with_managed_claim(
                pool,
                args.library_id,
                args.deep_scan,
                None,
                Some(claim),
            )
            .await?
        }
        Provider::Emby => {
            emby::sync_library_by_id_with_managed_claim(
                pool,
                args.library_id,
                args.deep_scan,
                None,
                Some(claim),
            )
            .await?
        }
    };
    info!(count, provider = args.provider.label(), "scan complete");
    Ok(())
}

async fn scan_local(
    pool: &DbPool,
    args: &Args,
    managed_claim: &ManagedLibraryOperationClaim,
) -> anyhow::Result<()> {
    let report = scan_local_library(
        &ersatzrs_infra::local_scan::SqliteLocalScanRepository::new(pool.clone()),
        &LocalScanConfig {
            deep_scan: args.deep_scan,
            library_id: args.library_id,
            ffprobe_path: resolve_ffprobe_path(pool, args).await?,
            managed_claim: Some(managed_claim.clone()),
        },
    )
    .await?;
    if report.failed_files > 0 {
        anyhow::bail!("Local scan reported {} failed file(s)", report.failed_files);
    }
    info!(scanned_files = report.scanned_files, "local scan complete");
    Ok(())
}

/// Resolve the `ffprobe` path for a scan using the ADR 0008 runtime manager.
/// An explicit `--ffprobe-path` remains a one-shot override; otherwise scanner
/// shares the same managed runtime as the web host.
async fn resolve_ffprobe_path(pool: &DbPool, args: &Args) -> anyhow::Result<String> {
    if let Some(explicit) = args
        .ffprobe_path
        .as_ref()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        return Ok(explicit.to_owned());
    }

    let config = SqliteConfigRepository(pool.clone());
    let ffmpeg_config = config
        .get(ersatzrs_domain::CONFIG_KEY_FFMPEG_PATH)
        .await
        .ok()
        .flatten()
        .filter(|value| !value.is_empty());
    let ffprobe_config = config
        .get(ersatzrs_domain::CONFIG_KEY_FFPROBE_PATH)
        .await
        .ok()
        .flatten()
        .filter(|value| !value.is_empty());

    let manager = ersatzrs_ffmpeg::FfmpegRuntimeManagerConfig::from_env(
        ersatzrs_infra::file_system_layout::ffmpeg_runtime_folder(),
    );
    let report = ersatzrs_ffmpeg::resolve_or_acquire_ffmpeg_runtime(
        &manager,
        ffmpeg_config.as_deref(),
        ffprobe_config.as_deref(),
    )
    .await
    .context("resolve FFmpeg runtime for scanner")?;
    ersatzrs_ffmpeg::set_resolved_ffmpeg_tools(
        report.ffmpeg.path.clone(),
        report.ffprobe.path.clone(),
    );
    Ok(report.ffprobe.path)
}

#[cfg(test)]
mod tests {
    use super::{run_scanner, run_while_lease_current, Args, ForegroundScanOutcome, Provider};
    use httpmock::{prelude::*, Mock};
    use serde_json::json;
    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::{Executor, Row, SqlitePool};
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    };

    async fn test_db() -> SqlitePool {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("create in-memory sqlite pool");

        pool.execute("PRAGMA foreign_keys = ON")
            .await
            .expect("enable sqlite foreign keys");

        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .expect("run migrations");

        pool.execute(
            r#"INSERT OR IGNORE INTO "Resolution" ("Id", "Name", "Width", "Height")
               VALUES (1, '1920x1080', 1920, 1080)"#,
        )
        .await
        .expect("seed resolution");

        pool
    }

    async fn mock_plex_scan_page(server: &MockServer) -> Mock<'_> {
        server
            .mock_async(|when, then| {
                when.method(GET)
                    .path("/library/sections/library-key/all")
                    .header("Accept", "application/json")
                    .header("X-Plex-Token", "db-token")
                    .query_param("X-Plex-Container-Start", "0")
                    .query_param("X-Plex-Container-Size", "100");
                then.status(200).json_body(json!({
                    "MediaContainer": {
                        "totalSize": 1,
                        "Metadata": [
                            {
                                "key": "/library/metadata/1",
                                "title": "Movie",
                                "addedAt": 1_776_406_400,
                                "updatedAt": 1_776_406_500,
                                "index": 1,
                                "media": [
                                    {
                                        "id": 1,
                                        "duration": 120_000,
                                        "width": 1920,
                                        "height": 1080,
                                        "aspectRatio": 1.777,
                                        "part": [
                                            {
                                                "id": 2,
                                                "key": "/library/parts/1",
                                                "file": "/media/movie.mkv",
                                                "stream": [
                                                    {
                                                        "id": 1,
                                                        "index": 0,
                                                        "streamType": 1,
                                                        "codec": "h264",
                                                        "width": 1920,
                                                        "height": 1080,
                                                        "scanType": "progressive",
                                                        "frameRate": "24.000"
                                                    }
                                                ]
                                            }
                                        ]
                                    }
                                ]
                            }
                        ]
                    }
                }));
            })
            .await
    }

    async fn seed_plex_scan_db(pool: &SqlitePool, base_url: &str) {
        pool.execute(r#"INSERT INTO "MediaSource" ("Id") VALUES (10)"#)
            .await
            .expect("seed media source");
        pool.execute(
            r#"INSERT INTO "PlexMediaSource" ("Id", "ClientIdentifier") VALUES (10, 'client-1')"#,
        )
        .await
        .expect("seed plex media source");
        sqlx::query(
            r#"INSERT INTO "PlexConnection" ("Id", "IsActive", "Uri", "PlexMediaSourceId")
               VALUES (?, 1, ?, 10)"#,
        )
        .bind(1_i64)
        .bind(base_url)
        .execute(pool)
        .await
        .expect("seed plex connection");
        pool.execute(
            r#"INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
               VALUES (5, 'Plex Movies', 1, 10)"#,
        )
        .await
        .expect("seed library");
        pool.execute(
            r#"INSERT INTO "PlexLibrary" ("Id", "Key", "ShouldSyncItems")
               VALUES (5, 'library-key', 1)"#,
        )
        .await
        .expect("seed plex library");
        sqlx::query(r#"REPLACE INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)"#)
            .bind("plex.server_auth_token.client-1")
            .bind("db-token")
            .execute(pool)
            .await
            .expect("seed config element");
    }

    fn plex_scan_args() -> Args {
        Args {
            provider: Provider::Plex,
            library_id: 5,
            ffprobe_path: Some("ffprobe".to_owned()),
            dry_run: false,
            deep_scan: false,
        }
    }

    fn dry_run_args(provider: Provider) -> Args {
        Args {
            provider,
            library_id: 999,
            ffprobe_path: Some("ffprobe".to_owned()),
            dry_run: true,
            deep_scan: false,
        }
    }

    #[tokio::test]
    async fn heartbeat_failure_cancels_the_foreground_scan() {
        struct DropFlag(Arc<AtomicBool>);

        impl Drop for DropFlag {
            fn drop(&mut self) {
                self.0.store(true, Ordering::SeqCst);
            }
        }

        let started = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::new(AtomicBool::new(false));
        let scan_started = started.clone();
        let scan_cancelled = cancelled.clone();
        let scan = async move {
            let _drop_flag = DropFlag(scan_cancelled);
            scan_started.store(true, Ordering::SeqCst);
            std::future::pending::<anyhow::Result<()>>().await
        };
        let heartbeat = async move {
            while !started.load(Ordering::SeqCst) {
                tokio::task::yield_now().await;
            }
            anyhow::bail!("lease heartbeat failed")
        };

        let outcome = run_while_lease_current(scan, heartbeat)
            .await
            .expect("cancelled scan cleanup is confirmed");
        let ForegroundScanOutcome::LeaseLost(error) = outcome else {
            panic!("heartbeat loss must not become a finished scan");
        };

        assert!(error.to_string().contains("lease heartbeat failed"));
        assert!(
            cancelled.load(Ordering::SeqCst),
            "the foreground scan future must be dropped before returning"
        );
    }

    #[tokio::test]
    async fn confirmed_scan_failure_remains_a_finished_failure() {
        let outcome = run_while_lease_current(
            async { anyhow::bail!("ordinary scan failure") },
            std::future::pending(),
        )
        .await
        .expect("no local owners remain");
        let ForegroundScanOutcome::Finished(Err(error)) = outcome else {
            panic!("confirmed scan error must remain eligible for failure persistence");
        };
        assert_eq!(error.to_string(), "ordinary scan failure");
    }

    // Unix-only fixture exercises process groups; native Windows acceptance
    // remains responsible for the corresponding JobObject runtime proof.
    #[cfg(unix)]
    #[tokio::test]
    async fn foreground_lease_loss_reaps_actual_local_probe_before_returning() {
        use ersatzrs_infra::ffprobe::{FfprobeExtractor, LocalProbeCleanupScope};
        use std::os::unix::fs::PermissionsExt as _;
        let directory = tempfile::tempdir().expect("temporary probe fixture");
        let program = directory.path().join("probe.sh");
        let ready = directory.path().join("probe.sh.ready");
        std::fs::write(
            &program,
            "#!/bin/sh\nprintf '%s' \"$$\" > \"$0.ready\"\nexec sleep 60\n",
        )
        .expect("write original probe fixture");
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o700))
            .expect("make probe executable");
        let extractor = FfprobeExtractor::new(program.to_string_lossy());
        let completed = Arc::new(AtomicBool::new(false));
        let (scope_sender, scope_receiver) = tokio::sync::oneshot::channel();
        let scan = async {
            scope_sender
                .send(LocalProbeCleanupScope::current().expect("managed scan scope"))
                .expect("retain cleanup scope");
            let _ = extractor.extract("synthetic.mkv").await;
            completed.store(true, Ordering::SeqCst);
            Ok(())
        };
        let heartbeat = async {
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                while std::fs::read_to_string(&ready)
                    .ok()
                    .and_then(|value| value.parse::<u32>().ok())
                    .is_none()
                {
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
            })
            .await
            .expect("probe became active");
            anyhow::bail!("lease lost while probing")
        };
        let outcome = tokio::time::timeout(
            std::time::Duration::from_secs(9),
            run_while_lease_current(scan, heartbeat),
        )
        .await
        .expect("owned cleanup finishes")
        .expect("cleanup confirmed");
        assert!(
            matches!(outcome, ForegroundScanOutcome::LeaseLost(_)),
            "lease loss cannot enter terminal success/failure persistence"
        );
        assert!(!completed.load(Ordering::SeqCst));
        assert_eq!(
            scope_receiver
                .await
                .expect("cleanup scope")
                .cleanup_status(),
            Ok(true)
        );
        let pid = std::fs::read_to_string(&ready).expect("probe process identity");
        let alive = tokio::process::Command::new("/bin/sh")
            .args(["-c", "kill -0 \"$1\"", "probe-check", pid.as_str()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .await
            .expect("inspect probe process")
            .success();
        assert!(!alive, "probe process is reaped before lease-loss return");
    }

    #[tokio::test]
    async fn jellyfin_dry_run_returns_before_loading_credentials() {
        let pool = test_db().await;

        run_scanner(&pool, &dry_run_args(Provider::Jellyfin))
            .await
            .expect("jellyfin dry run should short-circuit");
    }

    #[tokio::test]
    async fn plex_dry_run_returns_before_loading_credentials() {
        let pool = test_db().await;

        run_scanner(&pool, &dry_run_args(Provider::Plex))
            .await
            .expect("plex dry run should short-circuit");
    }

    #[tokio::test]
    async fn emby_dry_run_returns_before_loading_credentials() {
        let pool = test_db().await;

        run_scanner(&pool, &dry_run_args(Provider::Emby))
            .await
            .expect("emby dry run should short-circuit");
    }

    #[tokio::test]
    async fn plex_scan_skips_missing_server_without_contacting_old_address() {
        let server = MockServer::start_async().await;
        let plex_page = mock_plex_scan_page(&server).await;
        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;
        sqlx::query(r#"UPDATE "PlexMediaSource" SET "MissingSince" = '2026-01-02T03:04:05Z'"#)
            .execute(&pool)
            .await
            .unwrap();
        run_scanner(&pool, &plex_scan_args()).await.unwrap();
        plex_page.assert_calls_async(0).await;
        let preference: i64 =
            sqlx::query_scalar(r#"SELECT "ShouldSyncItems" FROM "PlexLibrary" WHERE "Id" = 5"#)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(preference, 1);
        assert_eq!(scripted_revision(&pool).await, None);
    }

    #[tokio::test]
    async fn plex_scan_reads_token_from_database_config() {
        let server = MockServer::start_async().await;
        let plex_page = mock_plex_scan_page(&server).await;

        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;

        std::env::set_var("PLEX_TOKEN", "env-token-should-not-be-used");

        run_scanner(&pool, &plex_scan_args())
            .await
            .expect("scan plex library");

        plex_page.assert_async().await;

        let library_key: Option<String> =
            sqlx::query_scalar(r#"SELECT "Key" FROM "PlexLibrary" WHERE "Id" = 5"#)
                .fetch_one(&pool)
                .await
                .expect("load plex library key");
        assert_eq!(library_key.as_deref(), Some("library-key"));

        let file_count: i64 = sqlx::query(r#"SELECT COUNT(*) AS "Count" FROM "MediaFile""#)
            .fetch_one(&pool)
            .await
            .expect("count media files")
            .get("Count");
        assert_eq!(file_count, 1);
        assert_eq!(scripted_revision(&pool).await, Some(1));
    }

    async fn released_plex_claim(pool: &SqlitePool) -> super::ManagedLibraryOperationClaim {
        use super::{
            ManagedLibraryOperationKind, ManagedLibraryOperationRepository, ManagedLibraryScanSpec,
            MediaSourceKind, SqliteManagedLibraryOperationRepository,
        };

        let args = plex_scan_args();
        let operations = SqliteManagedLibraryOperationRepository(pool.clone());
        let op = operations
            .enqueue_scan(
                ManagedLibraryOperationKind::ManualScan,
                args.library_id,
                ManagedLibraryScanSpec {
                    provider: MediaSourceKind::Plex,
                    show_id: None,
                    deep_scan: false,
                },
                false,
            )
            .await
            .unwrap()
            .unwrap();
        let claim = operations
            .claim_operation(op.id, ersatzrs_time::Utc::now())
            .await
            .unwrap()
            .unwrap();
        assert!(operations.complete_operation(&claim).await.unwrap());

        claim
    }

    #[tokio::test]
    async fn empty_plex_page_cannot_publish_after_lease_release() {
        let server = MockServer::start_async().await;
        let page = server
            .mock_async(|when, then| {
                when.method(GET).path("/library/sections/library-key/all");
                then.status(200)
                    .json_body(json!({"MediaContainer":{"totalSize":0,"Metadata":[]}}));
            })
            .await;
        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;
        let claim = released_plex_claim(&pool).await;
        let result = super::scan_claimed_library(&pool, &plex_scan_args(), &claim).await;
        page.assert_async().await;
        assert_eq!(scripted_revision(&pool).await, None);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn lease_loss_during_publication_rolls_back_the_scripted_revision() {
        let server = MockServer::start_async().await;
        let page = mock_plex_scan_page(&server).await;
        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;
        // A single configured server may still use the legacy credential.
        // Expire the lease after reconciliation but before the receipt commits.
        pool.execute(
            r#"UPDATE "ConfigElement" SET "Key"='plex.current_server_auth_token'
                WHERE "Key"='plex.server_auth_token.client-1';
            CREATE TRIGGER expire_scan AFTER INSERT ON "ScriptedLibraryRevision"
            BEGIN
                UPDATE "ManagedLibraryLease" SET "LeaseExpiresAt" = '2000-01-01 00:00:00'
                    WHERE "LibraryId" = NEW."LibraryId";
            END;"#,
        )
        .await
        .unwrap();
        let error = run_scanner(&pool, &plex_scan_args()).await.unwrap_err();
        page.assert_async().await;
        assert!(
            error
                .to_string()
                .contains("scan claim is no longer current"),
            "{error}"
        );
        assert_eq!(scripted_revision(&pool).await, None);
    }

    #[tokio::test]
    async fn plex_does_not_send_a_global_token_to_one_of_multiple_sources() {
        let server = MockServer::start_async().await;
        let page = server
            .mock_async(|when, then| {
                when.method(GET);
                then.status(200)
                    .json_body(json!({"MediaContainer":{"totalSize":0,"Metadata":[]}}));
            })
            .await;
        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;
        pool.execute(
            r#"INSERT INTO "MediaSource" ("Id") VALUES (11);
            INSERT INTO "PlexMediaSource" ("Id","ClientIdentifier") VALUES (11,'client-2');
            UPDATE "ConfigElement" SET "Key"='plex.current_server_auth_token'
                WHERE "Key"='plex.server_auth_token.client-1';"#,
        )
        .await
        .unwrap();
        let result = run_scanner(&pool, &plex_scan_args()).await;
        page.assert_calls_async(0).await;
        assert!(result.is_err());
        assert_eq!(scripted_revision(&pool).await, None);
    }

    #[tokio::test]
    async fn released_plex_claim_cannot_write_media_or_advance_scripted_revision() {
        use super::scan_claimed_library;
        let server = MockServer::start_async().await;
        let page = mock_plex_scan_page(&server).await;
        let pool = test_db().await;
        seed_plex_scan_db(&pool, &server.base_url()).await;
        let args = plex_scan_args();
        let claim = released_plex_claim(&pool).await;

        let error = scan_claimed_library(&pool, &args, &claim)
            .await
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("scan claim is no longer current"),
            "{error}"
        );
        page.assert_async().await;
        let files: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "MediaFile""#)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(files, 0);
        assert_eq!(scripted_revision(&pool).await, None);
    }

    #[tokio::test]
    async fn jellyfin_and_emby_scan_configured_library_with_scoped_credentials() {
        for (provider, name, auth, value) in [
            (
                Provider::Jellyfin,
                "Jellyfin",
                "Authorization",
                r#"MediaBrowser Token="fixture-key""#,
            ),
            (Provider::Emby, "Emby", "X-Emby-Token", "fixture-key"),
        ] {
            let server = MockServer::start_async().await;
            let movies = server
                .mock_async(|when, then| {
                    when.method(GET)
                        .path("/Items")
                        .query_param("parentId", "movie-library")
                        .query_param("includeItemTypes", "Movie")
                        .header(auth, value);
                    then.status(200)
                        .json_body(json!({"Items": [], "TotalRecordCount": 0}));
                })
                .await;
            let pool = test_db().await;
            pool.execute(
                r#"INSERT INTO "MediaSource" ("Id") VALUES (10);
                INSERT INTO "Library" ("Id","Name","MediaKind","MediaSourceId")
                    VALUES (5,'Movies',1,10);"#,
            )
            .await
            .unwrap();
            let (seed, connection) = match provider {
                Provider::Jellyfin => (
                    r#"INSERT INTO "JellyfinMediaSource" ("Id","ServerName") VALUES (10,'Test');
                       INSERT INTO "JellyfinLibrary" ("Id","ItemId","ShouldSyncItems")
                           VALUES (5,'movie-library',1);"#,
                    r#"INSERT INTO "JellyfinConnection" ("Address","JellyfinMediaSourceId") VALUES (?,10)"#,
                ),
                Provider::Emby => (
                    r#"INSERT INTO "EmbyMediaSource" ("Id","ServerName") VALUES (10,'Test');
                       INSERT INTO "EmbyLibrary" ("Id","ItemId","ShouldSyncItems")
                           VALUES (5,'movie-library',1);"#,
                    r#"INSERT INTO "EmbyConnection" ("Address","EmbyMediaSourceId") VALUES (?,10)"#,
                ),
                _ => unreachable!(),
            };
            pool.execute(seed).await.unwrap();
            sqlx::query(connection)
                .bind(server.base_url())
                .execute(&pool)
                .await
                .unwrap();
            sqlx::query(r#"INSERT INTO "ConfigElement" ("Key","Value") VALUES (?, 'fixture-key'), (?, 'wrong-global')"#)
                .bind(format!("{}.api_key.{}", name.to_lowercase(), server.base_url()))
                .bind(format!("{}.current_server_api_key", name.to_lowercase()))
                .execute(&pool).await.unwrap();

            if matches!(provider, Provider::Jellyfin) {
                pool.execute(r#"INSERT INTO "ConfigElement" ("Key","Value")
                    VALUES ('jellyfin.current_authorization_header','MediaBrowser Token="wrong-global"')"#)
                    .await.unwrap();
            }
            let args = Args {
                provider,
                library_id: 5,
                dry_run: false,
                deep_scan: true,
                ffprobe_path: None,
            };
            run_scanner(&pool, &args).await.unwrap();
            movies.assert_async().await;
            assert_eq!(scripted_revision(&pool).await, Some(1));
        }
    }

    async fn scripted_revision(pool: &SqlitePool) -> Option<i64> {
        sqlx::query_scalar(
            r#"SELECT "Revision" FROM "ScriptedLibraryRevision" WHERE "LibraryId" = 5"#,
        )
        .fetch_optional(pool)
        .await
        .unwrap()
    }
}
