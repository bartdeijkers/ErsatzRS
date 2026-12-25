//! Native audio, subtitle and source-caption selection.
use super::NativePlayback;
use ersatzrs_core::locking::EntityLocker;
use ersatzrs_core::{
    addon_media_list_playback::AddonMediaListPlaybackTimelinePlan, repositories::Result,
};
use ersatzrs_domain::{
    Channel, ChannelStreamSelectorMode, ChannelSubtitleMode, EntityId, Resolution,
    SourceTeletextCaptionDelivery, StreamingMode,
};
use ersatzrs_ffmpeg::SourceAudioStream;
use ersatzrs_infra::playback::source_teletext::runtime::{self, SourceTeletextPlaybackInterval};
use ersatzrs_infra::{
    audio_script::AudioScriptPreferences,
    external_json::{
        playback::ResolvedExternalMedia,
        subtitles::{PreparationError, PreparedSubtitle},
    },
    ffmpeg_config::PlaybackLanguagePreferences,
    playback::{
        source_teletext::{NativePlaybackSubtitle, QualifiedSourceCaption},
        transient::{TrackSelectionPolicy, TransientPlaybackTracks},
        CustomStreamSelection, PlaybackSubtitle,
    },
    remote_stream::{PreparedNativeCaptionPlayback, RemoteStreamCommand, ResolvedRemoteStream},
};
use ersatzrs_time::{DateTime, Utc};
use std::path::Path;
use tokio::time::Instant;

pub(crate) struct SourceCaptions<'a> {
    pub(crate) locker: &'a EntityLocker,
    pub(crate) media_item_id: Option<i64>,
    pub(crate) media_version_id: Option<i64>,
    pub(crate) media_file_id: Option<i64>,
    pub(crate) original_path: &'a str,
    pub(crate) resolved_path: &'a str,
    pub(crate) languages: &'a [String],
    pub(crate) subtitle_mode: ChannelSubtitleMode,
    pub(crate) streaming_mode: StreamingMode,
    pub(crate) source_teletext_delivery: SourceTeletextCaptionDelivery,
    /// Actual finite media-relative request, not source-clock qualification.
    pub(crate) playback_interval: Option<SourceTeletextPlaybackInterval>,
    pub(crate) deadline: Instant,
}

impl NativePlayback {
    pub(crate) async fn source_captions(
        &self,
        request: SourceCaptions<'_>,
    ) -> Result<Option<runtime::Selection>> {
        runtime::select(runtime::RuntimeSelectionContext {
            pool: &self.pool,
            locker: request.locker,
            media_item_id: request.media_item_id,
            media_version_id: request.media_version_id,
            media_file_id: request.media_file_id,
            original_path: request.original_path,
            resolved_path: request.resolved_path,
            languages: request.languages,
            subtitle_mode: request.subtitle_mode,
            streaming_mode: request.streaming_mode,
            source_teletext_delivery: request.source_teletext_delivery,
            playback_interval: request.playback_interval,
            deadline: request.deadline,
        })
        .await
    }

    pub(crate) async fn transient_subtitle(
        &self,
        tracks: &TransientPlaybackTracks,
        languages: &[String],
        mode: ChannelSubtitleMode,
        policy: TrackSelectionPolicy,
    ) -> Result<Option<PlaybackSubtitle>> {
        tracks
            .select_subtitle(&self.pool, languages, mode, policy)
            .await
    }

    pub(crate) async fn language_preferences(&self) -> Result<PlaybackLanguagePreferences> {
        ersatzrs_infra::ffmpeg_config::playback_language_preferences(&self.pool).await
    }

    pub(crate) async fn scripted_audio(
        &self,
        channel: &Channel,
        media_item_id: i64,
        media_version_id: i64,
        preferences: AudioScriptPreferences<'_>,
        audio: &[SourceAudioStream],
    ) -> Option<usize> {
        ersatzrs_infra::audio_script::select(
            &self.pool,
            channel,
            media_item_id,
            media_version_id,
            preferences,
            audio,
        )
        .await
    }

    pub(crate) async fn custom_streams(
        &self,
        media_version_id: i64,
        media_item_id: i64,
        channel: &Channel,
        content_start_time: DateTime<Utc>,
        streaming_mode: StreamingMode,
    ) -> Result<Option<CustomStreamSelection>> {
        if channel.stream_selector_mode != ChannelStreamSelectorMode::Custom
            || channel
                .stream_selector
                .as_deref()
                .is_none_or(|selector| selector.trim().is_empty())
        {
            return Ok(None);
        }

        ersatzrs_infra::playback::select_custom_playback_streams(
            &self.pool,
            media_version_id,
            media_item_id,
            channel,
            content_start_time,
            streaming_mode,
        )
        .await
    }

    pub(crate) async fn subtitle(
        &self,
        media_item_id: i64,
        preferred_languages: &[String],
        subtitle_mode: ChannelSubtitleMode,
        streaming_mode: StreamingMode,
    ) -> Result<Option<PlaybackSubtitle>> {
        ersatzrs_infra::playback::select_playback_subtitle(
            &self.pool,
            media_item_id,
            preferred_languages,
            subtitle_mode,
            streaming_mode,
        )
        .await
    }

    pub(crate) async fn pinned_subtitle(
        &self,
        media_item_id: i64,
        media_version_id: i64,
        stream_index: i32,
        streaming_mode: StreamingMode,
    ) -> Result<PlaybackSubtitle> {
        ersatzrs_infra::playback::select_pinned_playback_subtitle(
            &self.pool,
            media_item_id,
            media_version_id,
            stream_index,
            streaming_mode,
        )
        .await
    }

    pub(crate) async fn native_subtitle(
        &self,
        media_item_id: i64,
        media_version_id: i64,
        preferred_languages: &[String],
        subtitle_mode: ChannelSubtitleMode,
        streaming_mode: StreamingMode,
        qualified: &[QualifiedSourceCaption],
    ) -> Result<Option<NativePlaybackSubtitle>> {
        ersatzrs_infra::playback::source_teletext::select_native_playback_subtitle_for_version(
            &self.pool,
            media_item_id,
            media_version_id,
            preferred_languages,
            subtitle_mode,
            streaming_mode,
            qualified,
        )
        .await
    }

    pub(crate) async fn caption_delivery(
        &self,
        channel_id: EntityId,
    ) -> Result<SourceTeletextCaptionDelivery> {
        ersatzrs_infra::source_teletext_delivery::load_channel_source_teletext_delivery(
            &self.pool, channel_id,
        )
        .await
    }

    pub(crate) async fn live_command(
        &self,
        item: i64,
        version: i64,
        stream: Option<&ResolvedRemoteStream>,
        capabilities: &ersatzrs_ffmpeg::FfmpegCapabilityReport,
    ) -> Result<Option<RemoteStreamCommand>> {
        ersatzrs_infra::remote_stream::native_live_caption_command(
            &self.pool,
            item,
            version,
            stream,
            capabilities,
        )
        .await
    }

    pub(crate) async fn live_tracks(
        &self,
        playback: &PreparedNativeCaptionPlayback,
        channel_id: i64,
        capabilities: &ersatzrs_ffmpeg::FfmpegCapabilityReport,
    ) -> Result<TransientPlaybackTracks> {
        ersatzrs_infra::remote_stream::native_live_caption_tracks(
            playback,
            &self.pool,
            channel_id,
            capabilities,
        )
        .await
    }

    pub(crate) async fn provider_subtitle(
        &self,
        subtitle: &PlaybackSubtitle,
        cache: &Path,
    ) -> Result<PlaybackSubtitle> {
        ersatzrs_infra::provider_subtitles::prepare(&self.pool, subtitle, cache).await
    }

    pub(crate) async fn retained_subtitle(
        &self,
        media_item_id: i64,
        subtitle: &PlaybackSubtitle,
        plan: &AddonMediaListPlaybackTimelinePlan,
        programme_seek: std::time::Duration,
    ) -> Result<Option<ersatzrs_ffmpeg::InputFile>> {
        ersatzrs_infra::addon_media_list_subtitle_playback::prepare_retained_subtitle_input(
            &self.pool,
            media_item_id,
            subtitle,
            plan,
            programme_seek,
        )
        .await
    }

    pub(crate) async fn credits(
        &self,
        media_item_id: i64,
        channel: &Channel,
        resolution: &Resolution,
        stream_seek_seconds: i64,
    ) -> Result<Option<PlaybackSubtitle>> {
        ersatzrs_infra::music_video_credits::generate_music_video_credits_subtitle(
            &self.pool,
            media_item_id,
            channel,
            resolution,
            stream_seek_seconds,
        )
        .await
    }

    pub(crate) async fn external_policy(
        &self,
        mode: StreamingMode,
        media: &ResolvedExternalMedia,
    ) -> Result<TrackSelectionPolicy> {
        ersatzrs_infra::external_json::native::policy(&self.pool, mode, media).await
    }

    pub(crate) async fn external_subtitle(
        &self,
        media: &ResolvedExternalMedia,
        path: &str,
        selected: PlaybackSubtitle,
        mode: StreamingMode,
        deadline: tokio::time::Instant,
    ) -> std::result::Result<(PlaybackSubtitle, Option<PreparedSubtitle>), PreparationError> {
        ersatzrs_infra::external_json::native::prepare_subtitle(
            &self.pool, media, path, selected, mode, deadline,
        )
        .await
    }
}
