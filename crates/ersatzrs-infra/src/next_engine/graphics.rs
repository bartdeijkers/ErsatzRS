//! Canvas publication separates stable occurrence identity from process credentials.

use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::{Channel, ChannelWatermarkMode, FFmpegProfileVideoFormat};
use ersatzrs_time::{DateTime, TimeDelta, Utc};
use serde::Serialize;

use crate::{
    db::DbPool,
    playback::{self, ResolvedPlaybackGraphicsElement, ResolvedPlaybackWatermark},
};

use super::{canvas::CanvasBinding, media::MediaRelay, protocol, schedule::ScheduledMedia};

#[path = "graphics_region.rs"]
mod region;

/// Pure publication metadata participates in validation; credentials and the
/// current process UUID are installed only after that validation succeeds.
#[derive(Clone, Serialize)]
pub(crate) struct CanvasProjection {
    binding: CanvasBinding,
    hint: protocol::ProbeHint,
}

pub(super) fn enabled(profile: &playback::PlaybackProfile) -> bool {
    profile.profile.video_format != FFmpegProfileVideoFormat::Copy
}

pub(super) async fn select_fallback(
    pool: &DbPool,
    channel: &Channel,
    item: &ersatzrs_domain::PlayoutItem,
    profile: &playback::PlaybackProfile,
) -> Result<(
    Vec<ResolvedPlaybackWatermark>,
    Vec<ResolvedPlaybackGraphicsElement>,
)> {
    if !enabled(profile) {
        return Ok((Vec::new(), Vec::new()));
    }
    let selection_time = crate::channel_playout::ChannelPlayoutContext::for_channel(channel)
        .source_time(item.start)?;
    Ok((
        playback::select_fallback_watermarks(pool, channel, item, selection_time).await?,
        playback::select_fallback_graphics(pool, channel, item, selection_time).await?,
    ))
}

impl CanvasProjection {
    pub(super) fn publish(
        &self,
        relay: &MediaRelay,
        session: Option<uuid::Uuid>,
        start: DateTime<Utc>,
    ) -> Result<protocol::Watermark> {
        let mut binding = self.binding.clone();
        if start < binding.start || start >= binding.finish {
            return Err(unavailable());
        }
        binding.playout_start = (start != binding.start).then_some(start);
        binding.session = session;
        // Expiry is renewed only after immutable projection validation; it is
        // part of the fingerprint and must not drift during a second snapshot.
        if session.is_some() {
            binding.expires = super::troubleshooting::callback_expiry(binding.finish)?;
        }
        if binding.item == 0 && session.is_none() {
            return Err(unavailable());
        }
        Ok(protocol::Watermark {
            layout: binding.region.map(|region| protocol::CanvasLayout::Region {
                origin: protocol::CanvasPosition {
                    x: region.x,
                    y: region.y,
                },
            }),
            source: relay.canvas_source(&binding, self.hint.clone())?,
            kind: Some(protocol::GraphicsLayerKind::Canvas),
            location: protocol::WatermarkLocation::TopLeft,
            stream_index: Some(0),
            timing: None,
            within_source_content: None,
            width_percent: None,
            horizontal_margin_percent: None,
            vertical_margin_percent: None,
            opacity_percent: None,
        })
    }
}

/// Upstream row146 composites all selected watermarks and graphics in one
/// output-sized canvas. Mutable templates and assets are read at callback time.
pub(super) async fn project(
    pool: &DbPool,
    channel: &Channel,
    media: &ScheduledMedia,
    profile: &playback::PlaybackProfile,
    projected: &mut protocol::PlayoutItem,
    watermarks: &[ResolvedPlaybackWatermark],
    graphics: &[ResolvedPlaybackGraphicsElement],
) -> Result<Option<Box<CanvasProjection>>> {
    // Upstream PlayoutItemConverter never overlays copied video: an overlay
    // would force Next to transcode every item despite the selected copy mode.
    if !enabled(profile) {
        projected.graphics.clear();
        projected.watermark = None;
        return Ok(None);
    }
    let resolution = &profile.resolution;
    let ticker = ticker_enabled(pool, channel.id, media).await?;
    let has_watermarks = watermarks
        .iter()
        .any(|selected| selected.watermark.mode != ChannelWatermarkMode::None);
    if !ticker && graphics.is_empty() && !has_watermarks {
        return Ok(None);
    }
    if !ticker
        && graphics.is_empty()
        && watermarks.iter().all(|selected| {
            matches!(
                selected.watermark.mode,
                ChannelWatermarkMode::None
                    | ChannelWatermarkMode::Permanent
                    | ChannelWatermarkMode::Intermittent
            )
        })
    {
        projected.graphics = super::watermark::project(watermarks)?;
        for layer in &mut projected.graphics {
            layer.kind = Some(protocol::GraphicsLayerKind::Media);
        }
        return Ok(None);
    }
    let width = u32::try_from(resolution.width)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(unavailable)?;
    let height = u32::try_from(resolution.height)
        .ok()
        .filter(|value| *value > 0)
        .ok_or_else(unavailable)?;
    let generated = super::selection::has_generated_video(pool, media.media_version_id).await?;
    let index = if generated {
        None
    } else {
        projected
            .tracks
            .as_ref()
            .and_then(|tracks| tracks.video.as_ref())
            .and_then(|video| video.stream_index)
            .map(i32::try_from)
            .transpose()
            .map_err(|_| unavailable())?
    };
    let video = if generated {
        None
    } else {
        super::selection::source_video(pool, media.media_version_id, index).await?
    };
    let frame = ersatzrs_ffmpeg::FrameSize::new(width, height);
    let content = match profile.profile.scaling_behavior {
        ersatzrs_domain::ScalingBehavior::ScaleAndPad if !generated => video
            .as_ref()
            .and_then(|video| video.square_pixel_frame_size(frame)),
        _ => Some(frame),
    };
    let region = if ticker && graphics.is_empty() && !has_watermarks {
        // An unpublished candidate can select a different repertoire. A packaged
        // or channel-selected presentation can occupy any part of the picture.
        let full: bool = sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM JukeboxViewerBinding WHERE ChannelId=? AND (CatalogueGraphicId IS NOT NULL OR RequestGraphicId IS NOT NULL OR ShowRequestQr)) OR EXISTS(SELECT 1 FROM AddonInstallation WHERE Enabled=1 AND json_valid(ManifestJson) AND json_type(ManifestJson,'$.jukebox_graphics')='object') OR EXISTS(SELECT 1 FROM JukeboxTickerGraphic t JOIN GraphicsElement g ON g.Id=t.GraphicsElementId WHERE instr(g.Config->>'$.template','; JukeboxPages:')>0)")
            .bind(channel.id).fetch_one(pool).await.map_err(|_|unavailable())?;
        if full {
            None
        } else {
            Some(playback::jukebox_ticker::region(frame))
        }
    } else if !ticker && graphics.is_empty() {
        region::measure(watermarks, frame, content).await
    } else {
        None
    };
    let expires = media
        .item
        .finish
        .checked_add_signed(TimeDelta::hours(2))
        .ok_or_else(unavailable)?;
    Ok(Some(Box::new(CanvasProjection {
        binding: CanvasBinding {
            region,
            video_stream_index: index,
            ..CanvasBinding::new(channel.id, media, expires)
        },
        hint: canvas_hint(
            region.map_or(width, |region| region.width),
            region.map_or(height, |region| region.height),
            video
                .and_then(|video| video.frame_rate)
                .map(ersatzrs_ffmpeg::FrameRate::r_frame_rate),
        ),
    })))
}

async fn ticker_enabled(pool: &DbPool, channel_id: i64, media: &ScheduledMedia) -> Result<bool> {
    // A staged build owns its new schedule inside an uncommitted transaction.
    if let Some(candidate) = &media.candidate_overlays {
        return Ok(candidate.jukebox_ticker);
    }
    crate::jukebox_viewer::ticker_enabled_at(pool, channel_id, media.item.start)
        .await
        .map_err(|_| {
            RepositoryError::unavailable("Next graphics projection", "jukebox edition unavailable")
        })
}

fn canvas_hint(width: u32, height: u32, frame_rate: Option<String>) -> protocol::ProbeHint {
    protocol::ProbeHint {
        single_use: None,
        format_name: Some("nut".into()),
        duration_ms: None,
        audio: Vec::new(),
        subtitle: Vec::new(),
        video: vec![protocol::VideoProbeHint {
            source_frame_cut: None,
            codec: "ffv1".into(),
            width,
            height,
            pix_fmt: "bgra".into(),
            stream_index: 0,
            frame_rate,
            profile: None,
            field_order: None,
            sample_aspect_ratio: Some("1:1".into()),
            display_aspect_ratio: None,
            color_range: None,
            color_space: None,
            color_transfer: None,
            color_primaries: None,
            dv_profile: None,
            has_hdr10_metadata: None,
            rotation: None,
        }],
    }
}

fn unavailable() -> RepositoryError {
    RepositoryError::unavailable("Next graphics projection", "canvas occurrence is invalid")
}

#[cfg(test)]
#[path = "graphics_tests.rs"]
mod tests;
