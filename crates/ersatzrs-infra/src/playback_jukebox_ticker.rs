//! Published jukebox request codes on a narrow broadcast graphics layer.
use std::{fmt::Write as _, path::Path};

use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::{WatermarkLocation, WatermarkSize};
use ersatzrs_ffmpeg::{
    subtitles_filter, CanvasRegion, FrameSize, GraphicsPipelineOverlay, InputFile, WatermarkOverlay,
};

use super::PlaybackGraphicsRenderContext;
use crate::{
    db::DbPool, file_system_layout::fonts_cache_folder, jukebox_viewer::published_catalog_at,
};

const SLOT_SECONDS: usize = 8;
const TOP_LAYER: i32 = i32::MAX;

pub(crate) fn region(frame: FrameSize) -> CanvasRegion {
    let height = (frame.height / 14)
        .max(2)
        .next_multiple_of(2)
        .min(frame.height);
    CanvasRegion {
        x: 0,
        y: frame.height - height,
        width: frame.width,
        height,
    }
}

pub(super) async fn render(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
) -> Result<Option<GraphicsPipelineOverlay>> {
    let Some(edition) = published_catalog_at(pool, context.channel_id, context.render_time)
        .await
        .map_err(|_| RepositoryError::unavailable("jukebox ticker", "catalogue unavailable"))?
    else {
        return Ok(None);
    };
    if edition.entries.is_empty() {
        return Ok(None);
    }

    if edition.entries.len() > 999 {
        return Err(RepositoryError::unavailable(
            "jukebox ticker",
            "catalogue exceeds the code range",
        ));
    }
    let cycle_seconds = edition.entries.len() * SLOT_SECONDS;
    let script = script(edition.entries.iter().map(|entry| {
        (
            entry.code.as_str(),
            entry.title.as_str(),
            entry.artist.as_str(),
        )
    }));
    let file = directory.join("jukebox-ticker.ass");
    tokio::fs::create_dir_all(directory).await.map_err(|_| {
        RepositoryError::unavailable("jukebox ticker", "graphics directory unavailable")
    })?;
    tokio::fs::write(&file, script)
        .await
        .map_err(|_| RepositoryError::unavailable("jukebox ticker", "graphics file unavailable"))?;
    let band = region(context.frame_size);
    let rate = context.frame_rate.as_ref().map_or_else(
        || "25/1".into(),
        ersatzrs_ffmpeg::GraphicsFrameRate::r_frame_rate,
    );
    let period_ms = i64::try_from(cycle_seconds * 1000)
        .map_err(|_| RepositoryError::unavailable("jukebox ticker", "invalid period"))?;
    let phase_ms = context.render_time.timestamp_millis().rem_euclid(period_ms);
    let input = lavfi_input(
        &file,
        &fonts_cache_folder(),
        band,
        &rate,
        phase_ms,
        cycle_seconds,
    );
    Ok(Some(overlay(input)))
}

fn overlay(input: String) -> GraphicsPipelineOverlay {
    GraphicsPipelineOverlay::native_image(
        TOP_LAYER,
        InputFile::graphics_subtitle(input),
        WatermarkOverlay {
            location: WatermarkLocation::BottomLeft,
            size: WatermarkSize::ActualSize,
            horizontal_margin_percent: 0.0,
            vertical_margin_percent: 0.0,
            z_index: TOP_LAYER,
            ..Default::default()
        },
    )
}

// Only the generated constant-rate strip loops. Restore its linear frame timestamps
// after libass so the main media timeline, audio and mux clocks stay untouched.
fn lavfi_input(
    file: &Path,
    fonts: &Path,
    band: CanvasRegion,
    rate: &str,
    phase_ms: i64,
    cycle_seconds: usize,
) -> String {
    let subtitles = subtitles_filter(&file.to_string_lossy(), Some(&fonts.to_string_lossy()));
    format!("color=c=0x11151c@0.9:s={}x{}:r={rate},format=rgba,settb=AVTB,setpts='mod(PTS+{phase_ms}*1000,{cycle_seconds}/TB)',{subtitles}:alpha=1,setpts=N/(FRAME_RATE*TB)", band.width, band.height)
}

// Catalogue text is data in the last ASS field. Remove physical line boundaries
// and replace ASS override syntax with literal, visually equivalent glyphs.
fn label(value: &str, limit: usize) -> String {
    value
        .trim()
        .chars()
        .take(limit)
        .map(|c| match c {
            '{' => '｛',
            '}' => '｝',
            '\\' => '＼',
            '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect()
}

fn clock(seconds: usize) -> String {
    format!(
        "{}:{:02}:{:02}.00",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60
    )
}

fn script<'a>(entries: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> String {
    let mut result = String::from(include_str!("jukebox_ticker_header.ass"));
    for (index, (code, title, artist)) in entries.enumerate() {
        let start = clock(index * SLOT_SECONDS);
        let end = clock((index + 1) * SLOT_SECONDS);
        let code = label(code, 3);
        let title = label(title, 80);
        let artist = label(artist, 48);
        let separator = if artist.is_empty() { "" } else { "  —  " };
        let columns = title
            .chars()
            .chain(separator.chars())
            .chain(artist.chars())
            .map(|c| if c.is_ascii() { 23 } else { 39 })
            .sum::<i32>();
        let end_x = 155 - (columns - 1100).max(0);
        // Reserve the left edge for the request code while the title and artist
        // crawl from right to left inside their own clipping rectangle.
        let _ = writeln!(
            result,
            r"Dialogue: 1,{start},{end},Code,,0,0,0,,{{\an4\pos(30,32)}}{code}"
        );
        let _ = writeln!(
            result,
            r"Dialogue: 0,{start},{end},Title,,0,0,0,,{{\an4\clip(155,0,1280,64)\move(260,32,{end_x},32,0,7200)}}{title}{separator}{artist}"
        );
    }
    result
}

#[cfg(test)]
#[path = "playback_jukebox_ticker_tests.rs"]
mod tests;
