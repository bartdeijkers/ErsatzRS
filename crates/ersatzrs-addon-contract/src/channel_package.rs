//! Declarative channel package v1 (ADR 0152). Parsing is offline. The host
//! must separately verify ZIP membership, PNG content and network destinations.

use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

#[cfg(test)]
mod tests;
mod urls;

pub use urls::{feed_url, is_public_feed_address};

/// Maximum size of the root channel.json.
pub const MAX_MANIFEST_BYTES: usize = 65_536;
/// Maximum complete NDJSON payload, including line endings.
pub const MAX_FEED_BYTES: usize = crate::MAX_REMOTE_STREAM_LIST_OUTPUT_BYTES;
/// Maximum size of one record, excluding its LF or CRLF terminator.
pub const MAX_ROW_BYTES: usize = 8192;
/// Maximum number of programme records in a complete snapshot.
pub const MAX_FEED_ITEMS: usize = crate::MAX_LIST_ITEMS;
/// Graphics in addition to the required logo.
pub const MAX_GRAPHICS: usize = 8;

/// Validated v1 identity, presentation and programming source.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelManifest {
    pub version: u8,
    pub id: String,
    pub name: String,
    pub logo: String,
    #[serde(default, deserialize_with = "graphics")]
    pub graphics: Vec<ChannelGraphic>,
    pub feed: ChannelFeed,
}

/// One flat, package-local PNG and its relative placement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelGraphic {
    pub id: String,
    pub image: String,
    #[serde(deserialize_with = "position")]
    pub position: GraphicPosition,
    pub width_percent: u8,
    pub opacity_percent: u8,
}

/// Placement relative to a corner of the output image.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GraphicPosition {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

fn position<'de, D: Deserializer<'de>>(input: D) -> Result<GraphicPosition, D::Error> {
    use serde::de::IntoDeserializer;
    GraphicPosition::deserialize(String::deserialize(input)?.into_deserializer())
}

/// Exactly one bundled feed or canonical HTTPS URL.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChannelFeed {
    File(String),
    Url(String),
}

/// One ordered programme. Its ID is local to the package, not a provider ID.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelItem {
    pub id: String,
    pub url: String,
    #[serde(default, deserialize_with = "present_title")]
    pub title: Option<String>,
}

fn present_title<'de, D: Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    String::deserialize(input).map(Some)
}

/// Diagnostics contain only fixed host text and numeric locations.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ChannelPackageError {
    #[error("channel.json: {0}")]
    Manifest(&'static str),
    #[error("channel.json line {line}, column {column}: invalid JSON object or field")]
    ManifestSyntax { line: usize, column: usize },
    #[error("feed: {0}")]
    Feed(&'static str),
    #[error("feed line {line}: {reason}")]
    Row { line: usize, reason: &'static str },
}

fn stable_id(id: &str) -> bool {
    let edge = |b: &u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let bytes = id.as_bytes();
    bytes.len() <= 128
        && bytes.first().is_some_and(edge)
        && bytes.last().is_some_and(edge)
        && !id.contains("..")
        && bytes
            .iter()
            .all(|b| edge(b) || matches!(b, b'.' | b'-' | b'_'))
}

/// Whether a ZIP member name is a portable, root-level PNG reference in v1.
#[must_use]
pub fn is_package_png_name(name: &str) -> bool {
    let Some(stem) = name.strip_suffix(".png") else {
        return false;
    };
    let base = stem.split('.').next().unwrap_or_default();
    name.len() <= 128
        && stable_id(stem)
        && !matches!(base, "con" | "prn" | "aux" | "nul")
        && !matches!(
            base.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
}

fn display_text(value: &str, limit: usize) -> bool {
    !value.is_empty()
        && value.trim() == value
        && value.chars().count() <= limit
        && !value.chars().any(|c| {
            c.is_control()
                || matches!(c,
            '\u{061c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' |
            '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
}

// Serde also accepts positional arrays for derived structs. Require objects
// at every object boundary and still let derived visitors reject duplicate keys.
fn object<'de, D, T>(input: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Visitor<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Visitor<T> {
        type Value = T;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a JSON object")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, map: A) -> Result<T, A::Error> {
            T::deserialize(serde::de::value::MapAccessDeserializer::new(map))
        }
    }
    input.deserialize_map(Visitor(std::marker::PhantomData))
}

#[derive(Deserialize)]
#[serde(transparent)]
struct GraphicObject(#[serde(deserialize_with = "object")] ChannelGraphic);

fn graphics<'de, D: Deserializer<'de>>(input: D) -> Result<Vec<ChannelGraphic>, D::Error> {
    Ok(Vec::<GraphicObject>::deserialize(input)?
        .into_iter()
        .map(|g| g.0)
        .collect())
}

/// Parse and validate a root channel.json without reading assets or the network.
///
/// # Errors
/// Returns a redacted diagnostic on invalid JSON, unsupported fields, unsafe
/// names, duplicate graphic identities or an invalid feed selector.
pub fn parse_manifest(bytes: &[u8]) -> Result<ChannelManifest, ChannelPackageError> {
    use ChannelPackageError::Manifest;
    if bytes.len() > MAX_MANIFEST_BYTES {
        return Err(Manifest("manifest exceeds 65536 bytes"));
    }
    let mut json = serde_json::Deserializer::from_slice(bytes);
    let mut manifest: ChannelManifest =
        object(&mut json).map_err(|error| ChannelPackageError::ManifestSyntax {
            line: error.line(),
            column: error.column(),
        })?;
    json.end()
        .map_err(|_| Manifest("unexpected trailing data"))?;
    if manifest.version != 1 {
        return Err(Manifest("version must be 1"));
    }
    if !stable_id(&manifest.id) {
        return Err(Manifest("id must be a stable lowercase identifier"));
    }
    // Imported identities must remain editable in the ordinary channel editor.
    if !display_text(&manifest.name, 50) {
        return Err(Manifest(
            "name must be safe display text of 1 to 50 characters",
        ));
    }
    if !is_package_png_name(&manifest.logo) {
        return Err(Manifest("logo must be a portable lowercase PNG filename"));
    }
    if manifest.graphics.len() > MAX_GRAPHICS {
        return Err(Manifest("graphics exceeds 8 entries"));
    }
    let mut ids = BTreeSet::new();
    for graphic in &manifest.graphics {
        if !stable_id(&graphic.id) || !ids.insert(&graphic.id) {
            return Err(Manifest(
                "graphics.id must be a unique lowercase identifier",
            ));
        }
        if !is_package_png_name(&graphic.image) {
            return Err(Manifest(
                "graphics.image must be a portable lowercase PNG filename",
            ));
        }
        if !(1..=100).contains(&graphic.width_percent)
            || !(1..=100).contains(&graphic.opacity_percent)
        {
            return Err(Manifest(
                "graphics width_percent and opacity_percent must be 1 to 100",
            ));
        }
    }
    match &mut manifest.feed {
        ChannelFeed::File(file) if file != "feed.ndjson" => {
            return Err(Manifest("feed.file must be feed.ndjson"))
        }
        ChannelFeed::File(_) => {}
        ChannelFeed::Url(url) => {
            *url = feed_url(url)
                .ok_or(Manifest(
                    "feed.url must be a public HTTPS URL without credentials",
                ))?
                .into();
        }
    }
    Ok(manifest)
}

/// Parse a complete NDJSON snapshot in publication order.
///
/// # Errors
/// Rejects the entire snapshot if any row is malformed, repeated or unsafe.
pub fn parse_feed(bytes: &[u8]) -> Result<Vec<ChannelItem>, ChannelPackageError> {
    use ChannelPackageError::{Feed, Row};
    if bytes.len() > MAX_FEED_BYTES {
        return Err(Feed("feed exceeds 8 MiB"));
    }
    let mut ids = BTreeSet::new();
    let mut items = Vec::new();
    for (index, record) in bytes.split_inclusive(|b| *b == b'\n').enumerate() {
        let line = index + 1;
        let error = |reason| Row { line, reason };
        if line > MAX_FEED_ITEMS {
            return Err(error("feed exceeds 10000 records"));
        }
        let record = record
            .strip_suffix(b"\r\n")
            .or_else(|| record.strip_suffix(b"\n"))
            .unwrap_or(record);
        if record.len() > MAX_ROW_BYTES {
            return Err(error("record exceeds 8192 bytes"));
        }
        if record.contains(&b'\r') {
            return Err(error("expected LF or CRLF line ending"));
        }
        let mut json = serde_json::Deserializer::from_slice(record);
        let mut item: ChannelItem =
            object(&mut json).map_err(|_| error("invalid JSON object or invalid item fields"))?;
        json.end().map_err(|_| error("unexpected trailing data"))?;
        if !stable_id(&item.id) || !ids.insert(item.id.clone()) {
            return Err(error("id must be a unique stable lowercase identifier"));
        }
        if item
            .title
            .as_ref()
            .is_some_and(|title| !display_text(title, 512))
        {
            return Err(error(
                "title must be safe display text of 1 to 512 characters",
            ));
        }
        item.url = urls::canonical(&item.url, false)
            .ok_or_else(|| error("url must be public HTTP(S) without credentials"))?
            .into();
        items.push(item);
    }
    if items.is_empty() {
        return Err(Feed("feed must contain at least one record"));
    }
    Ok(items)
}
