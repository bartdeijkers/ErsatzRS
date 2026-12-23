//! Host-owned publishers, capacity and registered Next session lifetime.

use super::{
    config,
    coordinator::{ChannelPublisher, RefreshError, RefreshOutcome},
    process::{NextProcess, ProcessError},
    session::{NextSession, SessionError, SessionExit},
};
use crate::{
    db::DbPool,
    playback::load_channel_playback_profile,
    transcode_capacity::{
        load_active_transcode_limit, try_reserve_active_transcode, ActiveTranscodeReservation,
        ActiveTranscodeSlot, DEFAULT_ACTIVE_TRANSCODE_LIMIT,
    },
};
#[path = "host_publication.rs"]
mod publication;
pub(crate) use publication::AppliedHostPlayout;
#[cfg(test)]
pub(crate) async fn publication_fixture(
    root: &std::path::Path,
) -> (
    Arc<NextHost>,
    DbPool,
    EntityLocker,
    ersatzrs_time::DateTime<Utc>,
) {
    let (host, start) = publication::tests::fixture(root).await;
    (host.clone(), host.pool.clone(), host.locker.clone(), start)
}
pub use publication::PreparedHostPlayout;
use publication::ProjectedSchedule;

use ersatzrs_core::{
    hls::{HlsAdmissionStatus, HlsSessionHandle, HlsSessionRegistry},
    locking::EntityLocker,
    path_replacement::PathReplacement,
    repositories::{ChannelRepository, RepositoryError},
};
use ersatzrs_time::Utc;
use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

/// Shared once by the web host, including sessions restarted for the same channel.
/// Keeping publishers alive prevents an old blocking publication from racing a
/// replacement session after cancellation.
pub struct NextHost {
    pub media: Arc<super::media::MediaRelay>,
    pub(super) pool: DbPool,
    pub(super) locker: EntityLocker,
    root: PathBuf,
    config_overlays: Option<PathBuf>,
    indexed: Option<IndexedPublication>,
    legacy_configuration: bool,
    // Failed descendant cleanup cannot release capacity or reuse its output.
    // Existing capacity admission bounds this host-lifetime quarantine.
    cleanup_quarantine: Mutex<Vec<QuarantinedCleanup>>,
    publishers: Mutex<HashMap<i64, ChannelPublisher>>,
    pub(super) dynamic_contexts: Mutex<HashMap<uuid::Uuid, DynamicContext>>,
    pub(super) source_storage: crate::provider_source_storage::ProviderSourceStore,
    pub(super) burn_cache: super::burn_cache::BurnCache,
}

struct IndexedPublication {
    clock: ersatzrs_core::programme::ProgrammeClock,
    reader: super::indexed_runtime::IndexedReaderPermit,
}

// Removed contexts no longer admit callbacks, but keep their exact resource
// owners alive alongside capacity when termination cannot be confirmed.
struct QuarantinedCleanup {
    _reservation: Option<ActiveTranscodeReservation>,
    _context: Option<DynamicContext>,
}

struct SessionCompletion {
    request: NextStart,
    session: Arc<NextSession>,
    instance: uuid::Uuid,
    outcome: Result<SessionExit, SessionError>,
    reservation: Option<ActiveTranscodeReservation>,
}

/// One exact Next process instance; normal playback and preview never share it.
pub(super) struct DynamicContext {
    pub started_at: ersatzrs_time::DateTime<Utc>,
    pub request: NextStart,
    pub troubleshooting: Option<Arc<super::troubleshooting::Session>>,
    pub transfers: Arc<super::session_transfers::SessionTransfers>,
    pub source_files: Arc<super::session_source_files::SessionSourceFiles>,
    pub fallback: Arc<Mutex<Option<super::fallback::Occurrence>>>,
    pub gaps: Arc<Mutex<Vec<super::fallback::Gap>>>,
}

fn retain_dynamic_context(
    contexts: &mut HashMap<uuid::Uuid, DynamicContext>,
    request: &NextStart,
    started_at: ersatzrs_time::DateTime<Utc>,
) -> uuid::Uuid {
    let instance = uuid::Uuid::new_v4();
    contexts.insert(
        instance,
        DynamicContext {
            started_at,
            request: request.clone(),
            transfers: Arc::default(),
            source_files: Arc::default(),
            fallback: Arc::default(),
            gaps: Arc::default(),
            troubleshooting: None,
        },
    );
    instance
}

fn release_dynamic_context(
    contexts: &mut HashMap<uuid::Uuid, DynamicContext>,
    instance: uuid::Uuid,
) -> Option<DynamicContext> {
    contexts.remove(&instance)
}

#[derive(Clone)]
pub struct NextStart {
    pub channel_id: i64,
    pub preview: bool,
    pub number: String,
    pub executable: PathBuf,
    pub output: PathBuf,
    pub ffmpeg: PathBuf,
    pub ffprobe: PathBuf,
    pub replacements: Vec<PathReplacement>,
    pub idle_timeout: Option<Duration>,
    pub deadline: Instant,
}

impl NextHost {
    #[must_use]
    pub fn new(pool: DbPool, locker: EntityLocker, root: PathBuf) -> Self {
        Self {
            media: Arc::new(super::media::MediaRelay::new()),
            source_storage: crate::provider_source_storage::ProviderSourceStore::new(
                crate::file_system_layout::provider_source_storage_folder(),
            ),
            pool,
            locker,
            burn_cache: super::burn_cache::BurnCache::new(root.join("burn-subtitles")),
            root,
            config_overlays: None,
            indexed: None,
            legacy_configuration: false,
            cleanup_quarantine: Mutex::new(Vec::new()),
            dynamic_contexts: Mutex::new(HashMap::new()),
            publishers: Mutex::new(HashMap::new()),
        }
    }

    /// Preserve the supported complete-file/schema1.2 contract for older readers.
    #[must_use]
    pub fn new_legacy(pool: DbPool, locker: EntityLocker, root: PathBuf) -> Self {
        let mut host = Self::new(pool, locker, root);
        host.legacy_configuration = true;
        host
    }

    /// Create one indexed publisher owner per channel after qualifying its reader.
    /// The supplied civil clock matches scheduling; finite troubleshooting
    /// manifests continue to use their independent complete-file configuration.
    #[must_use]
    pub fn new_indexed(
        pool: DbPool,
        locker: EntityLocker,
        root: PathBuf,
        clock: ersatzrs_core::programme::ProgrammeClock,
        reader: super::indexed_runtime::IndexedReaderPermit,
    ) -> Self {
        let mut host = Self::new(pool, locker, root);
        host.indexed = Some(IndexedPublication { clock, reader });
        host
    }

    /// Use operator-managed overlays after the generated profile configuration.
    /// Tests can omit this setting to remain isolated from user configuration.
    #[must_use]
    pub fn with_config_overlays(mut self, folder: PathBuf) -> Self {
        self.config_overlays = Some(folder);
        self
    }

    /// Claim bytes only from the exact active Next process instance.
    /// The HTTP boundary must authenticate the internal capability first.
    /// # Errors
    /// Rejects expired sessions and unavailable or already consumed transfers.
    pub async fn claim_prepared(
        &self,
        instance: uuid::Uuid,
        id: uuid::Uuid,
    ) -> Result<super::session_transfers::TransferReader, crate::remote_stream::RemoteStreamError>
    {
        let contexts = self.dynamic_contexts.lock().await;
        let context = contexts
            .get(&instance)
            .ok_or(crate::remote_stream::RemoteStreamError::PreparedCancelled)?;
        context.transfers.claim(id)
    }

    async fn quarantine_unconfirmed_cleanup(
        &self,
        error: Option<&crate::remote_stream::RemoteStreamError>,
        process_unconfirmed: bool,
        reservation: &mut Option<ActiveTranscodeReservation>,
        context: Option<DynamicContext>,
    ) -> bool {
        if !process_unconfirmed
            && !matches!(
                error,
                Some(crate::remote_stream::RemoteStreamError::PreparedTerminationUnconfirmed)
            )
        {
            return false;
        }
        self.cleanup_quarantine
            .lock()
            .await
            .push(QuarantinedCleanup {
                _reservation: reservation.take(),
                _context: context,
            });
        true
    }

    pub(super) async fn configuration(
        &self,
        request: &NextStart,
    ) -> Result<super::protocol::ChannelConfig, ProcessError> {
        let profile = load_channel_playback_profile(&self.pool, request.channel_id)
            .await
            .map_err(|_| ProcessError::Preparation("profile read"))?
            .ok_or(ProcessError::Preparation("profile unavailable"))?;
        let profile = if request.preview {
            crate::hls_worker::apply_playback_profile_override(
                profile,
                crate::hls_worker::HlsPlaybackProfileOverride::BrowserCompatible,
            )
        } else {
            profile
        };
        let channel = crate::repositories::make_repositories(self.pool.clone())
            .channel
            .get_with_profile(request.channel_id)
            .await
            .map_err(|_| ProcessError::Preparation("channel read"))?;
        let mut playout_folder = self.root.join(request.channel_id.to_string());
        if self.indexed.is_some() {
            playout_folder.push("indexed");
        }
        let mut configuration = config::channel_config(
            &profile,
            channel.next_engine_text_subtitle_mode,
            &playout_folder,
            &request.ffmpeg,
            &request.ffprobe,
        )
        .map_err(|_| ProcessError::Preparation("profile conversion"))?;
        if self.indexed.is_some() {
            config::require_version(
                &mut configuration,
                "https://ersatztv.org/channel/version/0.1.4",
            );
            configuration.playout.layout = Some(super::publication::indexed::INDEX_VERSION.into());
        }
        if !self.legacy_configuration {
            config::configure_shared_cache(
                &mut configuration,
                &crate::file_system_layout::next_cache_folder(),
            )
            .map_err(|_| ProcessError::Preparation("cache configuration"))?;
            // Browser preview has its own expiring producer, even when the live
            // channel keeps running (ADR0095).
            let idle = if request.preview {
                ersatzrs_domain::ChannelIdleBehavior::StopOnDisconnect
            } else {
                channel.idle_behavior
            };
            configuration.session = Some(super::session_config::load(&self.pool, idle).await?);
        }
        if let Some(fallback) = configuration
            .fallback
            .as_mut()
            .filter(|_| !self.legacy_configuration)
        {
            fallback.background_image = Some(
                super::fallback::background_image()
                    .await
                    .to_str()
                    .ok_or(ProcessError::Preparation(
                        "fallback background path encoding",
                    ))?
                    .to_owned(),
            );
        }
        configuration.normalization.video.frame_rate =
            config::channel_frame_rate(&self.pool, &channel, &profile)
                .await
                .map_err(|_| ProcessError::Preparation("target frame rate read"))?;
        configuration.normalization.subtitle.fonts_folder = Some(
            crate::file_system_layout::fonts_cache_folder()
                .to_str()
                .ok_or(ProcessError::Preparation("fonts path encoding"))?
                .to_owned(),
        );
        // Next retains error dossiers independently of native FFmpeg report opt-in.
        configuration.ffmpeg.reports_folder = Some(
            crate::file_system_layout::ffmpeg_reports_folder()
                .to_str()
                .ok_or(ProcessError::Preparation("reports path encoding"))?
                .to_owned(),
        );
        Ok(configuration)
    }

    /// Reserve before spawning or touching the output folder. Concurrent starts
    /// reuse the existing handle. The returned task owns process cleanup, output
    /// cleanup and registry removal; normal shutdown must cancel, not abort it.
    #[allow(clippy::too_many_lines)] // Keep the supervised start and cleanup lifecycle together.
    pub async fn start(
        self: &Arc<Self>,
        registry: Arc<dyn HlsSessionRegistry>,
        request: NextStart,
    ) -> Option<tokio::task::JoinHandle<()>> {
        let mut session = NextSession::new(
            request.number.clone(),
            request.output.clone(),
            request.deadline,
        );
        if !request.preview {
            session.jukebox = Some(super::jukebox::Tracker::new(
                &request.output,
                self.pool.clone(),
                request.channel_id,
            ));
        }
        let session = Arc::new(session);
        if !registry.try_insert(session.clone()).await {
            if let Some(existing) = registry.try_get(&request.number).await {
                existing.touch();
            }
            return None;
        }
        let host = self.clone();
        Some(tokio::spawn(async move {
            let instance = retain_dynamic_context(
                &mut *host.dynamic_contexts.lock().await,
                &request,
                session.started_at,
            );
            let publisher = host.publisher(request.channel_id).await;
            let mut reservation = None;
            let checkpoints = super::on_demand::Checkpoints::new(
                host.pool.clone(),
                host.locker.clone(),
                request.channel_id,
                request.preview,
            );
            let startup = async {
                publisher
                    .authorize_reader(&request.executable)
                    .await
                    .map_err(|_| ProcessError::Preparation("indexed reader contract"))?;
                let config = host.configuration(&request).await?;
                loop {
                    let limit = load_active_transcode_limit(&host.pool)
                        .await
                        .map_err(|_| ProcessError::Preparation("capacity setting"))?
                        .unwrap_or(DEFAULT_ACTIVE_TRANSCODE_LIMIT);
                    if let Some(held) = try_reserve_active_transcode(
                        limit,
                        ActiveTranscodeSlot::new_next_hls_with_capacity_key(
                            &request.number,
                            &if request.preview {
                                format!("preview:{}", request.number)
                            } else {
                                request.number.clone()
                            },
                        ),
                    ) {
                        reservation = Some(held);
                        session.set_admission(HlsAdmissionStatus::Transcoding);
                        break;
                    }
                    session.set_admission(HlsAdmissionStatus::AtCapacity);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                checkpoints.prepare().await?;
                host.refresh(
                    &publisher,
                    request.channel_id,
                    &request.replacements,
                    request.deadline.into_std(),
                )
                .await
                .map_err(|_| ProcessError::Preparation("playout publication"))?;
                // Capacity waits and publication can outlive an executable update.
                // Recheck immediately before spawning, not just before reservation.
                publisher
                    .authorize_reader(&request.executable)
                    .await
                    .map_err(|_| ProcessError::Preparation("indexed reader contract"))?;
                NextProcess::start_with_session(
                    &request.executable,
                    &request.number,
                    &request.output,
                    &config,
                    host.config_overlays.as_deref(),
                    Some(instance),
                    request.deadline,
                )
                .await
            };
            let idle_policy = if host.legacy_configuration {
                super::session::IdlePolicy::Host(request.idle_timeout)
            } else {
                super::session::IdlePolicy::Worker
            };
            let outcome = tokio::select! {
                outcome = Box::pin(session.run_with_policy(startup, idle_policy, |deadline| {
                    host.refresh(&publisher, request.channel_id, &request.replacements, deadline)
                })) => outcome,
                never = checkpoints.run(&session) => match never {},
            };
            host.finalize_session(
                &*registry,
                SessionCompletion {
                    request,
                    session: session.clone(),
                    instance,
                    outcome,
                    reservation,
                },
                checkpoints.finish(&session),
            )
            .await;
        }))
    }

    async fn finalize_session(
        &self,
        registry: &dyn HlsSessionRegistry,
        completion: SessionCompletion,
        checkpoint: impl std::future::Future<Output = ()>,
    ) {
        let SessionCompletion {
            request,
            session,
            instance,
            outcome,
            mut reservation,
        } = completion;
        // End callback admission before the existing checkpoint wait, retaining
        // the complete removed owner and admission until that write settles.
        let context = release_dynamic_context(&mut *self.dynamic_contexts.lock().await, instance);
        checkpoint.await;
        let process_unconfirmed = matches!(
            &outcome,
            Err(SessionError::Process(
                ProcessError::CleanupTimeout
                    | ProcessError::Io {
                        operation: "stop",
                        ..
                    }
            ))
        );
        if let Err(error) = outcome {
            tracing::warn!(channel_id = request.channel_id, %error, "Next session failed");
        }
        if !self
            .shutdown_producers(
                context,
                request.channel_id,
                process_unconfirmed,
                &mut reservation,
            )
            .await
        {
            return;
        }
        // Keep capacity and registry ownership until confirmed process cleanup
        // and output removal, including ordinary startup or reaped failures.
        if let Err(error) = tokio::fs::remove_dir_all(&request.output).await {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(channel_id = request.channel_id, kind = ?error.kind(), "Next output cleanup failed");
            }
        }
        drop(reservation);
        registry
            .remove_if_current(&(session as Arc<dyn HlsSessionHandle>))
            .await;
    }

    async fn shutdown_producers(
        &self,
        context: Option<DynamicContext>,
        channel_id: i64,
        process_unconfirmed: bool,
        reservation: &mut Option<ActiveTranscodeReservation>,
    ) -> bool {
        // Callback admission has ended. Retain the complete removed context if
        // either Next or a prepared producer may still be running.
        let error = if let Some(context) = &context {
            let (transfers, sources) = tokio::join!(
                context.transfers.shutdown(),
                context.source_files.shutdown()
            );
            transfers.err().or_else(|| sources.err())
        } else {
            None
        };
        if error.is_some() {
            tracing::warn!(channel_id, "Next producer cleanup failed");
        }
        !self
            .quarantine_unconfirmed_cleanup(
                error.as_ref(),
                process_unconfirmed,
                reservation,
                context,
            )
            .await
    }

    /// Next sessions read one channel manifest, including publications made by
    /// the other session. Admit its exact gaps to every active process reader.
    pub(super) async fn register_published_gaps(
        &self,
        channel_id: i64,
        published: &[super::fallback::Gap],
    ) {
        let registries: Vec<_> = self
            .dynamic_contexts
            .lock()
            .await
            .values()
            .filter(|context| context.request.channel_id == channel_id)
            .map(|context| context.gaps.clone())
            .collect();
        let now = Utc::now();
        for registry in registries {
            let mut current = registry.lock().await;
            current.retain(|gap| gap.finish > now);
            for gap in published {
                if !current.contains(gap) {
                    current.push(*gap);
                }
            }
        }
    }

    pub(super) fn defer_item(
        &self,
        channel_id: i64,
        item_id: i64,
        descriptor: &str,
        mut item: super::protocol::PlayoutItem,
    ) -> ersatzrs_core::repositories::Result<super::protocol::PlayoutItem> {
        let audio = item
            .tracks
            .as_ref()
            .and_then(|tracks| tracks.audio.as_ref())
            .filter(|track| !matches!(track.source, Some(super::protocol::Source::Lavfi { .. })))
            .and_then(|track| track.stream_index);
        item.source = Some(
            self.media
                .dynamic_source(channel_id, item_id, descriptor, audio)?,
        );
        item.tracks = None;
        Ok(item)
    }

    async fn refresh(
        self: &Arc<Self>,
        publisher: &ChannelPublisher,
        channel_id: i64,
        replacements: &[PathReplacement],
        deadline: std::time::Instant,
    ) -> std::result::Result<(), RefreshError> {
        loop {
            let finish = ersatzrs_time::DateTime::from_timestamp(253_402_300_799, 0)
                .ok_or(RefreshError::Read)?;
            let now = Utc::now();
            // Callback bounds are 100 ns ticks; preserve every representable
            // bit of the publication boundary without moving it into the future.
            let start = ersatzrs_time::DateTime::from_timestamp(
                now.timestamp(),
                now.timestamp_subsec_nanos() / 100 * 100,
            )
            .ok_or(RefreshError::Read)?;
            let publication_gaps = Arc::new(Mutex::new(Vec::new()));
            let projected_gaps = publication_gaps.clone();
            let host = self.clone();
            let runtime = tokio::runtime::Handle::current();
            let outcome = publisher
                .refresh_before_committed(
                    start,
                    finish,
                    deadline,
                    |channel, media| async move {
                        let ProjectedSchedule { items, gaps } =
                            Box::pin(self.project_schedule(channel, media, replacements, start))
                                .await?;
                        *projected_gaps.lock().await = gaps;
                        Ok(items)
                    },
                    move || {
                        runtime.block_on(async {
                            host.register_published_gaps(
                                channel_id,
                                &publication_gaps.lock().await,
                            )
                            .await;
                        });
                    },
                )
                .await?;
            if matches!(outcome, RefreshOutcome::Published { .. }) {
                return Ok(());
            }
            // Rebuild notification can precede release of its scheduler guard.
            // Startup or the session's per-refresh timeout bounds this wait.
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

fn unavailable(message: &str) -> RepositoryError {
    RepositoryError::unavailable("Next projection", message)
}

/// Resolve the same validated startup runtime for every Next consumer.
/// # Errors
/// Returns a redacted error when the accepted executable is unavailable.
pub fn channel_binary() -> std::io::Result<PathBuf> {
    super::manager::channel_binary()
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "publication_commit_tests.rs"]
mod publication_commit_tests;

#[cfg(test)]
#[path = "reports_tests.rs"]
mod reports_tests;
