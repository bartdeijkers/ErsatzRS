//! Published jukebox request codes on a narrow broadcast graphics layer.
use std::{fmt::Write as _, num::NonZeroU32, path::Path};

use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::{WatermarkLocation, WatermarkSize};
use ersatzrs_ffmpeg::{
    subtitles_filter, CanvasRegion, DrawtextAlignment, DrawtextExpansion, DrawtextFilterBuilder,
    DrawtextFont, DrawtextHorizontalAlignment, DrawtextTextSource, DrawtextVerticalAlignment,
    FrameSize, GraphicsPipelineOverlay, InputFile, WatermarkOverlay,
};
use ersatzrs_time::Utc;

use super::{PlaybackGraphicsRenderContext, ResolvedPlaybackGraphicsElement};
use crate::{
    db::DbPool,
    dynamic_text::DynamicTextController,
    file_system_layout::fonts_cache_folder,
    jukebox_viewer::{on_air_code, ticker_source, TickerSource},
};

const SCREEN: i32 = 1280;
const SPEED: i32 = 60;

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

pub(super) struct RenderedTicker {
    pub id: i64,
    pub overlay: GraphicsPipelineOverlay,
    pub notice: Option<DynamicTextController>,
}

pub(super) async fn render(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
    graphics: &[ResolvedPlaybackGraphicsElement],
) -> Result<Option<RenderedTicker>> {
    let source = ticker_source(pool, context.channel_id, context.render_time)
        .await
        .map_err(|error| RepositoryError::unavailable("jukebox ticker", error.to_string()))?;
    let (collection, id, template, z_index, events, cycle_cs) = if let Some(TickerSource {
        collection_id,
        edition,
        element_id: id,
        mut template,
        mut z_index,
    }) = source
    {
        if edition.entries.is_empty() {
            return Ok(None);
        }
        if let Some(draft) = graphics.iter().find(|g| g.element.id == id) {
            let ersatzrs_domain::GraphicsElementConfig::Subtitle(config) = &draft.element.config
            else {
                return Ok(None);
            };
            template = config.template.clone().unwrap_or_default();
            z_index = draft.element.z_index;
        }
        let (events, cycle) = crawl(
            edition
                .entries
                .iter()
                .map(|e| (e.code.as_str(), e.title.as_str(), e.artist.as_str())),
        )?;
        (Some(collection_id), id, template, z_index, events, cycle)
    } else if context.channel_id == 0 {
        let Some((draft, template)) = preview_template(graphics) else {
            return Ok(None);
        };
        let (events, cycle) = crawl([("001", "Sample title", "Sample artist")].into_iter())?;
        (
            None,
            draft.element.id,
            template.into(),
            draft.element.z_index,
            events,
            cycle,
        )
    } else {
        return Ok(None);
    };
    let mut variables = crate::graphics_template::graphics_template_variables(
        pool,
        &super::graphics_variable_context(context),
        0,
        None,
    )
    .await?;
    variables["JukeboxCrawl"] = events.into();
    let script =
        crate::graphics_template::render_subtitle_graphics_source(&template, &variables).await?;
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
    let period_ms = i64::from(cycle_cs) * 10;
    let phase_ms = context.render_time.timestamp_millis().rem_euclid(period_ms);
    let fonts = fonts_cache_folder();
    let crawl = lavfi_input(&file, &fonts, band, &rate, phase_ms, period_ms);
    let notice = collection
        .map(|collection| start_notice(pool, context.channel_id, collection, id, directory))
        .transpose()?;
    let input = match &notice {
        Some(notice) => InputFile::graphics_subtitle(notice_input(
            &crawl,
            notice.text_file(),
            &fonts,
            band,
            &rate,
        ))
        .with_input_options(["-readrate", "1"]),
        None => InputFile::graphics_subtitle(crawl),
    };
    Ok(Some(RenderedTicker {
        id,
        overlay: overlay(input, z_index),
        notice,
    }))
}

// The isolated graphics editor has no channel or published repertoire.
fn preview_template(
    graphics: &[ResolvedPlaybackGraphicsElement],
) -> Option<(&ResolvedPlaybackGraphicsElement, &str)> {
    graphics.iter().find_map(|draft| {
        let ersatzrs_domain::GraphicsElementConfig::Subtitle(config) = &draft.element.config else {
            return None;
        };
        let template = config.template.as_ref()?.trim_start();
        (template.starts_with("[Script Info]") && template.contains("{{ JukeboxCrawl }}"))
            .then_some((draft, template))
    })
}

fn start_notice(
    pool: &DbPool,
    channel: i64,
    collection: i64,
    id: i64,
    directory: &Path,
) -> Result<DynamicTextController> {
    let pool = pool.clone();
    DynamicTextController::start_live(id, directory.join("jukebox-on-air-code.txt"), move || {
        let pool = pool.clone();
        async move {
            match on_air_code(&pool, channel, collection, Utc::now().timestamp_millis()).await {
                Ok(Some(code)) => code,
                Ok(None) => "\n".into(),
                Err(error) => {
                    tracing::debug!(%error, channel, "could not load on-air request code");
                    "\n".into()
                }
            }
        }
    })
    .map_err(|error| RepositoryError::unavailable("jukebox ticker", error.to_string()))
}

fn overlay(input: InputFile, z_index: i32) -> GraphicsPipelineOverlay {
    GraphicsPipelineOverlay::native_image(
        z_index,
        input,
        WatermarkOverlay {
            location: WatermarkLocation::BottomLeft,
            size: WatermarkSize::ActualSize,
            horizontal_margin_percent: 0.0,
            vertical_margin_percent: 0.0,
            z_index,
            ..Default::default()
        },
    )
}

// The notice's opaque backing supplies a full-strip selection mask. Key the
// backing out of the selected picture so the programme remains visible under
// the digits. With a blank file the box is off-frame and the crawl passes through.
fn notice_input(crawl: &str, file: &Path, fonts: &Path, band: CanvasRegion, rate: &str) -> String {
    let drawtext = DrawtextFilterBuilder::new(
        DrawtextTextSource::text_file(file, NonZeroU32::new(1)),
        DrawtextFont::file(fonts.join("Roboto-Regular.ttf")),
    )
    .expansion(DrawtextExpansion::None)
    .font_size("max(1,h*0.66)")
    .position("if(gt(tw,0),0,-2*w)", "0")
    .font_color("0xffcc00")
    .alignment(DrawtextAlignment::new(
        DrawtextHorizontalAlignment::Center,
        DrawtextVerticalAlignment::Middle,
    ))
    .box_style("black", "0")
    .box_dimensions(band.width, band.height)
    .build();
    format!(
        "{crawl},format=gbrap[crawl];\
         color=c=black@0:s={}x{}:r={rate},format=rgba,{drawtext},split[matte][text];\
         [matte]alphaextract,mergeplanes=format=gbrap[mask];\
         [text]colorkey=0x000000:0.01:0,format=gbrap[code];\
         [crawl][code][mask]maskedmerge,format=rgba",
        band.width, band.height,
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
    period_ms: i64,
) -> String {
    let subtitles = subtitles_filter(&file.to_string_lossy(), Some(&fonts.to_string_lossy()));
    format!("color=c=black@0:s={}x{}:r={rate},format=rgba,settb=AVTB,setpts='mod(PTS+{phase_ms}*1000,{period_ms}*1000)',{subtitles}:alpha=1,setpts=N/(FRAME_RATE*TB)", band.width, band.height)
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

fn clock(cs: i32) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

// Each short ASS event moves at the same speed. Pre-roll the visible tail and
// clip events at the wrap point so even a one-song catalogue fills the strip.
fn crawl<'a>(entries: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> Result<(String, i32)> {
    let mut labels = Vec::new();
    let mut length = 0;
    for (code, title, artist) in entries {
        if labels.len() == 999 {
            return Err(RepositoryError::unavailable(
                "jukebox ticker",
                "catalogue exceeds the code range",
            ));
        }
        let title = label(title, 80).to_uppercase();
        let artist = label(artist, 48).to_uppercase();
        let name = if artist.is_empty() || title.starts_with(&format!("{artist} - ")) {
            title
        } else {
            format!("{artist} - {title}")
        };
        let text = format!("{}  {name}   •", label(code, 3));
        let width = text
            .chars()
            .map(|c| match c {
                ' ' | 'I' | '.' | ',' | '!' | '\'' => 10,
                'M' | 'W' | '@' => 31,
                c if c.is_ascii() => 23,
                _ => 35,
            })
            .sum::<i32>()
            + 28;
        labels.push((length, width, text));
        length += width;
    }
    if length == 0 {
        return Ok((String::new(), 0));
    }
    let cycle = (length * 100 + SPEED / 2) / SPEED;
    let mut events = String::new();
    for (offset, width, text) in labels {
        // Copies entering from the right during this cycle, including pieces
        // already on screen at t=0. Only intersecting events are materialized.
        let mut x = offset;
        while x - length + width > 0 {
            x -= length;
        }
        while x < SCREEN + length {
            let from = (x - SCREEN).max(0);
            let to = (x + width).min(length);
            if from < to {
                let start = clock((from * 100 + SPEED / 2) / SPEED);
                let end = clock((to * 100 + SPEED / 2) / SPEED);
                let left = x - from;
                let right = x - to;
                let _ = writeln!(
                    events,
                    r"Dialogue: 0,{start},{end},Crawl,,0,0,0,,{{\an4\move({left},32,{right},32)}}{text}"
                );
            }
            x += length;
        }
    }
    Ok((events, cycle))
}

#[cfg(test)]
#[path = "playback_jukebox_ticker_tests.rs"]
mod tests;
