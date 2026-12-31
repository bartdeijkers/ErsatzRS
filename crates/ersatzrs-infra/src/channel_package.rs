//! Offline validation of ADR 0152 channel packages. No filesystem paths,
//! provider calls or network requests are derived from untrusted input.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read};

use ersatzrs_addon_contract::channel_package::{
    is_package_png_name, parse_feed, parse_manifest, ChannelFeed, ChannelItem, ChannelManifest,
    ChannelPackageError, MAX_FEED_BYTES, MAX_GRAPHICS, MAX_MANIFEST_BYTES,
};
use zip::ZipArchive;

pub mod feed;
pub mod identity;
pub mod lifecycle;
pub mod playout;
pub(crate) mod png;
pub mod programming;
pub mod provider;
pub mod report;
#[cfg(test)]
mod tests;

/// Maximum number of bytes accepted by both upload and offline validation.
pub const MAX_PACKAGE_BYTES: usize = 16 * 1024 * 1024;
const MAX_EXPANDED_BYTES: usize = 24 * 1024 * 1024;
const MAX_PNG_BYTES: usize = 4 * 1024 * 1024;
// Manifest, logo, up to eight graphics and one optional feed.
const MAX_ENTRIES: usize = 3 + MAX_GRAPHICS;
const MANIFEST: &str = "channel.json";
const FEED: &str = "feed.ndjson";

/// A checked revision, with only the declared image assets retained.
pub struct ValidatedPackage {
    pub manifest: ChannelManifest,
    /// Absent for an HTTPS feed. Network policy and retrieval belong to ingestion.
    pub items: Option<Vec<ChannelItem>>,
    pub assets: BTreeMap<String, Vec<u8>>,
    /// Digest of the original upload, including its exact ZIP representation.
    pub sha256: String,
}

/// Publisher-facing diagnostics exclude ZIP entry names, URLs and parser input.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    #[error("channel package must be a non-empty ZIP of at most 16 MiB")]
    Archive,
    #[error("ZIP entries must have unique names, consistent headers and non-overlapping data")]
    Headers,
    #[error("use at most 11 regular, non-executable files at the ZIP root")]
    Entries,
    #[error("use only channel.json, the declared feed.ndjson and declared lowercase PNG files")]
    Contents,
    #[error("the ZIP must contain channel.json at the root")]
    MissingManifest,
    #[error("the manifest requires a bundled feed.ndjson")]
    MissingFeed,
    #[error("the ZIP must include every PNG referenced by the logo and graphics")]
    MissingImage,
    #[error("expanded ZIP content exceeds 24 MiB")]
    Expansion,
    #[error("ZIP entry exceeds its limit (64 KiB for channel.json, 8 MiB for feed.ndjson, 4 MiB per PNG)")]
    FileSize,
    #[error("ZIP entry is unreadable, corrupt or does not match its declared size")]
    Corrupt,
    #[error(transparent)]
    Contract(#[from] ChannelPackageError),
    #[error("invalid package image: {0}")]
    Image(&'static str),
}

/// Validate the entire ZIP offline before handing a revision to the importer.
///
/// # Errors
/// Rejects invalid or oversized archives, inconsistent inventories and invalid
/// manifests, bundled feeds or PNG data. No partial result is returned.
pub fn validate_package(bytes: &[u8]) -> Result<ValidatedPackage, PackageError> {
    let mut assets = read_archive(bytes)?;
    let manifest = parse_manifest(
        &assets
            .remove(MANIFEST)
            .ok_or(PackageError::MissingManifest)?,
    )?;
    let items = match &manifest.feed {
        ChannelFeed::File(_) => {
            let feed = assets.remove(FEED).ok_or(PackageError::MissingFeed)?;
            Some(parse_feed(&feed)?)
        }
        ChannelFeed::Url(_) => None,
    };
    // Graphics may reuse a PNG, including the channel logo.
    let images: BTreeSet<_> = std::iter::once(&manifest.logo)
        .chain(manifest.graphics.iter().map(|graphic| &graphic.image))
        .collect();
    if images.iter().any(|name| !assets.contains_key(*name)) {
        return Err(PackageError::MissingImage);
    }
    if assets.len() != images.len() {
        return Err(PackageError::Contents);
    }
    for image in assets.values() {
        png::validate_png(image).map_err(PackageError::Image)?;
    }
    Ok(ValidatedPackage {
        manifest,
        items,
        assets,
        sha256: crate::addon_media_list_options::sha256_hex(bytes),
    })
}

fn read_archive(bytes: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, PackageError> {
    if bytes.len() > MAX_PACKAGE_BYTES || !bytes.starts_with(b"PK\x03\x04") {
        return Err(PackageError::Archive);
    }
    let mut zip = ZipArchive::new(Cursor::new(bytes)).map_err(|_| PackageError::Archive)?;
    if zip.len() > MAX_ENTRIES {
        return Err(PackageError::Entries);
    }
    // Check duplicate names, overlapping ranges and local headers absent
    // from the central directory before inflating any file.
    zip.validate_header_consistency()
        .map_err(|_| PackageError::Headers)?;
    let mut files = BTreeMap::new();
    let mut remaining = MAX_EXPANDED_BYTES;
    for index in 0..zip.len() {
        let entry = zip.by_index(index).map_err(|_| PackageError::Corrupt)?;
        let mode = entry.unix_mode().unwrap_or_default();
        if !entry.is_file()
            || !matches!(mode & 0o170_000, 0 | 0o100_000)
            || mode & 0o111 != 0
            || entry.enclosed_name().is_none()
        {
            return Err(PackageError::Entries);
        }
        let name = entry
            .name()
            .map_err(|_| PackageError::Contents)?
            .into_owned();
        // Enclosed names can still contain internal parent components or
        // platform-specific separators. Accept only canonical flat names.
        if name.as_bytes() != entry.name_raw() {
            return Err(PackageError::Contents);
        }
        let limit = match name.as_str() {
            MANIFEST => MAX_MANIFEST_BYTES,
            FEED => MAX_FEED_BYTES,
            _ if is_package_png_name(&name) => MAX_PNG_BYTES,
            _ => return Err(PackageError::Contents),
        };
        let declared = usize::try_from(entry.size()).map_err(|_| PackageError::FileSize)?;
        if declared > limit {
            return Err(PackageError::FileSize);
        }
        if declared > remaining {
            return Err(PackageError::Expansion);
        }
        let data = read_entry(entry, declared)?;
        remaining -= data.len();
        files.insert(name, data);
    }
    Ok(files)
}

fn read_entry(entry: impl Read, declared: usize) -> Result<Vec<u8>, PackageError> {
    // Read one byte past the declared size to require EOF and CRC validation.
    let mut data = Vec::with_capacity(declared);
    entry
        .take(declared as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|_| PackageError::Corrupt)?;
    if data.len() != declared {
        return Err(PackageError::Corrupt);
    }
    Ok(data)
}
