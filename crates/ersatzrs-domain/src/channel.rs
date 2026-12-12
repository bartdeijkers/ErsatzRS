use ersatzrs_time::Duration;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{EntityId, FFmpegProfile, FillerPreset, GraphicsElement, StreamingMode};

/// Channel numbers are decimal digits with an optional one- or two-digit subchannel.
/// Form handlers normalize whitespace before checking the number.
#[must_use]
pub fn is_valid_channel_number(value: &str) -> bool {
    let mut parts = value.split('.');
    let Some(main) = parts.next() else {
        return false;
    };
    if main.is_empty() || !main.chars().all(|character| character.is_ascii_digit()) {
        return false;
    }
    parts.next().is_none_or(|subchannel| {
        !subchannel.is_empty()
            && subchannel.len() <= 2
            && subchannel
                .chars()
                .all(|character| character.is_ascii_digit())
            && parts.next().is_none()
    })
}

/// Persisted channel engine selection, matching upstream Legacy=0 and Next=1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum StreamingEngine {
    #[default]
    Legacy,
    Next,
}

/// Explicit delivery of selected source teletext captions on a native output channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[repr(i32)]
pub enum SourceTeletextCaptionDelivery {
    #[default]
    Burn = 0,
    DvbSubtitles = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("Invalid source teletext caption delivery")]
pub struct InvalidSourceTeletextCaptionDelivery;

impl TryFrom<i32> for SourceTeletextCaptionDelivery {
    type Error = InvalidSourceTeletextCaptionDelivery;

    fn try_from(value: i32) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(Self::Burn),
            1 => Ok(Self::DvbSubtitles),
            _ => Err(InvalidSourceTeletextCaptionDelivery),
        }
    }
}

/// Output-channel identity, independent of reused database IDs or mirror sources.
#[must_use]
pub fn channel_source_teletext_delivery_key(channel: &Uuid) -> String {
    format!("channel.{channel}.source_caption_delivery")
}

/// Persisted Next text-subtitle treatment, matching upstream Burn=0 and Convert=1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum NextEngineTextSubtitleMode {
    #[default]
    Burn,
    Convert,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelIdleBehavior {
    #[default]
    StopOnDisconnect,
    KeepRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelMusicVideoCreditsMode {
    #[default]
    None,
    GenerateSubtitles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelPlayoutMode {
    #[default]
    Continuous,
    OnDemand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelPlayoutSource {
    #[default]
    Generated,
    Mirror,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelSongVideoMode {
    #[default]
    Default,
    WithProgress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelStreamSelectorMode {
    #[default]
    Default,
    Custom,
    Troubleshooting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelSubtitleMode {
    #[default]
    None,
    Forced,
    Default,
    Any,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelTranscodeMode {
    #[default]
    OnDemand,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelWatermarkMode {
    #[default]
    None,
    Permanent,
    Intermittent,
    OpacityExpression,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ChannelWatermarkImageSource {
    #[default]
    Custom,
    ChannelLogo,
    Resource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WatermarkLocation {
    #[default]
    BottomRight,
    BottomLeft,
    TopRight,
    TopLeft,
    TopMiddle,
    RightMiddle,
    BottomMiddle,
    LeftMiddle,
    MiddleCenter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum WatermarkSize {
    #[default]
    Scaled,
    ActualSize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Channel {
    pub id: EntityId,
    pub unique_id: Uuid,
    pub number: String,
    pub sort_number: f64,
    pub name: String,
    pub group: Option<String>,
    pub categories: Option<String>,
    pub ffmpeg_profile_id: EntityId,
    pub ffmpeg_profile: Option<FFmpegProfile>,
    pub slug_seconds: Option<f64>,
    pub watermark_id: Option<EntityId>,
    pub fallback_filler_id: Option<EntityId>,
    pub fallback_filler: Option<FillerPreset>,
    #[serde(default)]
    pub streaming_engine: StreamingEngine,
    #[serde(default)]
    pub next_engine_text_subtitle_mode: NextEngineTextSubtitleMode,
    pub streaming_mode: StreamingMode,
    pub playout_ids: Vec<EntityId>,
    pub artwork_ids: Vec<EntityId>,
    pub stream_selector_mode: ChannelStreamSelectorMode,
    pub stream_selector: Option<String>,
    pub preferred_audio_language_code: Option<String>,
    pub preferred_audio_title: Option<String>,
    pub preferred_subtitle_language_code: Option<String>,
    pub subtitle_mode: ChannelSubtitleMode,
    pub music_video_credits_mode: ChannelMusicVideoCreditsMode,
    pub music_video_credits_template: Option<String>,
    pub song_video_mode: ChannelSongVideoMode,
    pub playout_source: ChannelPlayoutSource,
    pub playout_mode: ChannelPlayoutMode,
    pub mirror_source_channel_id: Option<EntityId>,
    pub playout_offset: Option<Duration>,
    pub transcode_mode: ChannelTranscodeMode,
    pub idle_behavior: ChannelIdleBehavior,
    pub is_enabled: bool,
    #[serde(default)]
    pub teletext_enabled: bool,
    pub show_in_epg: bool,
}

impl Channel {
    pub const NUMBER_PATTERN: &'static str = r"^[0-9]+(\.[0-9]{1,2})?$";

    #[must_use]
    pub fn new(unique_id: Uuid) -> Self {
        Self {
            unique_id,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn web_encoded_name(&self) -> String {
        urlencoding::encode(&self.name).into_owned()
    }
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            id: 0,
            unique_id: Uuid::nil(),
            number: String::new(),
            sort_number: 0.0,
            name: String::new(),
            group: None,
            categories: None,
            ffmpeg_profile_id: 0,
            ffmpeg_profile: None,
            slug_seconds: None,
            watermark_id: None,
            fallback_filler_id: None,
            fallback_filler: None,
            streaming_engine: StreamingEngine::default(),
            next_engine_text_subtitle_mode: NextEngineTextSubtitleMode::default(),
            streaming_mode: StreamingMode::default(),
            playout_ids: Vec::new(),
            artwork_ids: Vec::new(),
            stream_selector_mode: ChannelStreamSelectorMode::default(),
            stream_selector: None,
            preferred_audio_language_code: None,
            preferred_audio_title: None,
            preferred_subtitle_language_code: None,
            subtitle_mode: ChannelSubtitleMode::default(),
            music_video_credits_mode: ChannelMusicVideoCreditsMode::default(),
            music_video_credits_template: None,
            song_video_mode: ChannelSongVideoMode::default(),
            playout_source: ChannelPlayoutSource::default(),
            playout_mode: ChannelPlayoutMode::default(),
            mirror_source_channel_id: None,
            playout_offset: None,
            transcode_mode: ChannelTranscodeMode::default(),
            idle_behavior: ChannelIdleBehavior::default(),
            is_enabled: true,
            teletext_enabled: false,
            show_in_epg: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelWatermark {
    pub id: EntityId,
    pub name: String,
    pub mode: ChannelWatermarkMode,
    pub image_source: ChannelWatermarkImageSource,
    pub image: Option<String>,
    pub original_content_type: Option<String>,
    pub location: WatermarkLocation,
    pub size: WatermarkSize,
    pub width_percent: f64,
    pub horizontal_margin_percent: f64,
    pub vertical_margin_percent: f64,
    pub frequency_minutes: i32,
    pub duration_seconds: i32,
    pub opacity: i32,
    pub place_within_source_content: bool,
    pub opacity_expression: Option<String>,
    pub z_index: i32,
}

impl Default for ChannelWatermark {
    fn default() -> Self {
        Self {
            id: 0,
            name: String::new(),
            mode: ChannelWatermarkMode::default(),
            image_source: ChannelWatermarkImageSource::default(),
            image: None,
            original_content_type: None,
            location: WatermarkLocation::default(),
            size: WatermarkSize::default(),
            width_percent: 10.0,
            horizontal_margin_percent: 0.0,
            vertical_margin_percent: 0.0,
            frequency_minutes: 0,
            duration_seconds: 0,
            opacity: 100,
            place_within_source_content: false,
            opacity_expression: None,
            z_index: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PlayoutItemWatermark {
    pub playout_item_id: EntityId,
    pub watermark_id: EntityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProgramScheduleItemWatermark {
    pub program_schedule_item_id: EntityId,
    pub watermark_id: EntityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct BlockItemWatermark {
    pub block_item_id: EntityId,
    pub watermark_id: EntityId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DecoWatermark {
    pub deco_id: EntityId,
    pub watermark_id: EntityId,
}

// `Eq` is intentionally omitted: `GraphicsElement` now carries floating-point fields
// (margins, scale) and no longer implements `Eq`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct WatermarkGraphicsState {
    pub watermark_ids: Vec<EntityId>,
    pub graphics_elements: Vec<GraphicsElement>,
}

#[cfg(test)]
mod next_engine_text_subtitle_tests {
    use super::{Channel, NextEngineTextSubtitleMode};

    #[test]
    fn channel_next_engine_text_subtitle_mode_defaults_burn_for_legacy_serialized_channels() {
        let mut serialized = serde_json::to_value(Channel::default()).unwrap();
        serialized
            .as_object_mut()
            .unwrap()
            .remove("next_engine_text_subtitle_mode");
        let restored: Channel = serde_json::from_value(serialized).unwrap();
        assert_eq!(
            restored.next_engine_text_subtitle_mode,
            NextEngineTextSubtitleMode::Burn
        );
        let channel = Channel {
            next_engine_text_subtitle_mode: NextEngineTextSubtitleMode::Convert,
            ..Channel::default()
        };
        let restored: Channel =
            serde_json::from_str(&serde_json::to_string(&channel).unwrap()).unwrap();
        assert_eq!(
            restored.next_engine_text_subtitle_mode,
            NextEngineTextSubtitleMode::Convert
        );
    }
}
