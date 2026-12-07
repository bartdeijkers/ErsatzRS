//! Published jukebox request codes on a narrow broadcast graphics layer.
use std::{fmt::Write as _, num::NonZeroU32, path::Path};

use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::{GraphicsElementConfig, WatermarkLocation, WatermarkSize};
use ersatzrs_ffmpeg::{
    subtitles_filter, CanvasRegion, DrawtextExpansion, DrawtextFilterBuilder, DrawtextFont,
    DrawtextTextSource, FrameSize, GraphicsPipelineOverlay, InputFile, WatermarkOverlay,
};
use ersatzrs_time::Utc;

use super::{PlaybackGraphicsRenderContext, ResolvedPlaybackGraphicsElement};
use crate::{
    db::DbPool,
    dynamic_text::DynamicTextController,
    file_system_layout::fonts_cache_folder,
    jukebox_viewer::{on_air_request, ticker_source, TickerSource},
};

#[path = "jukebox_presentation.rs"]
pub(crate) mod presentation;
#[path = "jukebox_ticker_text.rs"]
mod text;

const SCREEN: i64 = 1280;
const SPEED: i64 = 60;
const ROBOTO: &[u8] = include_bytes!("../../../assets/fonts/Roboto-Regular.ttf");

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

async fn request_url(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<Utc>,
    vars: &serde_json::Value,
) -> Result<Option<String>> {
    if let Some(url) = vars["JukeboxRequestUrl"].as_str() {
        Ok(Some(url.to_owned()))
    } else {
        crate::jukebox_viewer::request_url(pool, channel, at)
            .await
            .map_err(|error| RepositoryError::unavailable("jukebox request URL", error.to_string()))
    }
}

/// Only generated image sources ask for the viewer URL. Other image paths
/// retain their original resolution and validation.
pub(crate) async fn image_variables(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<Utc>,
    config: &GraphicsElementConfig,
    vars: &mut serde_json::Value,
) -> Result<()> {
    let GraphicsElementConfig::Image(image) = config else {
        return Ok(());
    };
    let source = image.image.as_deref().unwrap_or_default();
    if source.starts_with("qr:") && source.contains("JukeboxRequestUrl") {
        vars["JukeboxRequestUrl"] = request_url(pool, channel, at, vars)
            .await?
            .unwrap_or_default()
            .into();
    }
    Ok(())
}

pub(crate) async fn populate_qr(
    pool: &DbPool,
    channel: i64,
    at: ersatzrs_time::DateTime<Utc>,
    source: &str,
    vars: &mut serde_json::Value,
) -> Result<()> {
    if !source.contains("JukeboxQr") && !source.contains("JukeboxRequestUrl") {
        return Ok(());
    }
    let url = request_url(pool, channel, at, vars).await?;
    presentation::qr_variables(vars, url.as_deref());
    vars["JukeboxRequestUrl"] = url.unwrap_or_default().into();
    Ok(())
}

pub(crate) fn strip_directives(source: &str) -> String {
    source
        .lines()
        .filter(|l| !l.trim().starts_with("; Jukebox"))
        .collect::<Vec<_>>()
        .join("\n")
}
pub(crate) fn validate_source(source: &str) -> Result<()> {
    if presentation::directive(source, "JukeboxRequest").is_some() {
        parse_request(source)?;
    }
    if source.contains("{{ JukeboxCrawl }}") {
        crawl(
            [("001", "Sample title", "Sample artist")].into_iter(),
            source,
        )?;
    }
    Ok(())
}

pub(super) struct RenderedTicker {
    pub id: i64,
    pub overlay: GraphicsPipelineOverlay,
    pub notice: Option<DynamicTextController>,
    pub qr_id: Option<i64>,
}

pub(super) async fn render(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
    graphics: &[ResolvedPlaybackGraphicsElement],
) -> Result<Option<RenderedTicker>> {
    render_catalogue(pool, context, directory, graphics, None).await
}

pub(crate) async fn preview_catalogue(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
    graphic: &ResolvedPlaybackGraphicsElement,
) -> Result<Option<super::PlaybackGraphicsArtifacts>> {
    let graphics = std::slice::from_ref(graphic);
    if preview_template(graphics).is_none() {
        return Ok(None);
    }
    let rendered =
        render_catalogue(pool, context, directory, graphics, Some(graphic.element.id)).await?;
    Ok(Some(super::PlaybackGraphicsArtifacts {
        overlays: rendered.into_iter().map(|r| r.overlay).collect(),
        ..Default::default()
    }))
}

struct Catalogue {
    collection: Option<i64>,
    id: i64,
    template: String,
    z_index: i32,
    events: String,
    cycle_cs: i64,
    request: Option<String>,
}

fn select_catalogue(
    source: Option<TickerSource>,
    channel: i64,
    graphics: &[ResolvedPlaybackGraphicsElement],
    preview: Option<i64>,
) -> Result<Option<Catalogue>> {
    let (collection, id, template, z_index, events, cycle_cs, request) =
        if let Some(TickerSource {
            collection_id,
            edition,
            element_id: id,
            mut template,
            mut z_index,
            request,
            packaged,
            ..
        }) = source
        {
            let id = preview.unwrap_or(id);
            if edition.entries.is_empty() {
                return Ok(None);
            }
            if let Some(draft) = graphics.iter().find(|g| g.element.id == id) {
                let ersatzrs_domain::GraphicsElementConfig::Subtitle(config) =
                    &draft.element.config
                else {
                    return Ok(None);
                };
                template = config.template.clone().unwrap_or_default();
                z_index = draft.element.z_index;
            }
            let (events, cycle) = if template.is_empty() {
                (String::new(), 100)
            } else {
                crawl(
                    edition
                        .entries
                        .iter()
                        .map(|e| (e.code.as_str(), e.title.as_str(), e.artist.as_str())),
                    &template,
                )?
            };
            (
                Some(collection_id),
                id,
                template,
                z_index,
                events,
                cycle,
                if preview.is_some() {
                    None
                } else {
                    request.or_else(|| (!packaged).then(|| "{}".to_owned()))
                },
            )
        } else if channel == 0 {
            let Some((draft, template)) = preview_template(graphics) else {
                return Ok(None);
            };
            let (events, cycle) = crawl(
                [("001", "Sample title", "Sample artist")].into_iter(),
                template,
            )?;
            (
                None,
                draft.element.id,
                template.into(),
                draft.element.z_index,
                events,
                cycle,
                None,
            )
        } else {
            return Ok(None);
        };
    Ok(Some(Catalogue {
        collection,
        id,
        template,
        z_index,
        events,
        cycle_cs,
        request,
    }))
}

async fn render_catalogue(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
    graphics: &[ResolvedPlaybackGraphicsElement],
    preview: Option<i64>,
) -> Result<Option<RenderedTicker>> {
    let source = ticker_source(pool, context.channel_id, context.render_time)
        .await
        .map_err(|error| RepositoryError::unavailable("jukebox ticker", error.to_string()))?;
    let packaged = source.as_ref().is_some_and(|s| s.packaged);
    let qr_id = source.as_ref().and_then(|s| s.qr_id);
    let Some(Catalogue {
        collection,
        id,
        template,
        z_index,
        events,
        cycle_cs,
        request,
    }) = select_catalogue(source, context.channel_id, graphics, preview)?
    else {
        return Ok(None);
    };
    let overrides = graphics
        .iter()
        .find(|g| g.element.id == id)
        .and_then(|g| g.variables.as_deref());
    let file = write_catalogue(pool, context, directory, &template, events, overrides).await?;
    let band = if presentation::directive(&template, "JukeboxPages").is_some() {
        full_region(context.frame_size)
    } else {
        region(context.frame_size)
    };
    let rate = context.frame_rate.as_ref().map_or_else(
        || "25/1".into(),
        ersatzrs_ffmpeg::GraphicsFrameRate::r_frame_rate,
    );
    let period_ms = cycle_cs * 10;
    let phase_ms = context.render_time.timestamp_millis().rem_euclid(period_ms);
    let fonts = fonts_cache_folder();
    let mut crawl = if template.is_empty() {
        format!(
            "color=c=black@0:s={}x{}:r={rate},format=rgba",
            band.width, band.height
        )
    } else {
        lavfi_input(&file, &fonts, band, &rate, phase_ms, period_ms)
    };
    let band = if packaged && band.height < context.frame_size.height {
        use std::fmt::Write as _;
        write!(
            crawl,
            ",pad=iw:{}:0:oh-ih:color=black@0",
            context.frame_size.height
        )
        .unwrap();
        full_region(context.frame_size)
    } else {
        band
    };
    let style = request.as_deref().map(parse_request).transpose()?.flatten();
    let notice = collection
        .zip(style.as_ref())
        .map(|(collection, style)| {
            start_notice(
                pool,
                context.channel_id,
                collection,
                id,
                directory,
                style.clone(),
            )
        })
        .transpose()?;
    let input = match &notice {
        Some(notice) => InputFile::graphics_subtitle(styled_notice_input(
            &crawl,
            notice.text_file(),
            &fonts,
            band,
            &rate,
            style.as_ref().expect("active notice has a style"),
        ))
        .with_input_options(["-readrate", "1"]),
        None => InputFile::graphics_subtitle(crawl),
    };
    Ok(Some(RenderedTicker {
        id,
        overlay: overlay(input, z_index),
        notice,
        qr_id,
    }))
}

async fn write_catalogue(
    pool: &DbPool,
    context: &PlaybackGraphicsRenderContext,
    directory: &Path,
    template: &str,
    events: String,
    overrides: Option<&str>,
) -> Result<std::path::PathBuf> {
    tokio::fs::create_dir_all(directory).await.map_err(|_| {
        RepositoryError::unavailable("jukebox ticker", "graphics directory unavailable")
    })?;
    let file = directory.join("jukebox-ticker.ass");
    let mut variables = crate::graphics_template::graphics_template_variables(
        pool,
        &super::graphics_variable_context(context),
        0,
        overrides,
    )
    .await?;
    populate_qr(
        pool,
        context.channel_id,
        context.render_time,
        template,
        &mut variables,
    )
    .await?;
    variables["JukeboxCrawl"] = events.into();
    if !template.is_empty() {
        let script = crate::graphics_template::render_subtitle_graphics_source(
            &strip_directives(template),
            &variables,
        )
        .await?;
        tokio::fs::write(&file, script).await.map_err(|_| {
            RepositoryError::unavailable("jukebox ticker", "graphics file unavailable")
        })?;
    }
    Ok(file)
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
    style: RequestStyle,
) -> Result<DynamicTextController> {
    let pool = pool.clone();
    let style = std::sync::Arc::new(style);
    DynamicTextController::start_live(id, directory.join("jukebox-on-air-code.txt"), move || {
        let pool = pool.clone();
        let style = style.clone();
        async move {
            match on_air_request(&pool, channel, collection, Utc::now().timestamp_millis()).await {
                Ok(Some((code, artist, title, elapsed))) => {
                    let vars = serde_json::json!({"Code":code, "Artist":label(&artist,80), "Title":label(&title,120)});
                    crate::graphics_template::render_graphics_template(style.text_at(elapsed), &vars)
                        .unwrap_or_else(|_| "\n".into())
                }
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

pub(crate) async fn preview_request(
    element: &ersatzrs_domain::GraphicsElement,
    frame: FrameSize,
    directory: &Path,
) -> Result<Option<super::PlaybackGraphicsArtifacts>> {
    let ersatzrs_domain::GraphicsElementConfig::Subtitle(config) = &element.config else {
        return Ok(None);
    };
    let Some(template) = config.template.as_deref() else {
        return Ok(None);
    };
    let Some(style) = parse_request(template)? else {
        return Ok(None);
    };
    let text = crate::graphics_template::render_graphics_template(
        style
            .stages
            .iter()
            .find(|stage| !stage.text.is_empty())
            .map_or(style.text.as_str(), |stage| stage.text.as_str()),
        &serde_json::json!({"Code":"123","Title":"Sample title","Artist":"Sample artist"}),
    )?;
    let file = directory.join("request-preview.txt");
    tokio::fs::write(&file, text)
        .await
        .map_err(|_| RepositoryError::unavailable("jukebox preview", "could not write sample"))?;
    let blank = format!(
        "color=c=black@0:s={}x{}:r=25,format=rgba",
        frame.width, frame.height
    );
    let input = styled_notice_input(
        &blank,
        &file,
        &fonts_cache_folder(),
        full_region(frame),
        "25",
        &style,
    );
    Ok(Some(super::PlaybackGraphicsArtifacts {
        overlays: vec![overlay(
            InputFile::graphics_subtitle(input),
            element.z_index,
        )],
        ..Default::default()
    }))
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

#[derive(Clone, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct RequestStyle {
    stages: Vec<RequestStage>,
    text: String,
    color: String,
    font: String,
    size_percent: u32,
    x_percent: u32,
    y_percent: u32,
    replace: bool,
    duration_ms: u32,
}
impl Default for RequestStyle {
    fn default() -> Self {
        Self {
            stages: Vec::new(),
            text: "{{ Code }}".into(),
            color: "0xffcc00".into(),
            font: "Roboto".into(),
            size_percent: 66,
            x_percent: 50,
            y_percent: 50,
            replace: true,
            duration_ms: 5000,
        }
    }
}
#[derive(Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RequestStage {
    duration_ms: u32,
    text: String,
}

impl RequestStyle {
    fn text_at(&self, mut elapsed_ms: i64) -> &str {
        if self.stages.is_empty() {
            return &self.text;
        }
        for stage in &self.stages {
            if elapsed_ms < i64::from(stage.duration_ms) {
                // A space has positive drawtext advance, so the existing mask hides
                // the crawl while the text contributes no visible pixels.
                return if stage.text.is_empty() {
                    "\u{00a0}"
                } else {
                    &stage.text
                };
            }
            elapsed_ms -= i64::from(stage.duration_ms);
        }
        "\n"
    }
}

fn parse_request(template: &str) -> Result<Option<RequestStyle>> {
    let body = if template == "{}" {
        template
    } else if let Some(body) = presentation::directive(template, "JukeboxRequest") {
        body
    } else {
        return Ok(None);
    };
    let style: RequestStyle = serde_json::from_str(body)
        .map_err(|_| RepositoryError::unavailable("jukebox request", "invalid request settings"))?;
    if !(1..=100).contains(&style.size_percent)
        || style.x_percent > 100
        || style.y_percent > 100
        || !(1000..=30000).contains(&style.duration_ms)
        || style.font.len() > 80
        || style.text.len() > 256
        || style.color.len() > 32
    {
        return Err(RepositoryError::unavailable(
            "jukebox request",
            "invalid request presentation",
        ));
    }
    let sample = serde_json::json!({"Code":"123","Title":"Sample","Artist":"Sample"});
    crate::graphics_template::render_graphics_template(&style.text, &sample)?;
    if !style.stages.is_empty() {
        let mut total = 0_u64;
        for stage in &style.stages {
            if stage.duration_ms < 250 || stage.text.len() > 256 {
                return Err(RepositoryError::unavailable(
                    "jukebox request",
                    "invalid request stage",
                ));
            }
            crate::graphics_template::render_graphics_template(&stage.text, &sample)?;
            total += u64::from(stage.duration_ms);
        }
        if total != u64::from(style.duration_ms) {
            return Err(RepositoryError::unavailable(
                "jukebox request",
                "request stages must fill the reserved duration",
            ));
        }
    }
    Ok(Some(style))
}
pub(crate) fn full_region(frame: FrameSize) -> CanvasRegion {
    CanvasRegion {
        x: 0,
        y: 0,
        width: frame.width,
        height: frame.height,
    }
}
#[cfg(test)]
fn notice_input(crawl: &str, file: &Path, fonts: &Path, band: CanvasRegion, rate: &str) -> String {
    styled_notice_input(crawl, file, fonts, band, rate, &RequestStyle::default())
}

fn styled_notice_input(
    crawl: &str,
    file: &Path,
    fonts: &Path,
    band: CanvasRegion,
    rate: &str,
    style: &RequestStyle,
) -> String {
    let font = if style.font == "Roboto" {
        DrawtextFont::file(fonts.join("Roboto-Regular.ttf"))
    } else {
        DrawtextFont::family(&style.font)
    };
    let position = |extent: &str, text: &str, percent| format!("({extent}-{text})*{percent}/100");
    let drawtext = DrawtextFilterBuilder::new(
        DrawtextTextSource::text_file(file, NonZeroU32::new(1)),
        font,
    )
    .expansion(DrawtextExpansion::None)
    .font_size(format!("max(1,h*{}/100)", style.size_percent))
    .position(
        position("w", "tw", style.x_percent),
        position("h", "th", style.y_percent),
    )
    .font_color(&style.color)
    .build();
    let blank = format!(
        "color=c=black@0:s={}x{}:r={rate},format=rgba",
        band.width, band.height
    );
    if !style.replace {
        return format!("{crawl},{drawtext}");
    }
    let mask = DrawtextFilterBuilder::new(
        DrawtextTextSource::text_file(file, NonZeroU32::new(1)),
        DrawtextFont::file(fonts.join("Roboto-Regular.ttf")),
    )
    .expansion(DrawtextExpansion::None)
    .font_size("12")
    .position("if(gt(tw,0),0,-2*w)", "0")
    .font_color("white")
    .box_style("white", "0")
    .box_dimensions(band.width, band.height)
    .build();
    format!("{crawl},format=gbrap[crawl];{blank},split[matte][text];[matte]{mask},alphaextract,mergeplanes=format=gbrap[mask];[text]{drawtext},format=gbrap[code];[crawl][code][mask]maskedmerge,format=rgba")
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

fn clock(cs: i64) -> String {
    format!(
        "{}:{:02}:{:02}.{:02}",
        cs / 360_000,
        cs / 6000 % 60,
        cs / 100 % 60,
        cs % 100
    )
}

struct CrawlMetrics {
    font: ttf_parser::Face<'static>,
    size: f64,
    scale: f64,
    spacing: f64,
}

impl CrawlMetrics {
    // Measure the bundled face with the editable ASS style's geometry. For
    // other font families/styles, retain the conservative spacing estimate.
    fn for_template(template: &str) -> Option<Self> {
        let style = template.lines().find_map(|line| {
            let style = line.trim().strip_prefix("Style:")?.trim_start();
            let (name, values) = style.split_once(',')?;
            (name == "Crawl").then_some(values)
        })?;
        let fields: Vec<_> = style.split(',').map(str::trim).collect();
        let [font, size, _, _, _, _, "0", "0", _, _, scale, _, spacing, "0", ..] =
            fields.as_slice()
        else {
            return None;
        };
        if !matches!(*font, "Roboto" | "Roboto-Regular.ttf") {
            return None;
        }
        let size = size.parse::<f64>().ok()?;
        let scale = scale.parse::<f64>().ok()? / 100.0;
        let spacing = spacing.parse::<f64>().ok()?;
        if !(4.0..=96.0).contains(&size)
            || !(0.25..=3.0).contains(&scale)
            || !(-5.0..=12.0).contains(&spacing)
        {
            return None;
        }
        Some(Self {
            font: ttf_parser::Face::parse(ROBOTO, 0).ok()?,
            size,
            scale,
            spacing,
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        reason = "The bounded crawl geometry is rounded up to whole pixels before conversion."
    )]
    fn advance(&self, text: &str) -> i64 {
        let em = f64::from(self.font.units_per_em());
        // libass bases the ASS font size on the OS/2 Windows ascent and descent.
        let height = self.font.tables().os2.map_or(em, |os2| {
            f64::from(os2.windows_ascender()) - f64::from(os2.windows_descender())
        });
        let width: f64 = text
            .chars()
            .map(|c| {
                let advance = self
                    .font
                    .glyph_index(c)
                    .and_then(|glyph| self.font.glyph_hor_advance(glyph))
                    .map_or(self.size, |advance| f64::from(advance) / height * self.size);
                advance + self.spacing
            })
            .sum();
        // After the separator, leave a small visual margin for outlines and fallback glyphs.
        ((width.max(0.0) + self.size * 0.55) * self.scale).ceil() as i64
    }
}

fn measure(metrics: Option<&CrawlMetrics>, text: &str) -> i64 {
    metrics.map_or_else(
        || {
            text.chars()
                .map(|c| match c {
                    ' ' | 'I' | '.' | ',' | '!' | '\'' => 10,
                    'M' | 'W' | '@' => 31,
                    c if c.is_ascii() => 23,
                    _ => 35,
                })
                .sum::<i64>()
                + 48
        },
        |metrics| metrics.advance(text),
    )
}

/// Format each song (and any recurring messages) with its measured width.
fn crawl_sequence(
    entries: &[(&str, std::borrow::Cow<'_, str>, &str)],
    template: &str,
    gap: i64,
    speed: i64,
) -> Result<Vec<(i64, String)>> {
    let label_template = presentation::directive(template, "JukeboxLabel");
    let metrics = CrawlMetrics::for_template(template);
    let measure = |text: &str| measure(metrics.as_ref(), text) + gap;
    let mut songs = Vec::with_capacity(entries.len());
    for (code, title, artist) in entries {
        let title = label(title, 80).to_uppercase();
        let artist = label(artist, 48).to_uppercase();
        let name = if artist.is_empty() || title.starts_with(&format!("{artist} - ")) {
            title.clone()
        } else {
            format!("{artist} - {title}")
        };
        let text = if let Some(format) = label_template {
            crate::graphics_template::render_graphics_template(
                format,
                &serde_json::json!({"Code":label(code,3),"Name":name,"Title":title,"Artist":artist}),
            )?
        } else {
            format!("{}  {name} •", label(code, 3))
        };
        songs.push((measure(&text), text));
    }
    let Some(messages) = text::Messages::parse(template)? else {
        return Ok(songs);
    };
    let notes: Vec<(i64, String)> = messages
        .texts
        .iter()
        .map(|m| {
            let text = label(m, 200);
            (measure(&text), text)
        })
        .collect();
    let durations: Vec<i64> = songs.iter().map(|(w, _)| w * 100 / speed).collect();
    let (passes, after) = messages.plan(&durations);
    let mut after = after.into_iter().peekable();
    let mut sequence = Vec::with_capacity(songs.len() * passes + after.len());
    let mut note = 0;
    for index in 0..songs.len() * passes {
        sequence.push(songs[index % songs.len()].clone());
        if after.next_if_eq(&index).is_some() {
            sequence.push(notes[note % notes.len()].clone());
            note += 1;
        }
    }
    Ok(sequence)
}

// Each short ASS event moves at the same speed. Pre-roll the visible tail and
// clip events at the wrap point so even a one-song catalogue fills the strip.
fn crawl<'a>(
    entries: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    template: &str,
) -> Result<(String, i64)> {
    let rules = text::TitleRules::parse(template)?;
    let entries: Vec<_> = entries
        .take(1000)
        .map(|(code, title, artist)| (code, rules.apply(title), artist))
        .collect();
    if let Some(pages) = presentation::directive(template, "JukeboxPages") {
        return presentation::pages(
            entries
                .iter()
                .map(|(code, title, artist)| (*code, title.as_ref(), *artist)),
            template,
            pages,
        );
    }
    if entries.len() > 999 {
        return Err(RepositoryError::unavailable(
            "jukebox ticker",
            "catalogue exceeds the code range",
        ));
    }
    let gap: i64 = presentation::directive(template, "JukeboxGap")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .clamp(0, 512);
    let speed: i64 = presentation::directive(template, "JukeboxSpeed")
        .and_then(|v| v.parse().ok())
        .unwrap_or(SPEED)
        .clamp(1, 1024);
    let move_template = presentation::directive(template, "JukeboxMove");
    let sequence = crawl_sequence(&entries, template, gap, speed)?;
    let mut labels = Vec::with_capacity(sequence.len());
    let mut length = 0;
    for (width, text) in &sequence {
        let width = *width;
        labels.push((length, width, text.as_str()));
        length += width;
    }
    if length == 0 {
        return Ok((String::new(), 0));
    }
    let cycle = ((length * 100 + speed / 2) / speed).max(1);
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
                let start = clock((from * 100 + speed / 2) / speed);
                let end = clock((to * 100 + speed / 2) / speed);
                let left = x - from;
                let right = x - to;
                if let Some(format) = move_template {
                    let event = crate::graphics_template::render_graphics_template(
                        format,
                        &serde_json::json!({"Start":start,"End":end,"Left":left,"Right":right,"Text":text}),
                    )?;
                    writeln!(events, "{event}").unwrap();
                } else {
                    let _ = writeln!(
                        events,
                        r"Dialogue: 0,{start},{end},Crawl,,0,0,0,,{{\an4\move({left},32,{right},32)}}{text}"
                    );
                }
            }
            x += length;
        }
    }
    Ok((events, cycle))
}

#[cfg(test)]
#[path = "playback_jukebox_ticker_tests.rs"]
mod tests;
