//! Host-owned producer of operator-made custom pages (ADR 0120 amendment of
//! 2026-11-07).
//!
//! Channels link teletext elements with a page number. When a channel has at
//! least one enabled link, its invocation selection gains one reserved,
//! host-owned producer. It runs no child process and has no manifest, package
//! or settings. Its response carries exact seven-bit Level 1 rows, which the
//! engine applies as physical base rows on otherwise empty Base pages, so the
//! operator's page design reaches receivers byte for byte. Row 0 (the header)
//! stays the channel's. Enhancement packets are never carried here.

use std::{collections::BTreeSet, fmt};

use serde::{Deserialize, Serialize};

use super::{
    TeletextInstallationSnapshot, TeletextLanguage, TeletextNationalOption, TeletextPageAddress,
    TeletextPageContract, TeletextPageDraft, TeletextPageKind, TeletextPageNumber,
    TeletextPageSetDraft, TeletextPhysicalBaseOverlay, TeletextPhysicalBaseRow,
    TeletextSelectionSnapshot, TeletextSubcode, TeletextSubpageCycle,
};
use crate::{validate_teletext_element_bindings, EntityId, TeletextElementBinding};

/// Reserved producer id of the host-owned custom pages source.
pub const TELETEXT_CUSTOM_PAGES_PRODUCER_ID: &str = "ersatzrs.host.custom-pages";
/// Response schema written by the host producer and accepted only from it.
pub const TELETEXT_CUSTOM_PAGES_SCHEMA: &str = "ersatzrs.host.custom-pages/1";
/// Version of the host producer; part of the pinned selection identity.
const PRODUCER_VERSION: &str = "1.0.0";
/// Fixed 64-hex identity of the built-in producer. It is not a package digest;
/// it only keeps the pinned selection shape uniform with installed add-ons.
const PRODUCER_DIGEST: &str = "6f1b6a1f3c2d4e5a8b9c0d1e2f3a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c";
/// Upper bound on custom pages (including subpages) per channel.
pub const MAX_TELETEXT_CUSTOM_PAGE_RECORDS: usize = 256;

/// True for the reserved host producer id. Installable add-ons cannot use it.
#[must_use]
pub fn is_teletext_custom_pages_producer(addon_id: &str) -> bool {
    addon_id == TELETEXT_CUSTOM_PAGES_PRODUCER_ID
}

/// The selection member of the host producer on one channel. Its identity is
/// constant: editing an element or a link does not change it, so live output
/// continues until the next explicit publication.
#[must_use]
pub fn teletext_custom_pages_selection(channel_id: EntityId) -> TeletextSelectionSnapshot {
    TeletextSelectionSnapshot {
        contract: TeletextPageContract::V1,
        channel_id,
        addon_id: TELETEXT_CUSTOM_PAGES_PRODUCER_ID.to_owned(),
        binding_revision: 1,
        profile_id: 1,
        profile_revision: 1,
        installation: TeletextInstallationSnapshot {
            addon_id: TELETEXT_CUSTOM_PAGES_PRODUCER_ID.to_owned(),
            state_revision: "host".to_owned(),
            version: PRODUCER_VERSION.to_owned(),
            package_sha256: PRODUCER_DIGEST.to_owned(),
            content_sha256: PRODUCER_DIGEST.to_owned(),
            manifest_sha256: PRODUCER_DIGEST.to_owned(),
        },
        effective_settings: Vec::new(),
    }
}

/// Compare an already published original with current installed dependencies.
/// Host custom-page membership is frozen by explicit publication; its latest
/// links may be added or removed without changing that original. Every real
/// add-on identity/settings and the channel remain exact. This comparison grants
/// no publication authority; new Check/publication still use complete equality.
#[must_use]
pub fn teletext_published_selection_matches(
    current: &super::TeletextChannelSelectionSnapshot,
    published: &super::TeletextChannelSelectionSnapshot,
) -> bool {
    if current.channel_id <= 0 || current.channel_id != published.channel_id {
        return false;
    }
    let host = teletext_custom_pages_selection(current.channel_id);
    for selection in [current, published] {
        if selection.bindings.len() > super::MAX_TELETEXT_PAGE_RECORDS
            || !selection
                .bindings
                .windows(2)
                .all(|pair| pair[0].addon_id < pair[1].addon_id)
            || selection.bindings.iter().any(|binding| {
                is_teletext_custom_pages_producer(&binding.addon_id) && *binding != host
            })
        {
            return false;
        }
    }
    current
        .bindings
        .iter()
        .filter(|binding| !is_teletext_custom_pages_producer(&binding.addon_id))
        .eq(published
            .bindings
            .iter()
            .filter(|binding| !is_teletext_custom_pages_producer(&binding.addon_id)))
}

/// Response of the host producer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeletextCustomPagesWire {
    pub schema: String,
    pub generation: String,
    pub pages: Vec<TeletextCustomPageWire>,
}

/// One page or subpage, with the element revision it was made from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeletextCustomPageWire {
    pub element_id: EntityId,
    pub element_revision: i64,
    /// Decimal display page 100..=899.
    pub page: u16,
    pub subcode: u16,
    pub national_option: u8,
    /// Explicitly checked element timing. Older originals retain their legacy
    /// transmission behavior; never infer timing from mutable current elements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cycle_seconds: Option<u16>,
    /// Display rows 1..=24, each 40 seven-bit cells as 80 hexadecimal digits.
    pub rows: Vec<TeletextCustomRowWire>,
    /// Published dynamic-field locations, normalized to this single subpage.
    /// Older frozen documents have no refresh recipe; never infer it from the
    /// current mutable element or link.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dynamic_fields: Vec<TeletextElementBinding>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub channel_links: Vec<crate::TeletextNavigationLink>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeletextCustomRowWire {
    pub row: u8,
    pub cells: String,
}

impl TeletextCustomRowWire {
    #[must_use]
    pub fn new(row: u8, cells: &[u8; 40]) -> Self {
        use std::fmt::Write as _;
        let mut hex = String::with_capacity(80);
        for cell in cells {
            let _ = write!(hex, "{:02x}", cell & 0x7f);
        }
        Self { row, cells: hex }
    }

    /// Decode the stored row without changing its control codes. Validation
    /// still rejects eight-bit cells before native encoding.
    #[must_use]
    pub fn decode(&self) -> Option<[u8; 40]> {
        let bytes = self.cells.as_bytes();
        if bytes.len() != 80 {
            return None;
        }
        let mut cells = [0_u8; 40];
        for (cell, pair) in cells.iter_mut().zip(bytes.chunks_exact(2)) {
            let text = std::str::from_utf8(pair).ok()?;
            *cell = u8::from_str_radix(text, 16).ok()?;
        }
        Some(cells)
    }
}

/// Numeric-only failure; no page content is copied into diagnostics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TeletextCustomPagesError {
    #[error("custom pages response is not valid JSON for its schema")]
    Syntax,
    #[error("custom pages response has an unexpected schema or generation")]
    Correlation,
    #[error("custom pages response has no pages or too many pages")]
    RecordCount,
    #[error("custom page {page} has an invalid page number, subcode or national option")]
    Address { page: u16 },
    #[error("custom page {page} repeats subcode {subcode}")]
    Duplicate { page: u16, subcode: u16 },
    #[error("custom page {page} has an invalid row {row}")]
    Row { page: u16, row: u8 },
    #[error("custom page {page} has an invalid dynamic field snapshot")]
    Fields { page: u16 },
    #[error("custom page {page} has invalid or inconsistent subpage timing")]
    Cycle { page: u16 },
}

/// A checked host response: empty Base pages plus their exact rows.
#[derive(Clone, PartialEq, Eq)]
pub struct TeletextCustomPagesDocument {
    draft: TeletextPageSetDraft,
    overlays: Vec<TeletextPhysicalBaseOverlay>,
    origins: Vec<TeletextCustomPageOrigin>,
    cycles: Vec<TeletextSubpageCycle>,
    channel_links: Vec<(TeletextPageAddress, Vec<crate::TeletextNavigationLink>)>,
}

/// Which element revision produced one page; recorded with the publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeletextCustomPageOrigin {
    pub address: TeletextPageAddress,
    pub element_id: EntityId,
    pub element_revision: i64,
}

impl fmt::Debug for TeletextCustomPagesDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TeletextCustomPagesDocument")
            .field("pages", &self.draft.pages.len())
            .field("origins", &self.origins)
            .finish_non_exhaustive()
    }
}

// Four coloured keys plus the X/27 index. Each role has one destination.
fn valid_links(links: &[crate::TeletextNavigationLink]) -> bool {
    links.len() <= 5
        && links
            .iter()
            .enumerate()
            .all(|(i, link)| links[..i].iter().all(|other| other.role != link.role))
}

impl TeletextCustomPagesDocument {
    /// Check a host response value for the expected correlation.
    /// # Errors
    /// Rejects correlation, counts, addresses and invalid rows.
    pub fn from_wire(
        wire: TeletextCustomPagesWire,
        generation: &str,
    ) -> Result<Self, TeletextCustomPagesError> {
        if wire.schema != TELETEXT_CUSTOM_PAGES_SCHEMA || wire.generation != generation {
            return Err(TeletextCustomPagesError::Correlation);
        }
        if wire.pages.is_empty() || wire.pages.len() > MAX_TELETEXT_CUSTOM_PAGE_RECORDS {
            return Err(TeletextCustomPagesError::RecordCount);
        }
        let language = TeletextLanguage::new("und".to_owned())
            .map_err(|_| TeletextCustomPagesError::RecordCount)?;
        let mut seen = BTreeSet::new();
        let mut cycles = std::collections::BTreeMap::new();
        let mut pages = Vec::with_capacity(wire.pages.len());
        let mut overlays = Vec::with_capacity(wire.pages.len());
        let mut channel_links = Vec::new();
        let mut origins = Vec::with_capacity(wire.pages.len());
        for mut page in wire.pages {
            let invalid = TeletextCustomPagesError::Address { page: page.page };
            let address = TeletextPageAddress {
                page: TeletextPageNumber::new(page.page).map_err(|_| invalid)?,
                subcode: TeletextSubcode::new(page.subcode).map_err(|_| invalid)?,
            };
            if !page.channel_links.is_empty() {
                if !valid_links(&page.channel_links) {
                    return Err(invalid);
                }
                channel_links.push((address, std::mem::take(&mut page.channel_links)));
            }
            let national_option =
                TeletextNationalOption::new(page.national_option).map_err(|_| invalid)?;
            if page.element_id <= 0 || page.element_revision <= 0 {
                return Err(invalid);
            }
            collect_cycle(&mut cycles, &page, address.page)?;
            if validate_teletext_element_bindings(&page.dynamic_fields, 1).is_err()
                || page.dynamic_fields.iter().any(|field| {
                    !field.source.is_dynamic()
                        || !field.static_text.is_empty()
                        || !page.rows.iter().any(|row| row.row == field.row)
                })
            {
                return Err(TeletextCustomPagesError::Fields { page: page.page });
            }
            if !seen.insert(address) {
                return Err(TeletextCustomPagesError::Duplicate {
                    page: page.page,
                    subcode: page.subcode,
                });
            }
            let mut rows = Vec::with_capacity(page.rows.len());
            for row in &page.rows {
                let bad_row = TeletextCustomPagesError::Row {
                    page: page.page,
                    row: row.row,
                };
                if !(1..=24).contains(&row.row) {
                    return Err(bad_row);
                }
                let cells = row.decode().ok_or(bad_row)?;
                rows.push(TeletextPhysicalBaseRow::new(row.row, cells).map_err(|_| bad_row)?);
            }
            if !rows.is_empty() {
                overlays.push(
                    TeletextPhysicalBaseOverlay::new(address, rows).map_err(|_| {
                        TeletextCustomPagesError::Row {
                            page: page.page,
                            row: 0,
                        }
                    })?,
                );
            }
            pages.push(TeletextPageDraft {
                address,
                kind: TeletextPageKind::FullPage,
                language: language.clone(),
                national_option,
                rows: Vec::new(),
                navigation: Vec::new(),
            });
            origins.push(TeletextCustomPageOrigin {
                address,
                element_id: page.element_id,
                element_revision: page.element_revision,
            });
        }
        let initial_page = pages
            .iter()
            .map(|page| page.address.page)
            .min()
            .ok_or(TeletextCustomPagesError::RecordCount)?;
        Ok(Self {
            draft: TeletextPageSetDraft {
                language,
                initial_page,
                pages,
            },
            overlays,
            origins,
            channel_links,
            cycles: cycles.into_values().flatten().collect(),
        })
    }

    /// Select a surviving entry without changing any page or navigation intent.
    /// # Errors
    /// The chosen page must occur in this validated document.
    pub fn select_initial_page(
        &mut self,
        page: TeletextPageNumber,
    ) -> Result<(), TeletextCustomPagesError> {
        if !self
            .draft
            .pages
            .iter()
            .any(|item| item.address.page == page)
        {
            return Err(TeletextCustomPagesError::Address { page: page.get() });
        }
        self.draft.initial_page = page;
        Ok(())
    }

    #[must_use]
    pub const fn draft(&self) -> &TeletextPageSetDraft {
        &self.draft
    }

    #[must_use]
    pub fn overlays(&self) -> &[TeletextPhysicalBaseOverlay] {
        &self.overlays
    }

    #[must_use]
    pub fn origins(&self) -> &[TeletextCustomPageOrigin] {
        &self.origins
    }

    /// Published timing per logical page, absent for older frozen originals.
    #[must_use]
    pub fn channel_links(&self) -> &[(TeletextPageAddress, Vec<crate::TeletextNavigationLink>)] {
        &self.channel_links
    }

    #[must_use]
    pub fn subpage_cycles(&self) -> &[TeletextSubpageCycle] {
        &self.cycles
    }

    /// Move the empty Base pages and their exact rows to the encoder.
    #[must_use]
    pub fn into_parts(self) -> (TeletextPageSetDraft, Vec<TeletextPhysicalBaseOverlay>) {
        (self.draft, self.overlays)
    }
}

fn collect_cycle(
    cycles: &mut std::collections::BTreeMap<TeletextPageNumber, Option<TeletextSubpageCycle>>,
    page: &TeletextCustomPageWire,
    number: TeletextPageNumber,
) -> Result<(), TeletextCustomPagesError> {
    let cycle = page
        .cycle_seconds
        .map(|seconds| TeletextSubpageCycle::new(number, seconds))
        .transpose()
        .map_err(|_| TeletextCustomPagesError::Cycle { page: page.page })?;
    if cycles
        .insert(number, cycle)
        .is_some_and(|previous| previous != cycle)
    {
        return Err(TeletextCustomPagesError::Cycle { page: page.page });
    }
    Ok(())
}

#[cfg(test)]
#[path = "custom_pages_cycle_tests.rs"]
mod cycle_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn published_host_cannot_exceed_the_original_base_producer_limit() {
        let bindings = (0..super::super::MAX_TELETEXT_PAGE_RECORDS)
            .map(|index| {
                let mut base = teletext_custom_pages_selection(1);
                base.addon_id = format!("org.example.capacity.p{index:04}");
                base.installation.addon_id.clone_from(&base.addon_id);
                base
            })
            .collect();
        let original = super::super::TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings,
        };
        assert!(teletext_published_selection_matches(&original, &original));
        let mut with_host = original.clone();
        with_host
            .bindings
            .insert(0, teletext_custom_pages_selection(1));
        assert!(!teletext_published_selection_matches(&original, &with_host));
        assert!(!teletext_published_selection_matches(&with_host, &original));
        with_host.bindings.pop();
        assert!(teletext_published_selection_matches(&with_host, &with_host));
    }

    #[test]
    fn published_selection_freezes_only_authentic_host_membership() {
        let empty = super::super::TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings: Vec::new(),
        };
        let host = super::super::TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings: vec![teletext_custom_pages_selection(1)],
        };
        assert!(teletext_published_selection_matches(&empty, &host));
        assert!(teletext_published_selection_matches(&host, &empty));
        let mut forged = host.clone();
        forged.bindings[0].binding_revision += 1;
        assert!(!teletext_published_selection_matches(&forged, &host));
        assert!(!teletext_published_selection_matches(&host, &forged));
        let mut duplicate = host.clone();
        duplicate.bindings.push(host.bindings[0].clone());
        assert!(!teletext_published_selection_matches(&duplicate, &host));
        let mut other_channel = empty.clone();
        other_channel.channel_id = 2;
        assert!(!teletext_published_selection_matches(&other_channel, &host));
        let mut addon = teletext_custom_pages_selection(1);
        addon.addon_id = "org.example.guide".to_owned();
        addon.installation.addon_id.clone_from(&addon.addon_id);
        let installed = super::super::TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings: vec![addon.clone()],
        };
        let mut combined = installed.clone();
        combined.bindings.insert(0, host.bindings[0].clone());
        assert!(teletext_published_selection_matches(&installed, &combined));
        let mut changed = installed.clone();
        changed.bindings[0].profile_revision += 1;
        assert!(!teletext_published_selection_matches(&changed, &combined));
        assert!(!teletext_published_selection_matches(&empty, &installed));
    }

    fn page(number: u16, subcode: u16) -> TeletextCustomPageWire {
        let mut cells = [b' '; 40];
        cells[0] = 0x01; // alpha red
        cells[1..6].copy_from_slice(b"Hello");
        TeletextCustomPageWire {
            channel_links: Vec::new(),
            element_id: 7,
            element_revision: 3,
            page: number,
            subcode,
            national_option: 0,
            cycle_seconds: None,
            rows: vec![TeletextCustomRowWire::new(1, &cells)],
            dynamic_fields: Vec::new(),
        }
    }

    fn wire(pages: Vec<TeletextCustomPageWire>) -> TeletextCustomPagesWire {
        TeletextCustomPagesWire {
            schema: TELETEXT_CUSTOM_PAGES_SCHEMA.to_owned(),
            generation: "g".to_owned(),
            pages,
        }
    }

    #[test]
    fn exact_rows_become_overlays_on_empty_base_pages() {
        let document =
            TeletextCustomPagesDocument::from_wire(wire(vec![page(150, 0)]), "g").unwrap();
        assert_eq!(document.draft().initial_page.get(), 150);
        assert!(document.draft().pages[0].rows.is_empty());
        document.draft().validate_structure().unwrap();
        let overlay = &document.overlays()[0];
        assert_eq!(overlay.rows()[0].row(), 1);
        assert_eq!(overlay.rows()[0].cells()[0], 0x01);
        assert_eq!(&overlay.rows()[0].cells()[1..6], b"Hello");
        assert_eq!(document.origins()[0].element_revision, 3);
    }

    fn dynamic_field() -> TeletextElementBinding {
        TeletextElementBinding {
            field: "NOW".to_owned(),
            subpage: 0,
            row: 1,
            column: 1,
            length: 10,
            source: crate::TeletextElementBindingSource::NowTitle,
            static_text: String::new(),
        }
    }

    #[test]
    fn published_dynamic_fields_survive_serialization_and_legacy_rows_stay_frozen() {
        let legacy = wire(vec![page(150, 0)]);
        let bytes = serde_json::to_vec(&legacy).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("dynamic_fields"));
        let restored: TeletextCustomPagesWire = serde_json::from_slice(&bytes).unwrap();
        assert!(restored.pages[0].dynamic_fields.is_empty());
        assert!(TeletextCustomPagesDocument::from_wire(restored, "g").is_ok());

        let mut original = legacy;
        original.pages[0].dynamic_fields.push(dynamic_field());
        let bytes = serde_json::to_vec(&original).unwrap();
        let restored: TeletextCustomPagesWire = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(restored, original);
        assert!(TeletextCustomPagesDocument::from_wire(restored, "g").is_ok());
    }

    #[test]
    fn refresh_fields_cannot_escape_the_published_dynamic_cell_ranges() {
        let valid = dynamic_field();
        let mut invalid = Vec::new();
        let mut field = valid.clone();
        field.row = 0;
        invalid.push(vec![field]);
        let mut field = valid.clone();
        field.row = 2; // No published row at this location.
        invalid.push(vec![field]);
        let mut field = valid.clone();
        field.column = 39;
        invalid.push(vec![field]);
        let mut field = valid.clone();
        field.subpage = 1;
        invalid.push(vec![field]);
        let mut field = valid.clone();
        field.source = crate::TeletextElementBindingSource::ChannelName;
        invalid.push(vec![field]);
        let mut field = valid.clone();
        field.static_text = "unpublished".to_owned();
        invalid.push(vec![field]);
        invalid.push(vec![valid.clone(), valid.clone()]);
        invalid.push(vec![valid; crate::MAX_TELETEXT_ELEMENT_BINDINGS + 1]);
        for fields in invalid {
            let mut page = page(150, 0);
            page.dynamic_fields = fields;
            assert_eq!(
                TeletextCustomPagesDocument::from_wire(wire(vec![page]), "g"),
                Err(TeletextCustomPagesError::Fields { page: 150 })
            );
        }
    }

    #[test]
    fn rejects_wrong_correlation_duplicates_and_bad_rows() {
        assert_eq!(
            TeletextCustomPagesDocument::from_wire(wire(vec![page(150, 0)]), "other"),
            Err(TeletextCustomPagesError::Correlation)
        );
        assert_eq!(
            TeletextCustomPagesDocument::from_wire(wire(vec![page(150, 0), page(150, 0)]), "g"),
            Err(TeletextCustomPagesError::Duplicate {
                page: 150,
                subcode: 0
            })
        );
        assert_eq!(
            TeletextCustomPagesDocument::from_wire(wire(vec![page(99, 0)]), "g"),
            Err(TeletextCustomPagesError::Address { page: 99 })
        );
        let mut header = page(150, 0);
        header.rows[0].row = 0;
        assert_eq!(
            TeletextCustomPagesDocument::from_wire(wire(vec![header]), "g"),
            Err(TeletextCustomPagesError::Row { page: 150, row: 0 })
        );
        let mut eight_bit = page(150, 0);
        eight_bit.rows[0].cells.replace_range(0..2, "ff");
        assert_eq!(
            TeletextCustomPagesDocument::from_wire(wire(vec![eight_bit]), "g"),
            Err(TeletextCustomPagesError::Row { page: 150, row: 1 })
        );
    }

    #[test]
    fn selection_identity_is_constant_and_valid() {
        let selection = teletext_custom_pages_selection(4);
        assert_eq!(selection, teletext_custom_pages_selection(4));
        assert!(is_teletext_custom_pages_producer(&selection.addon_id));
        assert_eq!(selection.installation.package_sha256.len(), 64);
        assert!(selection
            .installation
            .package_sha256
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit()));
    }
}
