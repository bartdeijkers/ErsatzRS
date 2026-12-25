//! Resolve active media and prepare providers under the caller deadline.
use super::NativePlayback;
use ersatzrs_core::repositories::{ActiveRemoteStream, RepositoryError, Result};
use ersatzrs_domain::HardwareAccelerationKind;
use ersatzrs_ffmpeg::{SourceAudioStream, SourceVideoStream};
use ersatzrs_infra::{
    addon_media_list_item_runtime::ItemRuntimeError,
    addons::AddonRuntimeContext,
    external_json::playback::{
        ExternalPlaybackError, ExternalPlaybackItem, ExternalPlayoutSelection,
        ResolvedExternalMedia,
    },
    ffprobe::FfprobeExtractor,
    next_engine::media::MediaRelay,
    playback::NativeStreamIndexMap,
    published_interval_source::{
        IntervalPlaybackContext, PublishedIntervalSource, RetainedIntervalPlayback,
    },
    remote_stream::{
        resolve_remote_stream_with_addons, RemoteStreamDefinition, RemoteStreamSpawnContext,
        ResolvedRemoteStream,
    },
};
use ersatzrs_time::{DateTime, Utc};
use std::time::Duration;
use tokio::{sync::oneshot, time::Instant};

/// Only a persisted remote playout needs runtime provider resolution.
#[async_trait::async_trait]
pub(crate) trait RemoteStreamResolver: Send + Sync {
    async fn resolve_remote(&self, remote: ActiveRemoteStream) -> Result<ResolvedRemoteStream>;
}

#[async_trait::async_trait]
impl RemoteStreamResolver for NativePlayback {
    async fn resolve_remote(&self, remote: ActiveRemoteStream) -> Result<ResolvedRemoteStream> {
        let definition = RemoteStreamDefinition {
            url: remote.url,
            addon: remote.addon,
            duration: remote.duration,
            fallback_query: remote.fallback_query,
            liveness: Some(remote.liveness),
            is_live: remote.is_live,
            ..RemoteStreamDefinition::default()
        };
        let runtime = AddonRuntimeContext {
            ffmpeg_path: Some(ersatzrs_ffmpeg::ffmpeg_path()),
            ffprobe_path: Some(ersatzrs_ffmpeg::ffprobe_path()),
        };
        let published = ersatzrs_infra::addon_media_list_playback::resolve_published_remote_stream(
            &self.pool,
            remote.id,
            &runtime,
            &ersatzrs_infra::file_system_layout::addon_processed_media_folder(),
        )
        .await?;
        Ok(match published {
            Some(stream) => stream,
            None => resolve_remote_stream_with_addons(&self.pool, &definition, &runtime)
                .await
                .map_err(|error| RepositoryError::Decode {
                    kind: "active remote stream",
                    value: error.to_string(),
                })?,
        })
    }
}

impl NativePlayback {
    pub(crate) async fn capture_indexes(&self, version: i64) -> Result<NativeStreamIndexMap> {
        NativeStreamIndexMap::capture(&self.pool, version).await
    }

    pub(crate) async fn validate_indexes(&self, indexes: &NativeStreamIndexMap) -> Result<()> {
        indexes.validate(&self.pool).await
    }

    pub(crate) async fn prepare_interval(
        &self,
        source: &PublishedIntervalSource,
        channel: &str,
        position_ms: u64,
        height: Option<u32>,
        deadline: Instant,
        cancellation: oneshot::Receiver<()>,
    ) -> std::result::Result<Option<RetainedIntervalPlayback>, ItemRuntimeError> {
        let probe = FfprobeExtractor::new(ersatzrs_ffmpeg::ffprobe_path());
        source
            .prepare_playback_cancellable(
                IntervalPlaybackContext {
                    pool: &self.pool,
                    probe: &probe,
                    spawn_context: RemoteStreamSpawnContext::mpeg_ts(channel),
                },
                position_ms,
                height,
                deadline,
                cancellation,
            )
            .await
    }

    pub(crate) async fn open_bound(
        &self,
        relay: &MediaRelay,
        binding: (i64, i64, i64),
        range: Option<&str>,
        expected: Option<&str>,
    ) -> Result<reqwest::Response> {
        relay.open_bound(&self.pool, binding, range, expected).await
    }
    pub(crate) async fn open_external(
        &self,
        relay: &MediaRelay,
        source: i64,
        expires: i64,
        part: &str,
        ticket: &str,
        range: Option<&str>,
    ) -> Result<reqwest::Response> {
        relay
            .open_external(&self.pool, source, expires, part, ticket, range)
            .await
    }

    pub(crate) async fn audio_streams(
        &self,
        media_version_id: i64,
    ) -> Result<Vec<SourceAudioStream>> {
        ersatzrs_infra::playback::load_source_audio_streams(&self.pool, media_version_id).await
    }

    pub(crate) async fn video_stream(
        &self,
        media_version_id: i64,
        stream_index: Option<i32>,
    ) -> Result<Option<SourceVideoStream>> {
        ersatzrs_infra::playback::load_source_video_stream_by_index(
            &self.pool,
            media_version_id,
            stream_index,
        )
        .await
    }

    pub(crate) async fn enrich_video(
        &self,
        media_version_id: i64,
        deinterlace: bool,
        source_stream: Option<SourceVideoStream>,
        acceleration: HardwareAccelerationKind,
        media_path: &str,
    ) -> Option<SourceVideoStream> {
        ersatzrs_infra::playback::enrich_source_video_stream_for_playback(
            &self.pool,
            media_version_id,
            deinterlace,
            source_stream,
            acceleration,
            media_path,
        )
        .await
    }

    pub(crate) async fn enrich_transient_video(
        &self,
        source_stream: Option<SourceVideoStream>,
        media_path: &str,
        duration: Duration,
        deinterlace: bool,
        acceleration: HardwareAccelerationKind,
        deadline: tokio::time::Instant,
    ) -> Option<SourceVideoStream> {
        ersatzrs_infra::playback::enrich_transient_source_video_stream_for_playback(
            &self.pool,
            source_stream,
            media_path,
            duration,
            deinterlace,
            acceleration,
            deadline,
        )
        .await
    }

    pub(crate) async fn external_occurrence(
        &self,
        channel_id: i64,
        now: DateTime<Utc>,
    ) -> std::result::Result<ExternalPlayoutSelection, ExternalPlaybackError> {
        ersatzrs_infra::external_json::playback::select(&self.pool, channel_id, now).await
    }

    pub(crate) async fn resolve_external(
        self,
        occurrence: ExternalPlaybackItem,
        deadline: Instant,
        cancellation: oneshot::Receiver<()>,
    ) -> std::result::Result<ResolvedExternalMedia, ExternalPlaybackError> {
        ersatzrs_infra::external_json::playback::resolve(
            &self.pool,
            occurrence,
            &FfprobeExtractor::new(ersatzrs_ffmpeg::ffprobe_path()),
            deadline,
            cancellation,
        )
        .await
    }
}
