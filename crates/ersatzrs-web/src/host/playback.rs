//! Native operations behind the IPTV transport (ErsatzTV `IptvController`).
//! The host binds storage once. Workers and retries retain the same binding
//! without granting handlers arbitrary database access. `FFmpeg` and provider
//! types stay on this side of the application boundary (ADR 0051).

mod overlays;
mod sources;
mod tracks;

pub(crate) use sources::RemoteStreamResolver;
pub(crate) use tracks::SourceCaptions;

use ersatzrs_core::{
    hls::HlsSessionRegistry,
    repositories::{Result, TeletextGuideSourceCheckLimits},
};
use ersatzrs_ffmpeg::{
    FfmpegCapabilityReport, FfmpegRuntimeReport, FrameRate, HardwareDecodeDenial,
    HardwareGraphDenial,
};
use ersatzrs_infra::{
    db::DbPool, ffmpeg_capabilities::HardwareDecodeDenialError,
    hardware_graph::HardwareGraphDenialError, hls_worker::HlsSessionWorker,
    playback::PlaybackProfile, transcode_capacity::ActiveTranscodeReservation,
};
use std::{sync::Arc, time::Duration};
use tokio::sync::RwLock;

#[derive(Clone)]
pub(crate) struct NativePlayback {
    pool: DbPool,
}

impl NativePlayback {
    pub(crate) fn new(pool: DbPool) -> Self {
        Self { pool }
    }

    pub(crate) fn guide(
        &self,
        limits: TeletextGuideSourceCheckLimits,
        refresh: bool,
    ) -> super::teletext_guide_refresh_native::GuideRuntime {
        super::teletext_guide_refresh_native::GuideRuntime::new(self.pool.clone(), limits, refresh)
    }

    /// The caller publishes the worker before starting it and transfers
    /// ownership of any pre-admitted producer slot exactly once.
    pub(crate) fn start_hls(
        &self,
        worker: Arc<HlsSessionWorker>,
        registry: Arc<dyn HlsSessionRegistry>,
        timeout: Option<Duration>,
        reservation: Option<ActiveTranscodeReservation>,
    ) {
        if let Some(slot) = reservation {
            worker.start_with_initial_reservation(self.pool.clone(), registry, timeout, slot);
        } else {
            worker.start(self.pool.clone(), registry, timeout);
        }
    }

    pub(crate) async fn profile(&self, channel_id: i64) -> Result<Option<PlaybackProfile>> {
        ersatzrs_infra::playback::load_channel_playback_profile(&self.pool, channel_id).await
    }

    pub(crate) async fn target_frame_rate(&self, channel_id: i64) -> Result<Option<FrameRate>> {
        ersatzrs_infra::playback::load_channel_target_frame_rate(&self.pool, channel_id).await
    }

    pub(crate) async fn transcode_limit(&self) -> Result<Option<i32>> {
        ersatzrs_infra::transcode_capacity::load_active_transcode_limit(&self.pool).await
    }

    pub(crate) async fn record_graph_denial(
        &self,
        ffmpeg_path: &str,
        report: &mut FfmpegCapabilityReport,
        runtime: &RwLock<FfmpegRuntimeReport>,
        denial: HardwareGraphDenial,
    ) -> std::result::Result<(), HardwareGraphDenialError> {
        ersatzrs_infra::hardware_graph::persist_hardware_graph_denial_into_runtime(
            &self.pool,
            ffmpeg_path,
            report,
            runtime,
            denial,
        )
        .await
    }

    pub(crate) async fn record_decode_denial(
        &self,
        report: &mut FfmpegCapabilityReport,
        runtime: &RwLock<FfmpegRuntimeReport>,
        denial: HardwareDecodeDenial,
    ) -> std::result::Result<(), HardwareDecodeDenialError> {
        ersatzrs_infra::ffmpeg_capabilities::persist_hardware_decode_denial_into_runtime(
            &self.pool, report, runtime, denial,
        )
        .await
    }
}
