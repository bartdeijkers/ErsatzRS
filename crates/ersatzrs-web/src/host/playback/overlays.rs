//! Native programme overlays and background preparation.
use super::NativePlayback;
use ersatzrs_core::repositories::Result;
use ersatzrs_domain::{Channel, Resolution};
use ersatzrs_infra::{
    playback::{
        PlaybackGraphicsArtifacts, PlaybackGraphicsRenderContext, ResolvedPlaybackGraphicsElement,
        ResolvedPlaybackWatermark,
    },
    song_background::{NativeSongBackground, NativeSongPreparationError},
};
use ersatzrs_time::{DateTime, Utc};
use std::path::{Path, PathBuf};
use tokio::{sync::oneshot, time::Instant};
impl NativePlayback {
    pub(crate) async fn watermarks(
        &self,
        channel: &Channel,
        playout_item_id: i64,
        disable_watermarks: bool,
        now: DateTime<Utc>,
    ) -> Result<Vec<ResolvedPlaybackWatermark>> {
        ersatzrs_infra::playback::select_playback_watermarks(
            &self.pool,
            channel,
            playout_item_id,
            disable_watermarks,
            now,
        )
        .await
    }

    pub(crate) async fn fallback_watermarks(
        &self,
        channel: &Channel,
        item: &ersatzrs_domain::PlayoutItem,
        now: DateTime<Utc>,
    ) -> Result<Vec<ResolvedPlaybackWatermark>> {
        ersatzrs_infra::playback::select_fallback_watermarks(&self.pool, channel, item, now).await
    }

    pub(crate) async fn graphics(
        &self,
        channel: &Channel,
        playout_item_id: i64,
        now: DateTime<Utc>,
    ) -> Result<Vec<ResolvedPlaybackGraphicsElement>> {
        ersatzrs_infra::playback::select_playback_graphics(
            &self.pool,
            channel,
            playout_item_id,
            now,
        )
        .await
    }

    pub(crate) async fn fallback_graphics(
        &self,
        channel: &Channel,
        item: &ersatzrs_domain::PlayoutItem,
        now: DateTime<Utc>,
    ) -> Result<Vec<ResolvedPlaybackGraphicsElement>> {
        ersatzrs_infra::playback::select_fallback_graphics(&self.pool, channel, item, now).await
    }

    pub(crate) async fn render_graphics(
        &self,
        graphics: &[ResolvedPlaybackGraphicsElement],
        context: &PlaybackGraphicsRenderContext,
        output_dir: PathBuf,
    ) -> Result<PlaybackGraphicsArtifacts> {
        ersatzrs_infra::playback::render_playback_graphics_overlays(
            &self.pool, graphics, context, output_dir,
        )
        .await
    }

    pub(crate) async fn render_graphics_cancellable(
        &self,
        graphics: &[ResolvedPlaybackGraphicsElement],
        context: &PlaybackGraphicsRenderContext,
        output_dir: PathBuf,
        deadline: tokio::time::Instant,
        cancellation: tokio::sync::oneshot::Receiver<()>,
    ) -> Result<PlaybackGraphicsArtifacts> {
        ersatzrs_infra::playback::render_playback_graphics_overlays_cancellable(
            &self.pool,
            graphics,
            context,
            output_dir,
            deadline,
            cancellation,
        )
        .await
    }

    pub(crate) async fn song_background(
        &self,
        media_item_id: i64,
        channel_id: i64,
        resolution: &Resolution,
        seed: i64,
        ffmpeg: &Path,
        startup: (Instant, oneshot::Receiver<()>),
    ) -> std::result::Result<Option<NativeSongBackground>, NativeSongPreparationError> {
        ersatzrs_infra::song_background::stage_native(
            &self.pool,
            media_item_id,
            channel_id,
            resolution,
            seed,
            ffmpeg,
            startup.0,
            startup.1,
        )
        .await
    }
}
