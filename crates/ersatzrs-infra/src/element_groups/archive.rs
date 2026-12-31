//! Versioned, data-only export. The archive has no channel identity, instance
//! overrides, source filenames or runtime credentials. Paths are generated here.

use std::{
    collections::BTreeSet,
    io::{Cursor, Write},
};

use ersatzrs_core::repositories::{GroupArchive, RepositoryError, Result};
use ersatzrs_domain::{element_groups::group_filename, TeletextElementBinding};
use serde_json::json;
use sqlx::Row;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

use super::{catalog, digest, graphics, invalid, stale};
use crate::{db::DbPool, repositories::SqlxResultExt as _};
use sha2::{Digest, Sha256};

const MAX_EXPORT: usize = 64 * 1024 * 1024;

fn unavailable() -> RepositoryError {
    RepositoryError::unavailable(
        "export element group",
        "unavailable or unsafe group resource",
    )
}

struct Bundle {
    files: Vec<(String, Vec<u8>)>,
    remaining: usize,
}

impl Bundle {
    fn add(&mut self, name: String, data: Vec<u8>) -> Result<()> {
        self.remaining = self
            .remaining
            .checked_sub(data.len())
            .ok_or_else(unavailable)?;
        self.files.push((name, data));
        Ok(())
    }

    fn finish(self) -> Result<Vec<u8>> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (name, data) in self.files {
            writer
                .start_file(name, options)
                .map_err(|_| unavailable())?;
            writer.write_all(&data).map_err(|_| unavailable())?;
        }
        Ok(writer.finish().map_err(|_| unavailable())?.into_inner())
    }
}

pub(super) struct Prepared {
    pub token: String,
    filename: String,
    bundle: Bundle,
}

/// TTI descriptions may contain the original upload name. Discard these
/// optional records. Reject recognizable secrets in display rows without
/// altering teletext escapes, mosaic characters or enhancement packets.
fn portable_tti(bytes: &[u8]) -> Result<Vec<u8>> {
    let mut result = Vec::new();
    for line in bytes.split_inclusive(|&b| b == b'\n') {
        if line.starts_with(b"DE,") {
            continue;
        }
        if let Some(record) = line.strip_prefix(b"OL,") {
            let mut fields = record.splitn(2, |&b| b == b',');
            let row = fields
                .next()
                .and_then(|n| std::str::from_utf8(n).ok())
                .and_then(|n| n.parse::<u8>().ok());
            if row.is_some_and(|n| n <= 24) && sensitive_row(fields.next().unwrap_or_default()) {
                return Err(unavailable());
            }
        }
        result.extend_from_slice(line);
    }
    Ok(result)
}

fn sensitive_row(bytes: &[u8]) -> bool {
    let mut text = String::new();
    let mut mosaic = false;
    let mut cells = bytes.iter().copied();
    while let Some(cell) = cells.next() {
        if cell == 0x1b {
            match cells.next() {
                Some(0x40..=0x47) => mosaic = false,
                Some(0x50..=0x57) => mosaic = true,
                _ => {}
            }
            text.push(' ');
        } else if !mosaic || (0x40..=0x5f).contains(&cell) {
            text.push(char::from(cell.to_ascii_lowercase()));
        }
    }
    let compact = text.replace([' ', '-', '_'], "");
    [
        "token=",
        "token:",
        "password=",
        "password:",
        "passwd=",
        "authorization:",
        "apikey=",
        "apikey:",
        "secret=",
        "cookie:",
        "://",
        ":\\",
        "\\\\",
    ]
    .iter()
    .any(|marker| compact.contains(marker))
        || text.contains("bearer ")
        || text.split_whitespace().any(|word| {
            word.strip_prefix('/')
                .is_some_and(|path| path.contains('/') || path.contains('.'))
        })
}

pub(super) async fn prepare(pool: &DbPool, id: i64, snapshot: Option<&str>) -> Result<Prepared> {
    // read-only transaction: use matching page documents and definitions for the archive.
    let mut tx = pool.begin().await.repository()?;
    let mut data = catalog::load(&mut tx).await?;
    if snapshot.is_some_and(|s| s != data.catalog.snapshot) {
        return Err(stale());
    }
    let group = data
        .catalog
        .groups
        .into_iter()
        .find(|g| g.id == id)
        .ok_or_else(stale)?;
    if !graphics::portable_text(&group.name)
        || (group.teletext.is_empty() && group.graphics.is_empty())
    {
        return Err(stale());
    }
    let mut bundle = Bundle {
        files: Vec::new(),
        remaining: MAX_EXPORT,
    };
    let mut pages = Vec::new();
    for &element in &group.teletext {
        let row = sqlx::query(
            "SELECT Name,Document,PageNumber,CycleSeconds,Bindings FROM TeletextElement WHERE Id=?",
        )
        .bind(element)
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        let name: String = row.try_get("Name").repository()?;
        let document: Vec<u8> = row.try_get("Document").repository()?;
        let number: i64 = row.try_get("PageNumber").repository()?;
        let cycle: i64 = row.try_get("CycleSeconds").repository()?;
        let bindings: Vec<TeletextElementBinding> =
            serde_json::from_str(row.try_get("Bindings").repository()?)
                .map_err(|_| invalid("invalid-bindings"))?;
        if !graphics::portable_text(&name)
            || bindings.iter().any(|binding| {
                !graphics::portable_text(&binding.field)
                    || !graphics::portable_text(&binding.static_text)
            })
        {
            return Err(unavailable());
        }
        let path = format!("teletext/page-{element}.tti");
        pages.push(json!({"name":name,"file":path,"page":format!("{number:03X}"),"cycle_seconds":cycle,"bindings":bindings}));
        bundle.add(path, portable_tti(&document)?)?;
    }
    tx.commit().await.repository()?;
    let mut elements = Vec::new();
    let mut fonts = BTreeSet::new();
    for &id in &group.graphics {
        let definition = data.graphics.remove(&id).ok_or_else(stale)?;
        let item = graphics::portable(definition, bundle.remaining)
            .await
            .ok_or_else(unavailable)?;
        if let Some((path, asset)) = item.asset {
            bundle.add(path, asset)?;
        }
        fonts.extend(item.fonts);
        elements.push(item.element);
    }
    let manifest = json!({"format":"ersatzrs.element-group","version":1,"name":group.name,
        "teletext":pages,"graphics":elements,"required_fonts":fonts});
    bundle.add(
        "manifest.json".into(),
        serde_json::to_vec_pretty(&manifest).map_err(|_| unavailable())?,
    )?;
    let filename = group_filename(&group);
    // Bind the confirmed contents to the exact bytes that will be written.
    // In particular a replaced PNG can have the same path and size.
    let hashes: Vec<_> = bundle
        .files
        .iter()
        .map(|(name, bytes)| {
            let hash: [u8; 32] = Sha256::digest(bytes).into();
            (name, hash)
        })
        .collect();
    let token = digest(&(&group, &hashes))?;
    Ok(Prepared {
        token,
        filename,
        bundle,
    })
}

pub(super) async fn export(pool: &DbPool, id: i64, token: &str) -> Result<GroupArchive> {
    let prepared = prepare(pool, id, None).await?;
    if prepared.token != token {
        return Err(stale());
    }
    let bytes = tokio::task::spawn_blocking(move || prepared.bundle.finish())
        .await
        .map_err(|_| unavailable())??;
    Ok(GroupArchive {
        filename: prepared.filename,
        bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::portable_tti;

    #[test]
    fn reject_sensitive_text_without_reinterpreting_graphic_rows() {
        for line in [
            b"OL,1,token=example".as_slice(),
            b"OL,12,\x1bA/srv/private/image.png",
            b"OL,4,API_KEY: sensitive",
        ] {
            assert!(portable_tti(line).is_err());
        }
        let page = b"OL,1,News 24/7\r\nOL,2,\x1bQ//////////\r\nOL,26,token=packet\r\n";
        assert_eq!(portable_tti(page).unwrap(), page);
    }
}
