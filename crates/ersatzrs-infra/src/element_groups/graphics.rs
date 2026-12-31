//! Resource preflight and portable copies of persisted graphics. The browser
//! supplies element identities only. Source paths never become archive names.

use std::{io::Read as _, path::Path};

use ersatzrs_core::repositories::validate_authored_graphics;
use ersatzrs_domain::{
    element_groups::GroupGraphic, GraphicsElement, GraphicsElementConfig as Config,
    TextGraphicsRenderer,
};

use crate::{addon_artwork::MAX_ARTWORK_BYTES, repositories::common::encode_enum};

#[cfg(test)]
mod tests;

pub(super) struct PortableGraphics {
    pub(super) element: GraphicsElement,
    pub(super) fonts: Vec<String>,
    pub(super) asset: Option<(String, Vec<u8>)>,
}

/// Never fetch remote media or try to resolve a programme-dependent path
/// while editing a channel default.
fn local_path(value: &str) -> bool {
    let path = Path::new(value);
    !value.is_empty()
        && !value.starts_with("//")
        && !value.starts_with(r"\\")
        && !value.contains("{{")
        && !value.split(['/', '\\']).any(|segment| segment == "..")
        && (!value.contains(':')
            || (path.is_absolute()
                && value.as_bytes().get(1) == Some(&b':')
                && !value[2..].contains(':')))
}

async fn regular_file(value: &str) -> Option<u64> {
    if !local_path(value) {
        return None;
    }
    let metadata = tokio::fs::symlink_metadata(value).await.ok()?;
    (metadata.is_file() && metadata.len() > 0).then_some(metadata.len())
}

/// Return the byte count for static images. Other graphics have no image
/// attachment. A missing resource prevents assignment and is skipped at
/// playback if removed after the channel was configured.
async fn resources(element: &GraphicsElement) -> Option<u64> {
    match &element.config {
        Config::Image(config) => {
            let source = config.image.as_deref()?;
            if !source.starts_with("qr:") {
                return regular_file(source).await;
            }
        }
        Config::Text(config) => {
            config.text.as_deref().filter(|v| !v.trim().is_empty())?;
            if config.renderer == TextGraphicsRenderer::Drawtext {
                if let Some(font) = config.drawtext.font_file.as_deref() {
                    regular_file(font).await?;
                }
            }
        }
        Config::Subtitle(config) => {
            let source = config.template.as_deref()?;
            if !source.trim_start().starts_with("[Script Info]") {
                regular_file(source).await?;
            }
        }
        Config::Motion(config) => {
            regular_file(config.video_path.as_deref()?).await?;
        }
        Config::Script(config) => {
            let source = config.command.as_deref()?;
            // Inline Lua returns a drawvg script. Do not execute it for preflight.
            let is_file = Path::new(source)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("lua"));
            let returns_value = source
                .split(|ch: char| !ch.is_ascii_alphanumeric() && ch != '_')
                .any(|word| word == "return");
            if is_file || !returns_value {
                regular_file(source).await?;
            }
        }
    }
    Some(0)
}

pub(crate) async fn missing_resource(element: &GraphicsElement) -> bool {
    resources(element).await.is_none()
}

/// Reject embedded paths, URLs and credential-bearing settings even in
/// display fields. The exported definition never includes resolved variables.
pub(super) fn portable_text(value: &str) -> bool {
    if value.contains(['/', '\\', '\0', '@']) {
        return false;
    }
    let compact: String = value
        .chars()
        .filter(|ch| !ch.is_whitespace() && !matches!(ch, '-' | '_' | '"' | '\''))
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    ![
        "authorization",
        "bearer",
        "password",
        "passwd",
        "secret",
        "token",
        "apikey",
        "privatekey",
        "cookie",
        "data:",
        "file:",
        "http:",
        "https:",
        "ftp:",
    ]
    .iter()
    .any(|marker| compact.contains(marker))
}

fn portable_fields(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(fields) => fields.values().all(portable_fields),
        serde_json::Value::Array(items) => items.iter().all(portable_fields),
        serde_json::Value::String(value) => portable_text(value),
        _ => true,
    }
}

fn required_fonts(element: &GraphicsElement) -> Vec<String> {
    let mut names = Vec::new();
    match &element.config {
        Config::Text(config) => {
            names.extend(
                config
                    .styles
                    .iter()
                    .filter_map(|s| s.font_family.as_deref()),
            );
            if config.renderer == TextGraphicsRenderer::Drawtext {
                if let Some(font) = &config.drawtext.font_file {
                    names.extend(font.rsplit(['/', '\\']).next());
                } else if names.is_empty() {
                    names.push("Roboto");
                }
            }
        }
        Config::Subtitle(config) => {
            if let Some(ass) = config.template.as_deref() {
                if ass.trim_start().starts_with("[Script Info]") {
                    names.extend(ass.lines().filter_map(|line| {
                        line.trim_start().strip_prefix("Style:")?.split(',').nth(1)
                    }));
                }
            }
        }
        _ => {}
    }
    let mut names: Vec<_> = names
        .into_iter()
        .map(str::trim)
        .filter(|name| !name.is_empty() && portable_text(name))
        .map(str::to_owned)
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Clear known local references before inspecting every remaining free-text
/// field, including style names and opacity expressions.
fn archive_definition(mut element: GraphicsElement, image_bytes: u64) -> Option<GraphicsElement> {
    validate_authored_graphics(&element).ok()?;
    element.path = None;
    match &mut element.config {
        Config::Image(config) => {
            let source = config.image.take()?;
            if image_bytes == 0
                || image_bytes > MAX_ARTWORK_BYTES as u64
                || !Path::new(&source).extension()?.eq_ignore_ascii_case("png")
            {
                return None;
            }
        }
        Config::Text(config) => {
            config.include_fonts_from = None;
            if let Some(font) = &mut config.drawtext.font_file {
                *font = font.rsplit(['/', '\\']).next()?.to_owned();
            }
        }
        Config::Subtitle(config) => {
            let source = config.template.as_deref()?.trim_start();
            if !source.starts_with("[Script Info]")
                || source.lines().any(|line| {
                    line.trim().eq_ignore_ascii_case("[Fonts]")
                        || line.trim().eq_ignore_ascii_case("[Graphics]")
                })
            {
                return None;
            }
        }
        Config::Motion(_) | Config::Script(_) => return None,
    }
    portable_fields(&serde_json::to_value(&element).ok()?).then_some(element)
}

pub(super) async fn describe(element: &GraphicsElement) -> GroupGraphic {
    let size = resources(element).await;
    GroupGraphic {
        id: element.id,
        name: element.name.clone(),
        kind: encode_enum(element.kind),
        missing: size.is_none(),
        portable: size.is_some_and(|size| archive_definition(element.clone(), size).is_some()),
        fonts: required_fonts(element),
        images: usize::from(matches!(&element.config, Config::Image(c)
            if c.image.as_deref().is_some_and(|v| !v.starts_with("qr:")))),
    }
}

pub(super) async fn portable(
    element: GraphicsElement,
    remaining_bytes: usize,
) -> Option<PortableGraphics> {
    let size = resources(&element).await?;
    let fonts = required_fonts(&element);
    let mut portable = archive_definition(element.clone(), size)?;
    let asset = if let (Config::Image(source), Config::Image(target)) =
        (element.config, &mut portable.config)
    {
        let path = source.image?;
        let bytes =
            tokio::task::spawn_blocking(move || export_png(Path::new(&path), remaining_bytes))
                .await
                .ok()??;
        let name = format!("images/graphic-{}.png", portable.id);
        target.image = Some(name.clone());
        Some((name, bytes))
    } else {
        None
    };
    Some(PortableGraphics {
        element: portable,
        fonts,
        asset,
    })
}

fn export_png(path: &Path, remaining_bytes: usize) -> Option<Vec<u8>> {
    // The existing reader refuses links and special files on both platforms.
    // Also reject symlinked ancestors before opening a configured image.
    if dunce::canonicalize(path).ok()? != std::path::absolute(path).ok()? {
        return None;
    }
    let file = crate::logging::open_log_readonly(path).ok()?;
    let mut input = Vec::new();
    file.take(MAX_ARTWORK_BYTES as u64 + 1)
        .read_to_end(&mut input)
        .ok()?;
    crate::addon_artwork::validate_image("image/png", &input).ok()?;
    // Re-encode only pixels. Do not disclose comments, EXIF or other metadata.
    let (frame, pixels) =
        crate::channel_package::png::decode_static_png(&input, png::Transformations::EXPAND)
            .ok()?;
    let mut output = Vec::new();
    let mut encoder = png::Encoder::new(&mut output, frame.width, frame.height);
    encoder.set_color(frame.color_type);
    encoder.set_depth(frame.bit_depth);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&pixels).ok()?;
    writer.finish().ok()?;
    (output.len() <= remaining_bytes.min(MAX_ARTWORK_BYTES)).then_some(output)
}
