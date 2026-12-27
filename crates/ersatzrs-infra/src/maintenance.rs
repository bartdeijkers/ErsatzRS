use std::{future::Future, sync::Arc};

use ersatzrs_core::hls::HlsSessionRegistry;
use ersatzrs_core::locking::{EntityLocker, PlayoutLockGuard};
use ersatzrs_core::maintenance::{
    scanner_library_refresh_interval, MaintenanceLoop, ScheduledLibraryScanRequester,
    ScheduledScanRequestOutcome, ARTWORK_CLEANUP_INTERVAL, CACHE_CLEANUP_INTERVAL,
    PLAYOUT_BUILD_INTERVAL, PROVIDER_POLL_INTERVAL, SEARCH_INDEX_REBUILD_INTERVAL,
    SUBTITLE_CLEANUP_INTERVAL,
};
use ersatzrs_core::repositories::{PlayoutRepository, RepositoryError};
use ersatzrs_core::scheduling::{
    audit_classic_refresh_checkpoint, audit_classic_runtime_state,
    classic_playlist_continuation_is_complete, PlayoutBuildMode, PlayoutBuildRequest,
    SchedulingError, SchedulingReferenceData, SchedulingRequest, SchedulingResult,
};
use ersatzrs_domain::{
    ChannelPlayoutMode, EntityId, PlayoutBuildStatus, PlayoutScheduleKind, StreamingEngine,
};
use ersatzrs_time::{DateTime, Duration, NaiveTime, TimeZone, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use sqlx::{Pool, Row};
use thiserror::Error;
use tracing::{debug, error, warn};

use crate::cache_cleanup::{
    clean_caches, CacheCleanupConfig, CacheCleanupError, CacheCleanupReport,
};
use crate::db::{DatabaseSchemaStatus, Db};
use crate::health::{run_and_persist_health_checks, PersistedHealthCheckRun};
use crate::repositories::common::{decode_datetime, decode_enum_column, encode_datetime};
use crate::repositories::{SqlitePlayoutRepository, SqliteSchedulingContentRepository};

mod external_json;
mod handover;
mod jukebox_replan;
mod publication;

const CONFIG_KEY_LIBRARY_REFRESH_INTERVAL: &str = "scanner.library_refresh_interval";
const CONFIG_KEY_PLAYOUT_DAYS_TO_BUILD: &str = "playout.days_to_build";
const LOOP_RUN_PREFIX: &str = "maintenance.loop.";
/// `ConfigElement` key holding the latest provider connectivity poll results.
pub const PROVIDER_CONNECTIVITY_KEY: &str = "maintenance.provider_connectivity";
const LIBRARY_DISPATCH_KEY: &str = "maintenance.library_refresh.last_dispatch";
const LIBRARY_DISPATCHED_IDS_KEY: &str = "maintenance.library_refresh.dispatched_ids";
const SEARCH_INDEX_DISPATCH_KEY: &str = "maintenance.search_index.last_dispatch";
const SEARCH_INDEX_COUNT_KEY: &str = "maintenance.search_index.dispatched_media_items";
const DEFAULT_PLAYOUT_DAYS_TO_BUILD: i64 = 2;
const DAILY_REBUILD_TOLERANCE: Duration = Duration::minutes(5);
const PLAYOUT_PUBLICATION_OPERATION: &str = "playout session publication";

/// One complete scheduler pass summary.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MaintenancePassReport {
    /// Playouts successfully built.
    pub playouts_built: usize,
    /// Playouts skipped because their `EntityLocker` lock is currently held
    /// by another in-process worker.
    pub playouts_skipped_locked: usize,
    /// Playouts whose build failed.
    pub playouts_failed: usize,
    /// Playouts queued for `PlayoutBuildMode::Reset` because their
    /// `DailyRebuildTime` is within the tolerance window.
    pub playouts_reset: usize,
    /// Due libraries accepted by the shared application scan queue.
    pub libraries_dispatched: usize,
    /// Due libraries rejected by application validation or an unavailable
    /// worker. The detailed reason is logged.
    pub libraries_failed: usize,
    /// Provider endpoints polled.
    pub providers_polled: usize,
    /// Provider endpoints that responded with a reachable status.
    pub providers_reachable: usize,
    /// Orphan actor/artwork database cleanup result.
    pub artwork_cleanup: crate::artwork_cleanup::OrphanedArtworkCleanupReport,
    /// Ownerless subtitle and invalid sidecar rows removed.
    pub subtitles_deleted: u64,
    /// Cache cleanup result.
    pub cache_cleanup: CacheCleanupReport,
    /// Whether a search-index rebuild was dispatched.
    pub search_index_dispatched: bool,
    /// Bitmask of loops that actually ran during this pass.
    pub loops_ran: MaintenanceLoopFlags,
    /// Health warning/error counts after the automatic run.
    pub health_summary: Option<ersatzrs_core::health::HealthCheckSummary>,
}

/// Set of loops that executed during a [`run_maintenance_once`] pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MaintenanceLoopFlags(u8);

impl MaintenanceLoopFlags {
    const PLAYOUT: u8 = 1 << 0;
    const LIBRARY_REFRESH: u8 = 1 << 1;
    const PROVIDER_POLL: u8 = 1 << 2;
    const CACHE_CLEANUP: u8 = 1 << 3;
    const SEARCH_INDEX: u8 = 1 << 4;
    const ARTWORK_CLEANUP: u8 = 1 << 5;
    const SUBTITLE_CLEANUP: u8 = 1 << 6;

    fn set(&mut self, mask: u8) {
        self.0 |= mask;
    }

    fn contains(self, mask: u8) -> bool {
        self.0 & mask == mask
    }

    /// Whether the playout build loop ran.
    #[must_use]
    pub fn playout(self) -> bool {
        self.contains(Self::PLAYOUT)
    }

    /// Whether the library refresh dispatcher ran.
    #[must_use]
    pub fn library_refresh(self) -> bool {
        self.contains(Self::LIBRARY_REFRESH)
    }

    /// Whether the provider connectivity poll ran.
    #[must_use]
    pub fn provider_poll(self) -> bool {
        self.contains(Self::PROVIDER_POLL)
    }

    /// Whether the cache cleanup ran.
    #[must_use]
    pub fn cache_cleanup(self) -> bool {
        self.contains(Self::CACHE_CLEANUP)
    }

    /// Whether orphan actor/artwork database cleanup ran.
    #[must_use]
    pub fn artwork_cleanup(self) -> bool {
        self.contains(Self::ARTWORK_CLEANUP)
    }

    /// Whether subtitle database cleanup ran.
    #[must_use]
    pub fn subtitle_cleanup(self) -> bool {
        self.contains(Self::SUBTITLE_CLEANUP)
    }

    /// Whether the search-index dispatcher ran.
    #[must_use]
    pub fn search_index(self) -> bool {
        self.contains(Self::SEARCH_INDEX)
    }
}

/// Errors raised by maintenance dispatch.
#[derive(Debug, Error)]
pub enum MaintenanceError {
    /// SQL query failed.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// Repository operation failed.
    #[error(transparent)]
    Repository(#[from] RepositoryError),
    /// A playout scheduling engine failed.
    #[error(transparent)]
    Scheduling(#[from] SchedulingError),
    /// Cache cleanup failed.
    #[error(transparent)]
    Cache(#[from] CacheCleanupError),
    /// Artwork cache pruning or restoration failed.
    #[error(transparent)]
    ArtworkCache(#[from] crate::artwork_cache_maintenance::ArtworkCacheError),
    /// Health check persistence failed.
    #[error(transparent)]
    Health(#[from] ersatzrs_core::health::HealthCheckError),
    /// HTTP client setup failed.
    #[error(transparent)]
    Http(#[from] reqwest::Error),
    /// The owned scheduling worker failed before producing a result.
    #[error("playout build worker failed: {0}")]
    BuildWorker(#[from] tokio::task::JoinError),
}

impl MaintenanceError {
    fn is_jukebox_cooldown_conflict(&self) -> bool {
        matches!(self, Self::Repository(RepositoryError::Conflict(reason))
            if reason == crate::repositories::jukebox::preservation::COOLDOWN_CHANGED)
    }
}

/// Owner-supplied cancellation signal shared with the synchronous build worker.
pub type PlayoutBuildCancellation = Arc<dyn Fn() -> bool + Send + Sync>;

/// Shared playback owners and cancellation for one scheduling operation.
#[derive(Clone, Copy, Default)]
pub struct PlayoutExecution<'a> {
    pub scripted_teletext: Option<&'a Arc<dyn ersatzrs_core::scheduling::ScriptedTeletextControl>>,
    pub hls_sessions: Option<&'a dyn HlsSessionRegistry>,
    pub next: Option<&'a Arc<crate::next_engine::host::NextHost>>,
    pub cancelled: Option<&'a PlayoutBuildCancellation>,
}

/// Result alias for maintenance operations.
pub type Result<T> = std::result::Result<T, MaintenanceError>;

/// Run all scheduler-owned maintenance tasks once, gating each loop on its own
/// cadence stored in `ConfigElement`.
///
/// # Errors
///
/// Returns the first operational error after independent tasks have run. Failed
/// tasks keep their previous cadence timestamp and are retried on the next pass.
/// Cancellation stops the pass before another task starts. Individual playout
/// build failures are recorded in `PlayoutBuildStatus` and counted in the
/// returned report.
pub async fn run_maintenance_once(
    pool: Pool<Db>,
    cache_config: &CacheCleanupConfig,
    library_scans: Option<&dyn ScheduledLibraryScanRequester>,
    locker: &EntityLocker,
    schema_status: DatabaseSchemaStatus,
    hls_sessions: Option<Arc<dyn HlsSessionRegistry>>,
) -> Result<MaintenancePassReport> {
    run_maintenance_once_cancellable(
        pool,
        cache_config,
        library_scans,
        locker,
        schema_status,
        hls_sessions,
        MaintenanceExecution::default(),
    )
    .await
}

/// Shared services and cancellation for one maintenance pass.
#[derive(Default)]
pub struct MaintenanceExecution<'a> {
    pub scripted_teletext: Option<&'a Arc<dyn ersatzrs_core::scheduling::ScriptedTeletextControl>>,
    pub next: Option<&'a Arc<crate::next_engine::host::NextHost>>,
    pub cancelled: Option<&'a PlayoutBuildCancellation>,
    pub health: Option<&'a crate::health::HealthCheckCoordinator>,
    pub artwork: Option<&'a crate::artwork_cache_maintenance::ArtworkCacheMaintenance>,
}

/// Cancellation-aware variant of [`run_maintenance_once`].
///
/// # Errors
/// Returns the same errors as the ordinary entry point, including cancellation.
pub async fn run_maintenance_once_cancellable(
    pool: Pool<Db>,
    cache_config: &CacheCleanupConfig,
    library_scans: Option<&dyn ScheduledLibraryScanRequester>,
    locker: &EntityLocker,
    schema_status: DatabaseSchemaStatus,
    hls_sessions: Option<Arc<dyn HlsSessionRegistry>>,
    execution: MaintenanceExecution<'_>,
) -> Result<MaintenancePassReport> {
    let MaintenanceExecution {
        scripted_teletext,
        next,
        cancelled,
        health,
        artwork,
    } = execution;
    let now = Utc::now();
    let mut report = MaintenancePassReport::default();
    let mut tasks = MaintenanceTasks {
        cancelled,
        first_error: None,
    };

    tasks
        .run("playout", async {
            if loop_due(&pool, "playout", PLAYOUT_BUILD_INTERVAL, now).await? {
                let playout_report = Box::pin(build_due_playouts(
                    &pool,
                    locker,
                    now,
                    PlayoutExecution {
                        scripted_teletext,
                        hls_sessions: hls_sessions.as_deref(),
                        next,
                        cancelled,
                    },
                ))
                .await?;
                report.playouts_built = playout_report.built;
                report.playouts_skipped_locked = playout_report.skipped_locked;
                report.playouts_failed = playout_report.failed;
                report.playouts_reset = playout_report.reset_queued;
                record_loop_run(&pool, "playout", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::PLAYOUT);
            }
            Ok(())
        })
        .await?;

    tasks
        .run("library_refresh", async {
            let library_refresh_interval = load_library_refresh_interval(&pool).await?;
            if loop_due(&pool, "library_refresh", library_refresh_interval, now).await? {
                let library_report = dispatch_due_library_refreshes(
                    &pool,
                    library_refresh_interval,
                    library_scans,
                    now,
                )
                .await?;
                report.libraries_dispatched = library_report.completed;
                report.libraries_failed = library_report.failed;
                record_loop_run(&pool, "library_refresh", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::LIBRARY_REFRESH);
            }
            Ok(())
        })
        .await?;

    tasks
        .run("provider_poll", async {
            if loop_due(&pool, "provider_poll", PROVIDER_POLL_INTERVAL, now).await? {
                let provider_report = poll_provider_connectivity(&pool).await?;
                report.providers_polled = provider_report.polled;
                report.providers_reachable = provider_report.reachable;
                record_loop_run(&pool, "provider_poll", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::PROVIDER_POLL);
            }
            Ok(())
        })
        .await?;

    run_cleanup_loops(&pool, cache_config, now, artwork, &mut report, &mut tasks).await?;
    tasks
        .run(
            "health",
            run_automatic_health(pool.clone(), schema_status, health, &mut report),
        )
        .await?;
    match tasks.first_error {
        Some(error) => Err(error),
        None => Ok(report),
    }
}

// A failure in one sequential maintenance task must not starve unrelated work.
// Keep the first failure for the caller; cancellation remains an immediate exit.
struct MaintenanceTasks<'a> {
    cancelled: Option<&'a PlayoutBuildCancellation>,
    first_error: Option<MaintenanceError>,
}

impl MaintenanceTasks<'_> {
    async fn run(
        &mut self,
        name: &'static str,
        work: impl Future<Output = Result<()>>,
    ) -> Result<()> {
        self.check_cancelled()?;
        let result = work.await;
        self.check_cancelled()?;
        match result {
            Err(error @ MaintenanceError::Scheduling(SchedulingError::Cancelled)) => {
                return Err(error)
            }
            Err(error) => {
                error!(task = name, %error, "scheduler maintenance task failed");
                self.first_error.get_or_insert(error);
            }
            Ok(()) => {}
        }
        Ok(())
    }

    fn check_cancelled(&self) -> Result<()> {
        if self.cancelled.is_some_and(|check| check()) {
            return Err(SchedulingError::Cancelled.into());
        }
        Ok(())
    }
}

async fn run_cleanup_loops(
    pool: &Pool<Db>,
    cache_config: &CacheCleanupConfig,
    now: DateTime<Utc>,
    artwork: Option<&crate::artwork_cache_maintenance::ArtworkCacheMaintenance>,
    report: &mut MaintenancePassReport,
    tasks: &mut MaintenanceTasks<'_>,
) -> Result<()> {
    tasks
        .run("subtitle_cleanup", async {
            if loop_due(pool, "subtitle_cleanup", SUBTITLE_CLEANUP_INTERVAL, now).await? {
                report.subtitles_deleted =
                    crate::subtitle_cleanup::clean_orphaned_subtitles(pool, 100_000).await?;
                record_loop_run(pool, "subtitle_cleanup", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::SUBTITLE_CLEANUP);
            }
            Ok(())
        })
        .await?;

    tasks
        .run("artwork_cleanup", async {
            if loop_due(pool, "artwork_cleanup", ARTWORK_CLEANUP_INTERVAL, now).await? {
                report.artwork_cleanup = if let Some(artwork) = artwork {
                    artwork.run(100_000).await?.database
                } else {
                    crate::artwork_cleanup::clean_orphaned_artwork(pool, 100_000).await?
                };
                record_loop_run(pool, "artwork_cleanup", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::ARTWORK_CLEANUP);
            }
            Ok(())
        })
        .await?;

    tasks
        .run("cache_cleanup", async {
            if loop_due(pool, "cache_cleanup", CACHE_CLEANUP_INTERVAL, now).await? {
                crate::subtitle_cache_nul::repair_once(
                    pool,
                    &crate::file_system_layout::subtitle_cache_folder(),
                )
                .await?;
                report.cache_cleanup =
                    clean_caches(cache_config, &channel_guide_keepers(pool).await?).await?;
                record_loop_run(pool, "cache_cleanup", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::CACHE_CLEANUP);
            }
            Ok(())
        })
        .await?;

    tasks
        .run("search_index", async {
            if loop_due(pool, "search_index", SEARCH_INDEX_REBUILD_INTERVAL, now).await? {
                report.search_index_dispatched = dispatch_search_index_rebuild(pool, now).await?;
                record_loop_run(pool, "search_index", now).await?;
                report.loops_ran.set(MaintenanceLoopFlags::SEARCH_INDEX);
            }
            Ok(())
        })
        .await?;

    Ok(())
}

async fn run_automatic_health(
    pool: Pool<Db>,
    schema_status: DatabaseSchemaStatus,
    health: Option<&crate::health::HealthCheckCoordinator>,
    report: &mut MaintenancePassReport,
) -> Result<()> {
    if let Some(health) = health {
        match health.run(false).await {
            Ok(run) => report.health_summary = Some(run.summary),
            Err(error) => warn!(%error, "automatic health run did not complete"),
        }
        return Ok(());
    }

    let ffmpeg_check_config = ersatzrs_ffmpeg::FfmpegRuntimeCheckConfig::with_paths(
        ersatzrs_ffmpeg::ffmpeg_path(),
        ersatzrs_ffmpeg::ffprobe_path(),
    );
    match ersatzrs_ffmpeg::check_ffmpeg_runtime_with_config(&ffmpeg_check_config).await {
        Ok(runtime) => {
            let health = run_and_persist_health_checks(pool, runtime, schema_status).await?;
            report.health_summary = Some(health.summary);
        }
        Err(error) => {
            warn!(%error, "skipping automatic health run because FFmpeg runtime probing failed");
        }
    }

    Ok(())
}

/// Load the last successful loop timestamp from `ConfigElement`.
///
/// # Errors
///
/// Returns an error when the config read fails.
pub async fn load_loop_last_run(pool: &Pool<Db>, loop_name: &str) -> Result<Option<DateTime<Utc>>> {
    let key = loop_run_key(loop_name);
    let value = sqlx::query_scalar::<_, Option<String>>(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#,
    )
    .bind(key)
    .fetch_optional(pool)
    .await?
    .flatten();

    Ok(value.and_then(|value| decode_datetime("maintenance loop last_run", &value).ok()))
}

/// Load the configured library refresh interval.
///
/// # Errors
///
/// Returns an error when the config read fails.
pub async fn load_library_refresh_interval(pool: &Pool<Db>) -> Result<Duration> {
    let value = sqlx::query_scalar::<_, Option<String>>(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#,
    )
    .bind(CONFIG_KEY_LIBRARY_REFRESH_INTERVAL)
    .fetch_optional(pool)
    .await?
    .flatten();
    Ok(scanner_library_refresh_interval(value.as_deref()))
}

/// Persist an externally produced health run summary for tests and callers that
/// already probed `FFmpeg`.
///
/// # Errors
///
/// Returns an error when health checks or persistence fail.
pub async fn run_health_once(
    pool: Pool<Db>,
    runtime: ersatzrs_ffmpeg::version::FfmpegRuntimeReport,
    schema_status: DatabaseSchemaStatus,
) -> Result<PersistedHealthCheckRun> {
    Ok(run_and_persist_health_checks(pool, runtime, schema_status).await?)
}

/// Run one externally requested playout build through the scheduler-owned
/// build path.
///
/// This maps ErsatzTV's `WorkerService.cs` handling of `BuildPlayout` onto the
/// ErsatzRS scheduler loop: callers send a request over an in-process channel,
/// but the scheduler remains the only playout builder and reuses the same
/// `EntityLocker` as the periodic maintenance pass.
///
/// Returns `Ok(true)` when the build ran, `Ok(false)` when the playout lock was
/// already held, and `Err` when loading, building, or persistence failed.
///
/// # Errors
///
/// Returns an error when playout loading, scheduling reference-data loading,
/// build generation, result persistence, or failure-status persistence fails.
pub async fn run_requested_playout_build(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    request: PlayoutBuildRequest,
    now: DateTime<Utc>,
    hls_sessions: Option<&dyn HlsSessionRegistry>,
) -> Result<bool> {
    run_requested_playout_build_cancellable(pool, locker, request, now, hls_sessions, None).await
}

/// Cancellation-aware variant of [`run_requested_playout_build`].
///
/// # Errors
/// Returns the same errors as the ordinary entry point, including cancellation.
pub async fn run_requested_playout_build_cancellable(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    request: PlayoutBuildRequest,
    now: DateTime<Utc>,
    hls_sessions: Option<&dyn HlsSessionRegistry>,
    cancelled: Option<&PlayoutBuildCancellation>,
) -> Result<bool> {
    run_requested_playout_build_with_execution(
        pool,
        locker,
        request,
        now,
        PlayoutExecution {
            hls_sessions,
            cancelled,
            next: None,
            scripted_teletext: None,
        },
    )
    .await
}

/// Build using the host's shared Next publishers as well as native sessions.
///
/// # Errors
/// Returns loading, scheduling, preparation, publication or status errors.
pub async fn run_requested_playout_build_with_execution(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    request: PlayoutBuildRequest,
    now: DateTime<Utc>,
    execution: PlayoutExecution<'_>,
) -> Result<bool> {
    let started = std::time::Instant::now();
    let Some(mut guard) = PlayoutLockGuard::try_acquire(locker, request.playout_id) else {
        return Ok(false);
    };

    let refresh_generation = if matches!(
        request.mode,
        PlayoutBuildMode::Refresh | PlayoutBuildMode::Reset
    ) {
        crate::scan_refresh::mark_refresh_building(pool, request.playout_id).await?
    } else {
        None
    };

    match Box::pin(build_playout(
        pool, request, now, execution, started, &mut guard,
    ))
    .await
    {
        Ok(()) => {
            if let Some(generation) = refresh_generation {
                crate::scan_refresh::complete_refresh(pool, request.playout_id, generation).await?;
            }
            Ok(true)
        }
        Err(error) => {
            let message = error.to_string();
            if let Some(generation) = refresh_generation {
                settle_failed_refresh(pool, request.playout_id, generation, &error).await?;
            }
            let repository = SqlitePlayoutRepository(pool.clone());
            repository
                .upsert_build_status(&PlayoutBuildStatus {
                    playout_id: request.playout_id,
                    last_build: now,
                    success: false,
                    message: Some(message),
                })
                .await?;
            Err(error)
        }
    }
}

async fn settle_failed_refresh(
    pool: &Pool<Db>,
    playout_id: i64,
    generation: i64,
    error: &MaintenanceError,
) -> Result<()> {
    if error.is_jukebox_cooldown_conflict() {
        crate::scan_refresh::defer_refresh_with_diagnostic(
            pool,
            playout_id,
            generation,
            Utc::now(),
            crate::repositories::jukebox::preservation::COOLDOWN_CHANGED,
        )
        .await?;
    } else if matches!(
        error,
        MaintenanceError::Repository(RepositoryError::Unavailable {
            operation: crate::scripted_dependencies::PUBLICATION_OPERATION,
            ..
        })
    ) {
        crate::scan_refresh::defer_refresh(pool, playout_id, generation, Utc::now()).await?;
    } else if matches!(
        error,
        MaintenanceError::Repository(RepositoryError::Unavailable {
            operation: SqlitePlayoutRepository::PRESERVATION_PUBLICATION_OPERATION,
            ..
        })
    ) {
        crate::scan_refresh::defer_boundary_refresh(pool, playout_id, generation, Utc::now())
            .await?;
    } else if matches!(
        error,
        MaintenanceError::Repository(RepositoryError::Unavailable {
            operation: PLAYOUT_PUBLICATION_OPERATION,
            ..
        }) | MaintenanceError::Scheduling(SchedulingError::Cancelled)
    ) {
        crate::scan_refresh::defer_session_publication(pool, playout_id, generation, Utc::now())
            .await?;
    } else {
        crate::scan_refresh::fail_refresh(pool, playout_id, generation, &error.to_string()).await?;
    }
    Ok(())
}

/// Repair Classic playouts whose persisted enumerator state cannot safely continue.
///
/// The audit is intentionally run before the normal cadence gate so an upgraded
/// installation does not keep serving a corrupted future horizon until the next
/// periodic build.
///
/// # Errors
///
/// Returns an error when state auditing or failure-status persistence fails.
/// Individual Refresh failures are recorded and do not prevent the scheduler
/// from repairing other playouts or starting its normal cadence.
pub async fn repair_invalid_classic_playouts(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    now: DateTime<Utc>,
    hls_sessions: Option<&dyn HlsSessionRegistry>,
) -> Result<u32> {
    repair_invalid_classic_playouts_with_execution(
        pool,
        locker,
        now,
        PlayoutExecution {
            hls_sessions,
            ..Default::default()
        },
    )
    .await
}

/// Repair invalid state with the same playback owners as normal builds.
///
/// # Errors
/// Returns auditing or failure-status errors; individual repairs retain their
/// ordinary error reporting and do not abort unrelated repairs.
pub async fn repair_invalid_classic_playouts_with_execution(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    now: DateTime<Utc>,
    execution: PlayoutExecution<'_>,
) -> Result<u32> {
    let rows = sqlx::query(
        r#"SELECT "p"."Id", "p"."ScheduleKind"
           FROM "Playout" AS "p"
           WHERE EXISTS (
                 SELECT 1 FROM "PlayoutItem" AS "pi" WHERE "pi"."PlayoutId" = "p"."Id"
             )
           ORDER BY "p"."Id""#,
    )
    .fetch_all(pool)
    .await?;
    let mut playout_ids = Vec::new();
    for row in rows {
        if matches!(
            decode_enum_column::<PlayoutScheduleKind>(
                "playout schedule_kind",
                &row,
                "ScheduleKind"
            ),
            Ok(PlayoutScheduleKind::Classic)
        ) {
            playout_ids.push(row.try_get("Id")?);
        }
    }

    let mut repaired = 0u32;
    for playout_id in playout_ids {
        let repository = SqlitePlayoutRepository(pool.clone());
        let playout = repository.get_with_anchor(playout_id).await?;
        let max_playout_offset = load_max_mirror_playout_offset(pool, playout.channel_id).await?;
        let reference_data = SqliteSchedulingContentRepository::new(pool.clone())
            .classic_reference_data(playout_id, now, max_playout_offset)
            .await?;
        let runtime_complete =
            classic_runtime_state_is_complete(pool, playout_id, &reference_data).await?;
        let refresh_audit = audit_classic_refresh_checkpoint(&reference_data, playout_id, now);
        if runtime_complete && refresh_audit.is_complete() {
            continue;
        }

        if let Some(diagnostic) = refresh_audit.diagnostic {
            warn!(playout_id, %diagnostic, "refusing unsafe Classic startup repair");
            repository
                .upsert_build_status(&PlayoutBuildStatus {
                    playout_id,
                    last_build: now,
                    success: false,
                    message: Some(diagnostic),
                })
                .await?;
            continue;
        }

        let Some(mut guard) = PlayoutLockGuard::try_acquire(locker, playout_id) else {
            debug!(
                playout_id,
                "Classic runtime-state repair skipped because playout is locked"
            );
            continue;
        };
        warn!(
            playout_id,
            "repairing inconsistent Classic runtime state with Refresh"
        );
        if let Err(error) = build_playout(
            pool,
            PlayoutBuildRequest::new(playout_id, PlayoutBuildMode::Refresh),
            now,
            execution,
            std::time::Instant::now(),
            &mut guard,
        )
        .await
        {
            warn!(playout_id, %error, "Classic runtime-state repair failed");
            repository
                .upsert_build_status(&PlayoutBuildStatus {
                    playout_id,
                    last_build: now,
                    success: false,
                    message: Some(error.to_string()),
                })
                .await?;
            continue;
        }
        repaired = repaired.saturating_add(1);
    }
    Ok(repaired)
}

async fn loop_due(
    pool: &Pool<Db>,
    loop_name: &'static str,
    interval: Duration,
    now: DateTime<Utc>,
) -> Result<bool> {
    let last_run = load_loop_last_run(pool, loop_name).await?;
    let definition = MaintenanceLoop {
        name: loop_name,
        interval,
    };
    Ok(definition.is_due(last_run, now))
}

async fn build_due_playouts(
    pool: &Pool<Db>,
    locker: &EntityLocker,
    now: DateTime<Utc>,
    execution: PlayoutExecution<'_>,
) -> Result<PlayoutBuildReport> {
    let cutoff = encode_datetime(now - PLAYOUT_BUILD_INTERVAL);
    let rows = sqlx::query(
        r#"SELECT "p"."Id", "p"."DailyRebuildTime", "c"."Number"
           FROM "Playout" AS "p"
           JOIN "Channel" AS "c" ON "c"."Id" = "p"."ChannelId"
           LEFT JOIN "PlayoutBuildStatus" AS "pbs" ON "pbs"."PlayoutId" = "p"."Id"
           WHERE "p"."ScheduleKind" <> 0
             AND ("pbs"."LastBuild" IS NULL OR "pbs"."LastBuild" <= ?)"#,
    )
    .bind(cutoff)
    .fetch_all(pool)
    .await?;

    let mut due: Vec<DuePlayout> = rows
        .into_iter()
        .map(|row| {
            let number = row
                .try_get::<Option<String>, _>("Number")?
                .unwrap_or_default();
            Ok::<_, MaintenanceError>(DuePlayout {
                playout_id: row.try_get("Id")?,
                daily_rebuild_time: row.try_get::<Option<String>, _>("DailyRebuildTime")?,
                channel_number: number,
            })
        })
        .collect::<std::result::Result<_, _>>()?;
    due.sort_by(|a, b| compare_channel_numbers(&a.channel_number, &b.channel_number));

    let mut report = PlayoutBuildReport::default();
    for entry in due {
        if execution.cancelled.is_some_and(|check| check()) {
            return Err(SchedulingError::Cancelled.into());
        }
        // Mirror `EntityLocker.LockPlayout` from
        // `ErsatzTV.Infrastructure.Locking.EntityLocker`: skip silently when
        // another worker already owns this playout's lock.
        let Some(mut guard) = PlayoutLockGuard::try_acquire(locker, entry.playout_id) else {
            report.skipped_locked += 1;
            continue;
        };

        let mode = if daily_rebuild_due(entry.daily_rebuild_time.as_deref(), now) {
            report.reset_queued += 1;
            PlayoutBuildMode::Reset
        } else {
            PlayoutBuildMode::Continue
        };

        match build_playout(
            pool,
            PlayoutBuildRequest::new(entry.playout_id, mode),
            now,
            execution,
            std::time::Instant::now(),
            &mut guard,
        )
        .await
        {
            Ok(()) => report.built += 1,
            Err(error) => {
                report.failed += 1;
                warn!(playout_id = entry.playout_id, %error, "playout build failed");
                let repository = SqlitePlayoutRepository(pool.clone());
                repository
                    .upsert_build_status(&PlayoutBuildStatus {
                        playout_id: entry.playout_id,
                        last_build: now,
                        success: false,
                        message: Some(error.to_string()),
                    })
                    .await?;
            }
        }
    }

    Ok(report)
}

/// Surface scheduler warnings the way C# `PlayoutBuilder` logs them, so items
/// dropped from a collection stay visible instead of silently disappearing.
fn log_build_warnings(playout_id: EntityId, result: &SchedulingResult) {
    for warning in &result.warnings {
        warn!(playout_id, warning, "playout build warning");
    }
}

async fn generate_playout(
    pool: &Pool<Db>,
    request: SchedulingRequest,
    cancelled: Option<&PlayoutBuildCancellation>,
    scripted_teletext: Option<&Arc<dyn ersatzrs_core::scheduling::ScriptedTeletextControl>>,
) -> Result<SchedulingResult> {
    let worker_cancelled = cancelled.cloned();
    let builder = crate::scripted_scheduling::playout_builder_with_teletext(
        pool.clone(),
        tokio::runtime::Handle::current(),
        worker_cancelled.clone(),
        scripted_teletext.cloned(),
    );
    // Keep CPU-bound scheduling off the async executor so shutdown can set
    // the cancellation signal even on a single-thread runtime. Await ownership
    // of this worker before releasing the playout lock.
    let result = tokio::task::spawn_blocking(move || {
        builder.build_cancellable(request, &|| {
            worker_cancelled.as_ref().is_some_and(|check| check())
        })
    })
    .await??;
    if cancelled.is_some_and(|check| check()) {
        return Err(SchedulingError::Cancelled.into());
    }
    Ok(result)
}

async fn load_scheduling_reference_data(
    pool: &Pool<Db>,
    playout: &ersatzrs_domain::Playout,
    now: DateTime<Utc>,
    max_playout_offset: Duration,
) -> Result<SchedulingReferenceData> {
    let scheduling = SqliteSchedulingContentRepository::new(pool.clone());
    let mut reference = match playout.schedule_kind {
        PlayoutScheduleKind::Classic => {
            scheduling
                .classic_reference_data(playout.id, now, max_playout_offset)
                .await?
        }
        PlayoutScheduleKind::Block => {
            scheduling
                .block_reference_data(playout.id, now, 1, max_playout_offset)
                .await?
        }
        PlayoutScheduleKind::Sequential => {
            let schedule_file = playout.schedule_file.as_deref().unwrap_or_default();
            scheduling
                .yaml_reference_data(playout.id, schedule_file, max_playout_offset)
                .await?
        }
        PlayoutScheduleKind::Scripted => {
            let (definition_policies, definition_legacy_policy) = playout
                .schedule_file
                .as_deref()
                .and_then(ersatzrs_core::scheduling::ScriptedScheduleCommand::parse)
                .filter(|command| !command.is_python())
                .and_then(|command| std::fs::read_to_string(command.file).ok())
                .and_then(|script| {
                    ersatzrs_core::scheduling::ScriptedSchedulingEngine::smart_shuffle_policies_from_script(
                        &script,
                    )
                    .ok()
                })
                .unwrap_or_default();
            scheduling
                .scripted_reference_data(playout.id, definition_policies, definition_legacy_policy)
                .await?
        }
        PlayoutScheduleKind::ExternalJson => scheduling.configured_playout_options().await?,
        PlayoutScheduleKind::None => SchedulingReferenceData::default(),
    };
    reference.jukebox = Box::pin(crate::repositories::jukebox::rotation::load(
        pool,
        playout.channel_id,
        now,
        &reference,
        None,
    ))
    .await?
    .map(std::sync::Arc::new);
    reference.max_playout_offset = max_playout_offset;
    Ok(reference)
}

async fn build_candidate(
    pool: &Pool<Db>,
    request: SchedulingRequest,
    execution: PlayoutExecution<'_>,
    handover: Option<handover::Window>,
    started: std::time::Instant,
    publication_guard: ersatzrs_core::scheduling::PlayoutPublicationGuard,
) -> Result<SchedulingResult> {
    let now = request.start;
    let mode = request.mode;
    let waiting = request.reference_data.jukebox.clone();
    if let Some(mut revised) = Box::pin(jukebox_replan::before_reservation(
        pool, &request, execution, handover, started,
    ))
    .await?
    {
        revised.publication_guard = Some(publication_guard);
        return Ok(revised);
    }
    let candidate = generate_playout(
        pool,
        request,
        execution.cancelled,
        execution.scripted_teletext,
    )
    .await
    .and_then(|mut result| {
        result.publication_deadline = handover::build_deadline(handover, &result, now, started)?;
        Ok(result)
    });
    let mut result = match candidate {
        Ok(result) => result,
        Err(error) => {
            if let Some(rotation) = waiting.filter(|_| {
                mode == PlayoutBuildMode::Refresh
                    && !matches!(
                        error,
                        MaintenanceError::Scheduling(SchedulingError::Cancelled)
                    )
            }) {
                crate::repositories::jukebox::retry::after_scheduling_failure(
                    pool,
                    rotation.requests.iter().map(|request| request.id).collect(),
                    Some(publication_guard),
                    Utc::now(),
                )
                .await?;
            }
            return Err(error);
        }
    };
    result.publication_guard = Some(publication_guard);
    Ok(result)
}

async fn build_playout(
    pool: &Pool<Db>,
    mut build_request: PlayoutBuildRequest,
    now: DateTime<Utc>,
    execution: PlayoutExecution<'_>,
    started: std::time::Instant,
    guard: &mut PlayoutLockGuard,
) -> Result<()> {
    let playout_id = build_request.playout_id;
    if execution.cancelled.is_some_and(|check| check()) {
        return Err(SchedulingError::Cancelled.into());
    }
    let repository = SqlitePlayoutRepository(pool.clone());
    // Capture before reading scheduling inputs, including the absence of work.
    // The write transaction rejects changes that arrive while Lua/engines run.
    let publication_guard = crate::scan_refresh::publication_guard(pool, playout_id).await?;
    let mut playout = repository.get_with_anchor(playout_id).await?;
    let jukebox_floor = crate::repositories::jukebox::preservation::prepare_refresh(
        pool,
        playout.channel_id,
        now,
        &mut build_request,
    )
    .await?;
    build_request.validate_preservation(playout.schedule_kind)?;
    if playout.schedule_kind == PlayoutScheduleKind::None {
        return Ok(());
    }
    if playout.schedule_kind == PlayoutScheduleKind::ExternalJson
        && external_json::build(
            pool,
            &playout,
            external_json::Attempt {
                request: build_request,
                now,
                started,
            },
            execution.hls_sessions,
            execution.cancelled,
            guard,
        )
        .await?
    {
        return Ok(());
    }
    // Mirror ErsatzTV's `ResetPlayout(): playout.Seed = new Random().Next()`.
    // Without this, a Reset reshuffles from the same seed the playout has had
    // since creation, so every rebuild reproduces the identical schedule-item
    // and collection shuffle order forever.
    if build_request.mode == PlayoutBuildMode::Reset {
        playout.seed = ersatzrs_core::scheduling::next_playout_seed();
    }
    let finish = now + Duration::days(load_playout_days_to_build(pool).await?);

    let max_playout_offset = load_max_mirror_playout_offset(pool, playout.channel_id).await?;
    let mut reference_data =
        load_scheduling_reference_data(pool, &playout, now, max_playout_offset).await?;
    reference_data.preservation = build_request.preservation;
    let handover = handover::for_build(pool, build_request, &playout, execution, now).await?;
    reference_data.preservation_not_before =
        handover.map(|window| window.not_before).max(jukebox_floor);
    let channel_info = load_playout_channel_info(pool, playout.channel_id).await?;
    reference_data.channel_playout_mode = channel_info.playout_mode;

    build_request.mode = safe_classic_build_mode(
        pool,
        playout.id,
        playout.schedule_kind,
        build_request.mode,
        now,
        &reference_data,
    )
    .await?;

    let request = SchedulingRequest {
        playout: playout.clone(),
        start: now,
        finish,
        mode: build_request.mode,
        reference_data,
    };
    let result = build_candidate(
        pool,
        request,
        execution,
        handover,
        started,
        publication_guard,
    )
    .await?;
    let published_next = Box::pin(publication::publish_build(
        &repository,
        &result,
        &playout,
        max_playout_offset,
        execution,
        now,
        guard.hold_finalization(),
    ))
    .await?;
    // Native Continue reads appended rows directly and must not restart playback.
    // Next owns a published snapshot, including when only a mirror uses Next.
    // Permit snapshot readers without admitting another builder before this
    // attempt's acknowledgements, status and durable intent are settled.
    guard.allow_publication_reads();
    finish_built_playout(
        pool,
        &playout,
        build_request,
        now,
        &result,
        channel_info.playout_mode,
        publication::Notifications {
            sessions: execution.hls_sessions,
            published_next: &published_next,
        },
    )
    .await
}

async fn finish_built_playout(
    pool: &Pool<Db>,
    playout: &ersatzrs_domain::Playout,
    request: PlayoutBuildRequest,
    now: DateTime<Utc>,
    result: &SchedulingResult,
    playout_mode: ChannelPlayoutMode,
    notifications: publication::Notifications<'_>,
) -> Result<()> {
    let should_notify_segmenter = scheduling_result_has_persisted_changes(result)
        || (request.mode != PlayoutBuildMode::Continue
            && playout_mode == ChannelPlayoutMode::OnDemand);
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let deadline = result
        .publication_deadline
        .map_or(deadline, |seam| seam.min(deadline));
    notify_playout_channels(
        pool,
        playout.channel_id,
        !should_notify_segmenter
            || request.mode == PlayoutBuildMode::Continue
            || ((playout.schedule_kind == PlayoutScheduleKind::Scripted
                || request.preservation
                    == ersatzrs_core::scheduling::PlayoutPreservation::KeepCurrent)
                && result.retain_through.is_some_and(|boundary| boundary > now)),
        notifications.sessions,
        deadline,
        notifications.published_next,
    )
    .await?;
    SqlitePlayoutRepository(pool.clone())
        .upsert_build_status(&PlayoutBuildStatus {
            playout_id: playout.id,
            last_build: now,
            success: true,
            message: None,
        })
        .await?;
    Ok(())
}

fn publication_deadline(
    boundary: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    started: std::time::Instant,
) -> std::result::Result<Option<std::time::Instant>, SchedulingError> {
    boundary
        .filter(|boundary| *boundary > now)
        .map(|boundary| {
            (boundary - now)
                .to_std()
                .ok()
                .and_then(|remaining| started.checked_add(remaining))
                .ok_or_else(|| {
                    SchedulingError::InvalidRebuild(
                        "programme boundary exceeds the supported publication deadline".into(),
                    )
                })
        })
        .transpose()
}

async fn safe_classic_build_mode(
    pool: &Pool<Db>,
    playout_id: EntityId,
    schedule_kind: PlayoutScheduleKind,
    requested_mode: PlayoutBuildMode,
    now: DateTime<Utc>,
    reference_data: &SchedulingReferenceData,
) -> Result<PlayoutBuildMode> {
    if schedule_kind != PlayoutScheduleKind::Classic || reference_data.existing_items.is_empty() {
        return Ok(requested_mode);
    }

    if requested_mode == PlayoutBuildMode::Refresh {
        require_safe_classic_refresh(pool, playout_id, now, reference_data).await?;
        return Ok(requested_mode);
    }
    if requested_mode != PlayoutBuildMode::Continue
        || classic_runtime_state_is_complete(pool, playout_id, reference_data).await?
    {
        return Ok(requested_mode);
    }

    if reference_data.preservation == ersatzrs_core::scheduling::PlayoutPreservation::KeepCurrent {
        return Err(SchedulingError::InvalidRebuild(
            "Classic Continue refused because saved continuation state is incomplete. Choose an explicit preserving Refresh or Reset instead.".into(),
        ).into());
    }

    require_safe_classic_refresh(pool, playout_id, now, reference_data).await?;

    let audit = audit_classic_runtime_state(reference_data);
    warn!(
        playout_id,
        expected_anchors = audit.expected_anchor_count,
        actual_anchors = audit.actual_anchor_count,
        expected_fill_groups = audit.expected_fill_group_count,
        actual_fill_groups = audit.actual_fill_group_count,
        "promoting Classic Continue build to Refresh because runtime state is inconsistent"
    );
    Ok(PlayoutBuildMode::Refresh)
}

async fn require_safe_classic_refresh(
    pool: &Pool<Db>,
    playout_id: EntityId,
    now: DateTime<Utc>,
    reference_data: &SchedulingReferenceData,
) -> Result<()> {
    let audit = audit_classic_refresh_checkpoint(reference_data, playout_id, now);
    let Some(checkpoint_date) = audit.checkpoint_date else {
        return Err(
            SchedulingError::UnsafeClassicRefresh(audit.diagnostic.unwrap_or_else(|| {
                "Classic Refresh refused because no dated checkpoint is available".to_owned()
            }))
            .into(),
        );
    };
    if let Some(diagnostic) = audit.diagnostic {
        return Err(SchedulingError::UnsafeClassicRefresh(diagnostic).into());
    }

    let missing_child_states: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*)
           FROM "PlayoutProgramScheduleAnchor" AS "a"
           LEFT JOIN "CollectionEnumeratorState" AS "s"
             ON "s"."PlayoutProgramScheduleAnchorId" = "a"."Id"
           WHERE "a"."PlayoutId" = ?
             AND "a"."AnchorDate" = ?
             AND "s"."PlayoutProgramScheduleAnchorId" IS NULL"#,
    )
    .bind(playout_id)
    .bind(encode_datetime(checkpoint_date))
    .fetch_one(pool)
    .await?;
    if missing_child_states != 0 {
        return Err(SchedulingError::UnsafeClassicRefresh(
            "Classic Refresh refused: the selected dated checkpoint has missing enumerator state. Use Reset Playout once to create a complete checkpoint before retrying Refresh".to_owned(),
        )
        .into());
    }
    Ok(())
}

pub(crate) async fn classic_runtime_state_is_complete(
    pool: &Pool<Db>,
    playout_id: EntityId,
    reference_data: &SchedulingReferenceData,
) -> Result<bool> {
    let audit = audit_classic_runtime_state(reference_data);
    if !audit.is_complete() {
        return Ok(false);
    }

    {
        let context = sqlx::query_scalar::<_, Option<String>>(
            r#"SELECT "Context" FROM "PlayoutAnchor" WHERE "PlayoutId" = ?"#,
        )
        .bind(playout_id)
        .fetch_optional(pool)
        .await?
        .flatten();
        if !classic_playlist_continuation_is_complete(reference_data, context.as_deref()) {
            return Ok(false);
        }
    }

    let missing_child_states: i64 = sqlx::query_scalar(
        r#"SELECT
             (SELECT COUNT(*)
                FROM "PlayoutProgramScheduleAnchor" AS "a"
                LEFT JOIN "CollectionEnumeratorState" AS "s"
                  ON "s"."PlayoutProgramScheduleAnchorId" = "a"."Id"
               WHERE "a"."PlayoutId" = ?
                 AND "s"."PlayoutProgramScheduleAnchorId" IS NULL)
             +
             (SELECT COUNT(*)
                FROM "PlayoutScheduleItemFillGroupIndex" AS "i"
                LEFT JOIN "FillGroupEnumeratorState" AS "s"
                  ON "s"."PlayoutScheduleItemFillGroupIndexId" = "i"."Id"
               WHERE "i"."PlayoutId" = ?
                 AND "s"."PlayoutScheduleItemFillGroupIndexId" IS NULL)"#,
    )
    .bind(playout_id)
    .bind(playout_id)
    .fetch_one(pool)
    .await?;
    Ok(missing_child_states == 0)
}

async fn load_max_mirror_playout_offset(
    pool: &Pool<Db>,
    source_channel_id: EntityId,
) -> Result<Duration> {
    let values = sqlx::query_scalar::<_, Option<String>>(
        r#"SELECT "PlayoutOffset"
           FROM "Channel"
           WHERE "PlayoutSource" = 1 AND "MirrorSourceChannelId" = ?"#,
    )
    .bind(source_channel_id)
    .fetch_all(pool)
    .await?;
    let mut maximum = Duration::zero();
    for value in values.into_iter().flatten() {
        let offset = crate::repositories::common::try_decode_signed_duration_text(&value)
            .map_err(MaintenanceError::Repository)?;
        if offset > maximum {
            maximum = offset;
        }
    }
    Ok(maximum)
}

async fn notify_playout_channels(
    pool: &Pool<Db>,
    source_channel_id: EntityId,
    next_only: bool,
    hls_sessions: Option<&dyn HlsSessionRegistry>,
    deadline: std::time::Instant,
    published_next: &[i64],
) -> Result<()> {
    if let Some(registry) = hls_sessions {
        let numbers = load_playout_dependent_channel_numbers(
            pool,
            source_channel_id,
            next_only,
            published_next,
        )
        .await?;
        let results = futures_util::future::join_all(numbers.iter().map(|number| async move {
            tokio::time::timeout_at(
                deadline.into(),
                registry.publish_playout_update(number, deadline),
            )
            .await
            .unwrap_or(Err(ersatzrs_core::hls::HlsPublicationError::TimedOut))
        }))
        .await;
        for result in results {
            result.map_err(|error| {
                RepositoryError::unavailable(PLAYOUT_PUBLICATION_OPERATION, error.to_string())
            })?;
        }
    }
    Ok(())
}

async fn load_playout_dependent_channel_numbers(
    pool: &Pool<Db>,
    source_channel_id: EntityId,
    next_only: bool,
    published_next: &[i64],
) -> Result<Vec<String>> {
    Ok(sqlx::query_as::<_, (i64, Option<String>)>(
        r#"SELECT "Id", "Number" FROM "Channel"
           WHERE ("Id" = ?
              OR ("PlayoutSource" = 1 AND "MirrorSourceChannelId" = ?))
             AND (? = 0 OR "StreamingEngine" = ?)
           ORDER BY "SortNumber", "Id""#,
    )
    .bind(source_channel_id)
    .bind(source_channel_id)
    .bind(next_only)
    .bind(StreamingEngine::Next as i32)
    .fetch_all(pool)
    .await?
    .into_iter()
    .filter(|(id, _)| !published_next.contains(id))
    .filter_map(|(_, number)| number)
    .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlayoutChannelInfo {
    channel_number: String,
    playout_mode: ChannelPlayoutMode,
}

async fn load_playout_channel_info(
    pool: &Pool<Db>,
    channel_id: EntityId,
) -> Result<PlayoutChannelInfo> {
    let row = sqlx::query(r#"SELECT "Number", "PlayoutMode" FROM "Channel" WHERE "Id" = ?"#)
        .bind(channel_id)
        .fetch_one(pool)
        .await?;
    Ok(PlayoutChannelInfo {
        channel_number: row
            .try_get::<Option<String>, _>("Number")?
            .unwrap_or_default(),
        playout_mode: match row.try_get::<i64, _>("PlayoutMode").unwrap_or_default() {
            1 => ChannelPlayoutMode::OnDemand,
            _ => ChannelPlayoutMode::Continuous,
        },
    })
}

fn scheduling_result_has_persisted_changes(result: &SchedulingResult) -> bool {
    result.clear_items
        || result.remove_before.is_some()
        || !result.added_items.is_empty()
        || !result.added_gaps.is_empty()
        || !result.added_history.is_empty()
        || !result.history_to_remove.is_empty()
        || !result.items_to_remove.is_empty()
        || result.anchor.is_some()
        || !result.program_schedule_anchors.is_empty()
        || !result.fill_group_indices.is_empty()
}

async fn dispatch_due_library_refreshes(
    pool: &Pool<Db>,
    interval: Duration,
    library_scans: Option<&dyn ScheduledLibraryScanRequester>,
    now: DateTime<Utc>,
) -> Result<LibraryDispatchReport> {
    let cutoff = encode_datetime(now - interval);
    let due_ids = sqlx::query_scalar::<_, EntityId>(
        r#"SELECT "Id"
           FROM "Library"
           WHERE "LastScan" IS NULL OR "LastScan" <= ?
           ORDER BY "Id""#,
    )
    .bind(cutoff)
    .fetch_all(pool)
    .await?;

    upsert_config(pool, LIBRARY_DISPATCH_KEY, &encode_datetime(now)).await?;
    upsert_config(
        pool,
        LIBRARY_DISPATCHED_IDS_KEY,
        &serde_json::to_string(&due_ids).unwrap_or_else(|_| "[]".to_owned()),
    )
    .await?;

    if due_ids.is_empty() {
        return Ok(LibraryDispatchReport::default());
    }

    let mut report = LibraryDispatchReport::default();
    for library_id in due_ids {
        let Some(library_scans) = library_scans else {
            warn!(
                library_id,
                "library refresh admission failed because application services are unavailable"
            );
            report.failed += 1;
            continue;
        };
        match library_scans
            .request_scheduled_library_scan(library_id)
            .await
        {
            ScheduledScanRequestOutcome::Accepted => report.completed += 1,
            ScheduledScanRequestOutcome::AlreadyActive => {
                debug!(
                    library_id,
                    "library refresh coalesced with queued or running scan"
                );
            }
            ScheduledScanRequestOutcome::Rejected { message }
            | ScheduledScanRequestOutcome::Unavailable { message } => {
                warn!(
                    library_id,
                    error = %message,
                    "library refresh admission failed"
                );
                report.failed += 1;
            }
        }
    }
    Ok(report)
}

async fn poll_provider_connectivity(pool: &Pool<Db>) -> Result<ProviderPollReport> {
    if let Err(error) = crate::plex::PlexService::new()
        .refresh_account_servers(pool)
        .await
    {
        tracing::warn!(%error, "Plex account inventory refresh failed; retaining synchronized sources");
    }
    let endpoints = provider_endpoints(pool).await?;
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()?;

    let mut results = Vec::with_capacity(endpoints.len());
    for endpoint in endpoints {
        let reachable = match client.get(&endpoint.url).send().await {
            Ok(response) => provider_status_is_reachable(response.status()),
            Err(error) => {
                debug!(
                    provider = endpoint.provider,
                    media_source_id = endpoint.media_source_id,
                    %error,
                    "provider connectivity poll failed"
                );
                false
            }
        };
        results.push(ProviderConnectivityResult {
            provider: endpoint.provider.to_owned(),
            media_source_id: endpoint.media_source_id,
            url: endpoint.url,
            reachable,
        });
    }

    let value = serde_json::to_string(&results).unwrap_or_else(|_| "[]".to_owned());
    upsert_config(pool, PROVIDER_CONNECTIVITY_KEY, &value).await?;
    Ok(ProviderPollReport {
        polled: results.len(),
        reachable: results.iter().filter(|result| result.reachable).count(),
    })
}

async fn dispatch_search_index_rebuild(pool: &Pool<Db>, now: DateTime<Utc>) -> Result<bool> {
    let count = sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "MediaItem""#)
        .fetch_one(pool)
        .await?;
    upsert_config(pool, SEARCH_INDEX_DISPATCH_KEY, &encode_datetime(now)).await?;
    upsert_config(pool, SEARCH_INDEX_COUNT_KEY, &count.to_string()).await?;
    Ok(count > 0)
}

async fn channel_guide_keepers(pool: &Pool<Db>) -> Result<Vec<String>> {
    let rows = sqlx::query_scalar::<_, Option<String>>(r#"SELECT "Number" FROM "Channel""#)
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|number| number.map(|number| format!("{number}.xml")))
        .collect())
}

async fn provider_endpoints(pool: &Pool<Db>) -> Result<Vec<ProviderEndpoint>> {
    let mut endpoints = Vec::new();
    append_endpoints(
        pool,
        &mut endpoints,
        "plex",
        r#"SELECT c."PlexMediaSourceId" AS "MediaSourceId", c."Uri" AS "Url"
           FROM "PlexConnection" c
           JOIN "PlexMediaSource" s ON s."Id" = c."PlexMediaSourceId"
           WHERE c."IsActive" = 1 AND c."Uri" IS NOT NULL AND s."MissingSince" IS NULL
           ORDER BY c."Id""#,
    )
    .await?;
    append_endpoints(
        pool,
        &mut endpoints,
        "jellyfin",
        r#"SELECT "JellyfinMediaSourceId" AS "MediaSourceId", "Address" AS "Url"
           FROM "JellyfinConnection"
           WHERE "Address" IS NOT NULL
           ORDER BY "Id""#,
    )
    .await?;
    append_endpoints(
        pool,
        &mut endpoints,
        "emby",
        r#"SELECT "EmbyMediaSourceId" AS "MediaSourceId", "Address" AS "Url"
           FROM "EmbyConnection"
           WHERE "Address" IS NOT NULL
           ORDER BY "Id""#,
    )
    .await?;
    Ok(endpoints)
}

#[tokio::test]
async fn provider_connectivity_skips_missing_plex_servers_until_they_return() {
    use crate::plex::{PlexServerResource, PlexService};

    let pool = crate::db::init("sqlite::memory:").await.unwrap();
    let shared = PlexServerResource {
        name: "Shared".into(),
        client_identifier: "shared".into(),
        server_auth_token: "synthetic-token".into(),
        uris: vec!["https://shared.example.test".into()],
    };
    for present in [true, false, true] {
        let inventory = if present {
            std::slice::from_ref(&shared)
        } else {
            &[]
        };
        PlexService::upsert_sources(&pool, inventory).await.unwrap();
        let endpoints = provider_endpoints(&pool).await.unwrap();
        assert_eq!(endpoints.len(), usize::from(present));
    }
}

async fn append_endpoints(
    pool: &Pool<Db>,
    endpoints: &mut Vec<ProviderEndpoint>,
    provider: &'static str,
    sql: &str,
) -> Result<()> {
    for row in sqlx::query(crate::db::assert_sql_safe(sql))
        .fetch_all(pool)
        .await?
    {
        let Some(url) = row.try_get::<Option<String>, _>("Url")? else {
            continue;
        };
        endpoints.push(ProviderEndpoint {
            provider,
            media_source_id: row.try_get("MediaSourceId")?,
            url,
        });
    }
    Ok(())
}

async fn record_loop_run(pool: &Pool<Db>, loop_name: &str, now: DateTime<Utc>) -> Result<()> {
    upsert_config(pool, &loop_run_key(loop_name), &encode_datetime(now)).await
}

async fn upsert_config(pool: &Pool<Db>, key: &str, value: &str) -> Result<()> {
    sqlx::query(r#"REPLACE INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)"#)
        .bind(key)
        .bind(value)
        .execute(pool)
        .await?;
    Ok(())
}

async fn load_playout_days_to_build(pool: &Pool<Db>) -> Result<i64> {
    let value = sqlx::query_scalar::<_, Option<String>>(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#,
    )
    .bind(CONFIG_KEY_PLAYOUT_DAYS_TO_BUILD)
    .fetch_optional(pool)
    .await?
    .flatten();
    Ok(value
        .and_then(|value| value.trim().parse::<i64>().ok())
        .filter(|days| *days > 0)
        .unwrap_or(DEFAULT_PLAYOUT_DAYS_TO_BUILD))
}

fn provider_status_is_reachable(status: StatusCode) -> bool {
    status.is_success() || status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN
}

fn loop_run_key(loop_name: &str) -> String {
    format!("{LOOP_RUN_PREFIX}{loop_name}.last_run")
}

fn compare_channel_numbers(a: &str, b: &str) -> std::cmp::Ordering {
    let parsed_a = a.parse::<f64>();
    let parsed_b = b.parse::<f64>();
    match (parsed_a, parsed_b) {
        (Ok(a), Ok(b)) => a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal),
        (Ok(_), Err(_)) => std::cmp::Ordering::Less,
        (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

fn daily_rebuild_due(value: Option<&str>, now: DateTime<Utc>) -> bool {
    let Some(value) = value else {
        return false;
    };
    let Some(rebuild_time) = parse_daily_rebuild_time(value) else {
        return false;
    };
    let local_now = ersatzrs_time::Local::now();
    let target_naive = local_now.date_naive().and_time(rebuild_time);
    let Some(target_local) = local_now.timezone().resolve_local(&target_naive).single() else {
        return false;
    };
    let target = target_local.with_timezone(&Utc);
    let delta = now.signed_duration_since(target);
    delta.num_seconds().unsigned_abs() <= DAILY_REBUILD_TOLERANCE.num_seconds().unsigned_abs()
}

fn parse_daily_rebuild_time(value: &str) -> Option<NaiveTime> {
    let trimmed = value.trim();
    NaiveTime::parse_from_str(trimmed, "%H:%M:%S")
        .or_else(|_| NaiveTime::parse_from_str(trimmed, "%H:%M:%S%.f"))
        .or_else(|_| NaiveTime::parse_from_str(trimmed, "%H:%M"))
        .ok()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct PlayoutBuildReport {
    built: usize,
    skipped_locked: usize,
    failed: usize,
    reset_queued: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct DuePlayout {
    playout_id: EntityId,
    daily_rebuild_time: Option<String>,
    channel_number: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProviderEndpoint {
    provider: &'static str,
    media_source_id: EntityId,
    url: String,
}

/// Persisted provider connectivity poll result row, written under
/// [`PROVIDER_CONNECTIVITY_KEY`] and read by the health check engine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderConnectivityResult {
    /// Provider tag: `plex`, `jellyfin`, or `emby`.
    pub provider: String,
    /// `MediaSource` row id the connection belongs to.
    pub media_source_id: EntityId,
    /// Connection URL probed by the maintenance loop.
    pub url: String,
    /// Whether the last probe responded reachably.
    pub reachable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct ProviderPollReport {
    polled: usize,
    reachable: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct LibraryDispatchReport {
    completed: usize,
    failed: usize,
}
