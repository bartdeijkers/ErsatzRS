//! Compile editable catalogue rows and QR vector paths for the native ASS renderer.
use std::fmt::Write as _;

use ersatzrs_core::repositories::{RepositoryError, Result};
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Deserialize;
use serde_json::{json, Value};

use super::{clock, label};
use crate::graphics_template::render_graphics_template;

pub(super) fn directive<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    source.lines().find_map(|line| {
        line.trim()
            .strip_prefix("; ")?
            .strip_prefix(name)?
            .strip_prefix(':')
            .map(str::trim)
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pages {
    pub rows: usize,
    pub seconds: u32,
    pub top: u32,
    pub row_height: u32,
}

pub(super) fn pages<'a>(
    entries: impl Iterator<Item = (&'a str, &'a str, &'a str)>,
    source: &str,
    settings: &str,
) -> Result<(String, i64)> {
    let invalid = || {
        RepositoryError::unavailable(
            "jukebox graphic",
            "invalid page settings or missing row template",
        )
    };
    let page: Pages = serde_json::from_str(settings).map_err(|_| invalid())?;
    if !(1..=99).contains(&page.rows)
        || !(1..=300).contains(&page.seconds)
        || page.top > 4096
        || page.row_height > 4096
    {
        return Err(invalid());
    }
    let row = directive(source, "JukeboxRow").ok_or_else(invalid)?;
    let entries: Vec<_> = entries.take(1000).collect();
    if entries.len() > 999 {
        return Err(invalid());
    }
    let count = entries.len().div_ceil(page.rows);
    let mut output = String::new();
    let interval = i64::from(page.seconds) * 100;
    for (i, (code, title, artist)) in entries.into_iter().enumerate() {
        let n = i / page.rows;
        let y = page.top + u32::try_from(i % page.rows).unwrap_or_default() * page.row_height;
        let vars = json!({"Code":label(code,3),"Title":label(title,120),"Artist":label(artist,80),
            "Page":n+1,"Pages":count,"Row":i%page.rows+1,"Y":y,
            "Start":clock(i64::try_from(n).unwrap_or_default()*interval),
            "End":clock(i64::try_from(n+1).unwrap_or_default()*interval)});
        if i % page.rows == 0 {
            if let Some(header) = directive(source, "JukeboxPage") {
                writeln!(output, "{}", render_graphics_template(header, &vars)?).unwrap();
            }
        }
        writeln!(output, "{}", render_graphics_template(row, &vars)?).unwrap();
    }
    Ok((output, i64::try_from(count).unwrap_or_default() * interval))
}

pub(crate) fn qr_code(value: &str) -> Option<QrCode> {
    if value.is_empty() || value.len() > 1024 {
        return None;
    }
    QrCode::encode_text(value, QrCodeEcc::Medium).ok()
}

/// A binary grayscale image with the QR quiet zone. Placement, scaling and
/// timing are ordinary Image element properties.
pub(crate) fn qr_image(code: &QrCode) -> Vec<u8> {
    const MODULE_PIXELS: i32 = 4;
    let modules = code.size() + 8;
    let size = modules * MODULE_PIXELS;
    let mut image = format!("P5\n{size} {size}\n255\n").into_bytes();
    for y in 0..modules {
        let row: Vec<_> = (0..modules)
            .flat_map(|x| {
                [if code.get_module(x - 4, y - 4) {
                    0
                } else {
                    255
                }; 4]
            })
            .collect();
        for _ in 0..MODULE_PIXELS {
            image.extend_from_slice(&row);
        }
    }
    image
}

/// ASS paths share a four-module quiet zone. Operators position and scale both
/// paths in their element. Empty input produces no artwork.
pub(crate) fn qr_variables(vars: &mut Value, url: Option<&str>) {
    let mut light = String::new();
    let mut dark = String::new();
    if let Some(qr) = url.and_then(qr_code) {
        let size = qr.size();
        let rect = |p: &mut String, x: i32, y: i32, w: i32, h: i32| {
            let (r, b) = (x + w, y + h);
            write!(p, "m {x} {y} l {r} {y} {r} {b} {x} {b} ").unwrap();
        };
        rect(&mut light, 0, 0, size + 8, size + 8);
        for y in 0..size {
            let mut x = 0;
            while x < size {
                if qr.get_module(x, y) {
                    let start = x;
                    while x < size && qr.get_module(x, y) {
                        x += 1;
                    }
                    rect(&mut dark, start + 4, y + 4, x - start, 1);
                } else {
                    x += 1;
                }
            }
        }
    }
    vars["JukeboxQrLight"] = light.into();
    vars["JukeboxQrDark"] = dark.into();
}
