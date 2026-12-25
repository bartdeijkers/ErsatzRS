//! Read projections shared by XMLTV, M3U and HLS.

use super::Result;
use crate::xmltv::XmltvProgramme;
use async_trait::async_trait;
use ersatzrs_domain::{FFmpegProfileAudioFormat, FFmpegProfileVideoFormat};
use ersatzrs_time::{DateTime, Utc};
use std::collections::HashMap;

/// Streaming specs for the multi-variant HLS playlist and `tvc-stream-*codec`
/// tags on the channels M3U.
///
/// Ports the subset of `GetChannelStreamingSpecsHandler` that the playlist
/// endpoints consume: video/audio format, output resolution, and bitrate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelStreamingSpec {
    pub video_format: FFmpegProfileVideoFormat,
    pub audio_format: FFmpegProfileAudioFormat,
    pub width: i32,
    pub height: i32,
    pub video_bitrate: i32,
    pub audio_bitrate: i32,
}

/// Keep the independently fallible listing reads separate so optional
/// logos and codec tags cannot make a channel or programme disappear.
#[async_trait]
pub trait ChannelListingRepository: Send + Sync {
    async fn streaming_specs(&self) -> Result<HashMap<i64, ChannelStreamingSpec>>;
    async fn streaming_spec(&self, channel_id: i64) -> Result<Option<ChannelStreamingSpec>>;
    async fn logo_paths(&self) -> Result<HashMap<i64, String>>;
    async fn programmes(
        &self,
        start: DateTime<Utc>,
        finish: DateTime<Utc>,
    ) -> Result<Vec<XmltvProgramme>>;
}
