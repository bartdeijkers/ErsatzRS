//! Host-owned producer `ersatzrs.host.custom-pages` (ADR 0120 amendment of
//! 2026-11-07).
//!
//! Each enabled channel link contributes one page with all its subpages. Rows
//! 1–24 come from the element with bound fields filled; row 0 stays the
//! channel's header. Enhancement packets are not carried. A page that cannot
//! be produced blocks the whole Check with a per-page reason; nothing is
//! silently dropped, truncated or given precedence.

use std::collections::BTreeMap;
use std::time::Instant;

use ersatzrs_addon_contract as wire;
use ersatzrs_domain::{
    is_teletext_custom_pages_producer, teletext_element_page_label, EntityId,
    TeletextCustomPageWire, TeletextCustomPagesWire, TeletextCustomRowWire, TeletextElementBinding,
    TeletextElementBindingSource, TeletextProfileValue, TeletextSelectionSnapshot,
    TELETEXT_CUSTOM_PAGES_SCHEMA,
};
use ersatzrs_time::{DateTime, Utc};

use super::fields::{apply_field_values, find_field_markers};
use super::model::ElementPage;
use super::{teletext_element_page, TeletextElement, TeletextElementError};
use crate::teletext_profiles::{TeletextProfileRuntimeError, TeletextProfileRuntimeReceipt};
use crate::ApplicationServices;

/// Why one linked page cannot be broadcast. Shown per page in the admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomPageIssueKind {
    /// The element is gone or its stored page can no longer be read.
    Unreadable,
    /// The page number uses hexadecimal digits that receivers cannot select.
    PageNumber,
    /// A field marker has no data source, so marker text would be broadcast.
    UnsetField,
    /// Another enabled custom page on this channel uses the same number.
    DuplicatePage,
    /// A double-height line hides text on the row below it, or sits on row
    /// 23 or 24 where it has no room. Receivers would not show those bytes,
    /// so the page is refused instead of silently dropping them.
    DoubleHeight,
    /// The page lies inside the declared range of an enabled add-on.
    AddonRange { addon_id: String },
}

/// One blocked page, named by its link and display page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomPageIssue {
    pub link_id: EntityId,
    pub element_id: EntityId,
    pub element_name: String,
    /// Display page, e.g. "150".
    pub page: String,
    pub kind: CustomPageIssueKind,
}

/// Outcome of preparing a channel's custom pages at one moment.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomPagesPlan {
    pub pages: Vec<TeletextCustomPageWire>,
    pub issues: Vec<CustomPageIssue>,
}

impl CustomPagesPlan {
    /// True when every enabled link can be broadcast.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Subcode for subpage `index` of `count`: a single page uses 0000, a
/// rotating page numbers its subpages 0001, 0002, … in the usual BCD form.
fn subcode(index: usize, count: usize) -> u16 {
    if count <= 1 {
        return 0;
    }
    let number = u16::try_from(index + 1).unwrap_or(u16::MAX).min(79);
    ((number / 10) << 4) | (number % 10)
}

/// Decimal display page of a stored page number, or `None` for hexadecimal
/// pages (for example 1A0) that receivers cannot select by number.
fn display_page(stored: u16) -> Option<u16> {
    let label = teletext_element_page_label(stored);
    label
        .parse::<u16>()
        .ok()
        .filter(|page| (100..=899).contains(page))
}

/// True when a double-height control (or a double-size control on row 23
/// or 24) would hide or cut off coded text, matching the encoder's
/// no-hidden-row rule for rows 1–24.
fn hides_text_under_double_height(rows: &[[u8; 40]]) -> bool {
    (1..=24_usize).any(|row| {
        let cells = &rows[row];
        let double_height = cells.contains(&0x0d);
        if !double_height && !cells.contains(&0x0f) {
            return false;
        }
        row >= 23 || (double_height && rows[row + 1].iter().any(|&code| code != b' '))
    })
}

/// The editor and the channel compiler share the same physical body. The
/// receiver owns row zero. Library previews have no channel navigation or
/// publication authority.
#[must_use]
pub fn element_preview_page(
    element: &TeletextElement,
    subpage: &super::model::ElementSubpage,
) -> Option<TeletextCustomPageWire> {
    Some(TeletextCustomPageWire {
        element_id: element.id,
        element_revision: element.revision,
        page: display_page(element.page_number)?,
        subcode: 0,
        national_option: subpage.national_option(),
        cycle_seconds: Some(element.cycle_seconds),
        rows: physical_rows(subpage),
        dynamic_fields: Vec::new(),
        channel_links: Vec::new(),
    })
}

fn physical_rows(subpage: &super::model::ElementSubpage) -> Vec<TeletextCustomRowWire> {
    (1..=24_u8)
        .map(|row| TeletextCustomRowWire::new(row, &subpage.rows[usize::from(row)]))
        .collect()
}

fn fasttext_links(
    instance: Option<&ersatzrs_domain::TeletextElementInstance>,
    uploaded: Option<[u16; 6]>,
) -> Vec<ersatzrs_domain::TeletextNavigationLink> {
    use ersatzrs_domain::{
        TeletextNavigationLink, TeletextNavigationRole as R, TeletextNavigationTarget,
        TeletextPageNumber,
    };
    // Same slots as teletext_export_project::fast_links and X/27/0. The fifth
    // slot is reserved. A channel can explicitly clear a colour or disable it
    // for this edition. Neither operation may revive an uploaded destination.
    [
        (0, "red", R::Red),
        (1, "green", R::Green),
        (2, "yellow", R::Yellow),
        (3, "blue", R::Cyan),
        (5, "index", R::Index),
    ]
    .into_iter()
    .filter_map(|(slot, key, role)| {
        if instance.is_some_and(|i| i.inactive_keys.iter().any(|k| k == key)) {
            return None;
        }
        let page = match instance.and_then(|i| i.links.get(key)) {
            Some(target) => (*target)?,
            None => TeletextPageNumber::new(display_page(uploaded?[slot])?).ok()?,
        };
        Some(TeletextNavigationLink {
            role,
            target: TeletextNavigationTarget {
                page,
                subcode: None,
            },
        })
    })
    .collect()
}

fn apply_instance(
    element: &mut TeletextElement,
    page: &mut ElementPage,
    options: &ersatzrs_domain::TeletextElementInstance,
) -> Result<(), TeletextElementError> {
    use ersatzrs_domain::{TeletextElementBindingSource, TeletextInstanceSheet};
    if let Some(interval) = options.interval {
        if !(1..=600).contains(&interval) {
            return Err(TeletextElementError::InvalidCycle);
        }
        element.cycle_seconds = interval;
    }
    let inherited;
    let sheets = if options.subpages.is_empty() {
        inherited = (1..=page.subpages.len())
            .map(|part| TeletextInstanceSheet {
                part: u16::try_from(part).unwrap_or(u16::MAX),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        &inherited
    } else {
        &options.subpages
    };
    if sheets.len() > 64 {
        return Err(TeletextElementError::InvalidBindings);
    }
    let mut selected = Vec::new();
    let mut bindings = Vec::new();
    for (ordinal, sheet) in sheets.iter().enumerate() {
        let source = sheet
            .part
            .checked_sub(1)
            .ok_or(TeletextElementError::InvalidBindings)?;
        selected.push(
            page.subpages
                .get(usize::from(source))
                .ok_or(TeletextElementError::InvalidBindings)?
                .clone(),
        );
        for original in element.bindings.iter().filter(|b| b.subpage == source) {
            let mut binding = original.clone();
            binding.subpage =
                u16::try_from(ordinal).map_err(|_| TeletextElementError::InvalidBindings)?;
            if let Some(text) = sheet
                .fields
                .get(&binding.field)
                .or_else(|| options.fields.get(&binding.field))
            {
                if text.chars().count() > usize::from(binding.length)
                    || text.chars().any(char::is_control)
                {
                    return Err(TeletextElementError::InvalidBindings);
                }
                binding.source = TeletextElementBindingSource::Static;
                binding.static_text.clone_from(text);
            }
            bindings.push(binding);
        }
    }
    page.subpages = selected;
    element.bindings = bindings;
    Ok(())
}

/// True when a field marker has no data source, or a binding is left unset,
/// so marker text would be broadcast.
fn has_unset_field(page: &ElementPage, element: &TeletextElement) -> bool {
    find_field_markers(page).iter().any(|marker| {
        !element.bindings.iter().any(|binding| {
            binding.source != TeletextElementBindingSource::Unset
                && binding.subpage == marker.subpage
                && binding.row == marker.row
                && binding.column <= marker.column
                && binding.column + binding.length >= marker.column + marker.length
        })
    }) || element
        .bindings
        .iter()
        .any(|binding| binding.source == TeletextElementBindingSource::Unset)
}

/// Freeze only this subpage's refreshable fields, without obsolete fixed text.
fn dynamic_fields(
    bindings: &[TeletextElementBinding],
    subpage: usize,
) -> Vec<TeletextElementBinding> {
    bindings
        .iter()
        .filter(|field| usize::from(field.subpage) == subpage && field.source.is_dynamic())
        .cloned()
        .map(|mut field| {
            field.subpage = 0;
            field.static_text.clear();
            field
        })
        .collect()
}

/// Declared page ranges of the enabled add-ons in a selection.
fn apply_guide_reservations(
    ranges: &mut Vec<(String, u16, u16)>,
    guide_layout: Option<&str>,
) -> Result<(), TeletextElementError> {
    const GUIDE: &str = "org.ersatzrs.addon.tvguide-teletext";
    if let Some(layout) = guide_layout {
        #[derive(serde::Deserialize)]
        struct Assignment {
            page: ersatzrs_domain::TeletextPageNumber,
        }
        let assignments: Vec<Assignment> =
            serde_json::from_str(layout).map_err(|_| TeletextElementError::InvalidBindings)?;
        ranges.retain(|(addon, _, _)| addon != GUIDE);
        ranges.extend(
            assignments
                .into_iter()
                .map(|entry| (GUIDE.to_owned(), entry.page.get(), entry.page.get())),
        );
    }
    Ok(())
}

fn addon_ranges<'a>(
    bindings: impl Iterator<Item = (&'a str, &'a [ersatzrs_domain::TeletextProfileSetting])>,
) -> Vec<(String, u16, u16)> {
    let literal = |settings: &[ersatzrs_domain::TeletextProfileSetting], key: &str| {
        settings
            .iter()
            .find_map(|setting| match (&setting.value, setting.key == key) {
                (TeletextProfileValue::Literal(value), true) => value.trim().parse::<u16>().ok(),
                _ => None,
            })
    };
    bindings
        .filter(|(addon, _)| !is_teletext_custom_pages_producer(addon))
        .filter_map(|(addon, settings)| {
            let start = literal(settings, "PAGE_START")?;
            let end = literal(settings, "PAGE_END").unwrap_or(start).max(start);
            Some((addon.to_owned(), start, end))
        })
        .collect()
}

fn effective_addon_ranges(
    selection: &ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot,
) -> Vec<(String, u16, u16)> {
    addon_ranges(
        selection
            .bindings
            .iter()
            .filter_map(|binding| match binding {
                ersatzrs_domain::TeletextEffectiveBindingSnapshot::Base(base) => {
                    Some((base.addon_id.as_str(), base.effective_settings.as_slice()))
                }
                ersatzrs_domain::TeletextEffectiveBindingSnapshot::Scripted(scope) => {
                    match &scope.interval.state {
                        ersatzrs_domain::TeletextOverrideState::Enabled(candidate) => Some((
                            candidate.addon_id.as_str(),
                            candidate.effective_settings.as_slice(),
                        )),
                        ersatzrs_domain::TeletextOverrideState::Off { .. } => None,
                    }
                }
            }),
    )
}

/// Copy a bounded historical source into a fresh invocation correlation. Guide
/// refresh must not adopt later element/link edits or rerun their admission.
/// Full selected-contract and aggregate validation remains with the caller.
pub(crate) fn reproduce_published_custom_pages(
    selection: TeletextSelectionSnapshot,
    input: &[u8],
    deadline: Instant,
    published: &TeletextCustomPagesWire,
) -> Result<TeletextProfileRuntimeReceipt, TeletextProfileRuntimeError> {
    if !is_teletext_custom_pages_producer(&selection.addon_id) {
        return Err(TeletextProfileRuntimeError::Unsupported);
    }
    let request = wire::TeletextPagesRequest::from_json_for_schema(
        input,
        selection.contract.schema_version(),
    )
    .map_err(|_| TeletextProfileRuntimeError::InvalidRequest)?;
    if Instant::now() >= deadline {
        return Err(TeletextProfileRuntimeError::TimedOut);
    }
    ersatzrs_domain::TeletextCustomPagesDocument::from_wire(
        published.clone(),
        &published.generation,
    )
    .map_err(|_| TeletextProfileRuntimeError::Failed)?;
    let mut document = published.clone();
    document.generation.clone_from(&request.generation);
    let stdout = serde_json::to_vec(&document).map_err(|_| TeletextProfileRuntimeError::Failed)?;
    if Instant::now() >= deadline {
        return Err(TeletextProfileRuntimeError::TimedOut);
    }
    Ok(TeletextProfileRuntimeReceipt {
        stdout,
        selection,
        generation: request.generation,
    })
}

impl ApplicationServices {
    /// Prepare the enabled custom pages of one channel with fields filled for
    /// `now`, and list every page that blocks Check.
    /// # Errors
    /// Storage failures and a missing library or channel.
    pub async fn plan_teletext_custom_pages(
        &self,
        channel_id: EntityId,
        now: DateTime<Utc>,
    ) -> Result<CustomPagesPlan, TeletextElementError> {
        self.plan_teletext_custom_pages_in_selection(channel_id, now, None, None)
            .await
    }

    async fn teletext_custom_page_ranges(
        &self,
        channel_id: EntityId,
        effective: Option<&ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot>,
    ) -> Vec<(String, u16, u16)> {
        // Without a readable selection the add-on side fails Check by itself.
        match effective {
            Some(selection) => effective_addon_ranges(selection),
            None => self
                .observe_channel_teletext_document_selection(channel_id)
                .await
                .map_or_default(|selection| {
                    addon_ranges(selection.bindings.iter().map(|binding| {
                        (
                            binding.addon_id.as_str(),
                            binding.effective_settings.as_slice(),
                        )
                    }))
                }),
        }
    }

    /// Check the channel library against the exact set of guide page assignments.
    /// Other installed producers keep their own range reservations.
    pub async fn plan_teletext_custom_pages_with_layout(
        &self,
        channel_id: EntityId,
        now: DateTime<Utc>,
        guide_layout: Option<&str>,
    ) -> Result<CustomPagesPlan, TeletextElementError> {
        self.plan_teletext_custom_pages_in_selection(channel_id, now, None, guide_layout)
            .await
    }

    async fn plan_teletext_custom_pages_in_selection(
        &self,
        channel_id: EntityId,
        now: DateTime<Utc>,
        effective: Option<&ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot>,
        guide_layout: Option<&str>,
    ) -> Result<CustomPagesPlan, TeletextElementError> {
        let links: Vec<_> = self
            .channel_teletext_elements(channel_id)
            .await?
            .into_iter()
            .filter(|link| link.enabled)
            .collect();
        self.plan_links(channel_id, now, effective, links, guide_layout)
            .await
    }

    /// Render a proposed set with the same field resolution as the channel producer.
    /// Preview holds no membership or publication authority.
    pub async fn preview_teletext_instances(
        &self,
        channel_id: EntityId,
        proposed: &[ersatzrs_domain::TeletextAtlasElement],
        guide_layout: Option<&str>,
        now: DateTime<Utc>,
    ) -> Result<CustomPagesPlan, TeletextElementError> {
        let links = proposed
            .iter()
            .map(|p| ersatzrs_domain::ChannelTeletextElement {
                id: 0,
                channel_id,
                element_id: p.element_id,
                element_name: String::new(),
                page_number: Some(p.page),
                effective_page_number: p.page,
                enabled: true,
                instance: Some(p.instance.clone()),
            })
            .collect();
        self.plan_links(channel_id, now, None, links, guide_layout)
            .await
    }

    async fn plan_links(
        &self,
        channel_id: EntityId,
        now: DateTime<Utc>,
        effective: Option<&ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot>,
        links: Vec<ersatzrs_domain::ChannelTeletextElement>,
        guide_layout: Option<&str>,
    ) -> Result<CustomPagesPlan, TeletextElementError> {
        if links.is_empty() {
            return Ok(CustomPagesPlan::default());
        }
        let values = self
            .teletext_element_field_values(channel_id, now)
            .await?
            .ok_or(TeletextElementError::NotFound)?;
        let mut ranges = self
            .teletext_custom_page_ranges(channel_id, effective)
            .await;
        apply_guide_reservations(&mut ranges, guide_layout)?;
        let mut uses: BTreeMap<u16, usize> = BTreeMap::new();
        for link in &links {
            *uses.entry(link.effective_page_number).or_default() += 1;
        }
        let mut plan = CustomPagesPlan::default();
        for link in &links {
            let label = teletext_element_page_label(link.effective_page_number);
            let issue = |kind| CustomPageIssue {
                link_id: link.id,
                element_id: link.element_id,
                element_name: link.element_name.clone(),
                page: label.clone(),
                kind,
            };
            let Some(page_number) = display_page(link.effective_page_number) else {
                plan.issues.push(issue(CustomPageIssueKind::PageNumber));
                continue;
            };
            if uses.get(&link.effective_page_number).copied().unwrap_or(0) > 1 {
                plan.issues.push(issue(CustomPageIssueKind::DuplicatePage));
                continue;
            }
            if let Some((addon_id, _, _)) = ranges
                .iter()
                .find(|(_, start, end)| (*start..=*end).contains(&page_number))
            {
                plan.issues.push(issue(CustomPageIssueKind::AddonRange {
                    addon_id: addon_id.clone(),
                }));
                continue;
            }
            let mut element = match self.get_teletext_element(link.element_id).await {
                Ok(Some(element)) => element,
                Ok(None) | Err(TeletextElementError::Storage) => {
                    plan.issues.push(issue(CustomPageIssueKind::Unreadable));
                    continue;
                }
                Err(error) => return Err(error),
            };
            let Ok(mut page) = teletext_element_page(&element) else {
                plan.issues.push(issue(CustomPageIssueKind::Unreadable));
                continue;
            };
            if let Some(options) = &link.instance {
                apply_instance(&mut element, &mut page, options)?;
            }
            if has_unset_field(&page, &element) {
                plan.issues.push(issue(CustomPageIssueKind::UnsetField));
                continue;
            }
            let filled = apply_field_values(&page, &element.bindings, &values);
            if filled
                .subpages
                .iter()
                .any(|subpage| hides_text_under_double_height(&subpage.rows))
            {
                plan.issues.push(issue(CustomPageIssueKind::DoubleHeight));
                continue;
            }
            let count = filled.subpages.len();
            for (index, subpage) in filled.subpages.iter().enumerate() {
                plan.pages.push(TeletextCustomPageWire {
                    channel_links: fasttext_links(link.instance.as_ref(), subpage.fast_links),
                    element_id: element.id,
                    element_revision: element.revision,
                    page: page_number,
                    subcode: subcode(index, count),
                    national_option: subpage.national_option(),
                    cycle_seconds: Some(element.cycle_seconds),
                    rows: physical_rows(subpage),
                    dynamic_fields: dynamic_fields(&element.bindings, index),
                });
            }
        }
        Ok(plan)
    }

    /// Run the host producer for one invocation of the channel selection.
    /// The request supplies the correlation and the moment fields describe.
    /// # Errors
    /// Rejects an invalid request, an expired deadline and any blocked page.
    pub(crate) async fn produce_teletext_custom_pages(
        &self,
        selection: TeletextSelectionSnapshot,
        input: &[u8],
        deadline: Instant,
        effective: Option<&ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot>,
        guide_layout: Option<&str>,
    ) -> Result<TeletextProfileRuntimeReceipt, TeletextProfileRuntimeError> {
        if !is_teletext_custom_pages_producer(&selection.addon_id) {
            return Err(TeletextProfileRuntimeError::Unsupported);
        }
        let request = wire::TeletextPagesRequest::from_json_for_schema(
            input,
            selection.contract.schema_version(),
        )
        .map_err(|_| TeletextProfileRuntimeError::InvalidRequest)?;
        if Instant::now() >= deadline {
            return Err(TeletextProfileRuntimeError::TimedOut);
        }
        let plan = self
            .plan_teletext_custom_pages_in_selection(
                selection.channel_id,
                request.captured_at,
                effective,
                guide_layout,
            )
            .await
            .map_err(|_| TeletextProfileRuntimeError::IoFailed)?;
        if Instant::now() >= deadline {
            return Err(TeletextProfileRuntimeError::TimedOut);
        }
        if !plan.is_ready() || plan.pages.is_empty() {
            return Err(TeletextProfileRuntimeError::Failed);
        }
        let stdout = serde_json::to_vec(&TeletextCustomPagesWire {
            schema: TELETEXT_CUSTOM_PAGES_SCHEMA.to_owned(),
            generation: request.generation.clone(),
            pages: plan.pages,
        })
        .map_err(|_| TeletextProfileRuntimeError::Failed)?;
        Ok(TeletextProfileRuntimeReceipt {
            stdout,
            selection,
            generation: request.generation,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_published_subpage_carries_only_its_own_normalized_dynamic_bindings() {
        let field = |subpage, source| TeletextElementBinding {
            field: "field".to_owned(),
            subpage,
            row: 1,
            column: 2,
            length: 8,
            source,
            static_text: "older static value".to_owned(),
        };
        let bindings = vec![
            field(0, TeletextElementBindingSource::NowTitle),
            field(1, TeletextElementBindingSource::Time),
            field(1, TeletextElementBindingSource::ChannelName),
            field(1, TeletextElementBindingSource::Static),
        ];
        let saved = dynamic_fields(&bindings, 1);
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].source, TeletextElementBindingSource::Time);
        assert_eq!(saved[0].subpage, 0);
        assert_eq!((saved[0].row, saved[0].column, saved[0].length), (1, 2, 8));
        assert!(saved[0].static_text.is_empty());
        assert_eq!(bindings[1].subpage, 1);
        assert_eq!(bindings[1].static_text, "older static value");
        assert!(dynamic_fields(&bindings, 2).is_empty());
    }

    #[test]
    fn uploaded_fastlinks_respect_instance_overrides_and_disabled_destinations() {
        use ersatzrs_domain::{
            TeletextElementInstance, TeletextNavigationRole as R, TeletextPageNumber,
        };
        let links = Some([0x101, 0x202, 0x303, 0x404, 0x505, 0x800]);
        let mut instance = TeletextElementInstance::default();
        instance
            .links
            .insert("red".into(), Some(TeletextPageNumber::new(159).unwrap()));
        instance.links.insert("green".into(), None);
        instance.inactive_keys.push("yellow".into());
        let actual: Vec<_> = fasttext_links(Some(&instance), links)
            .into_iter()
            .map(|link| (link.role, link.target.page.get()))
            .collect();
        assert_eq!(actual, [(R::Red, 159), (R::Cyan, 404), (R::Index, 800)]);
        assert!(fasttext_links(None, Some([0x8ff; 6])).is_empty());
        assert!(fasttext_links(None, None).is_empty());
    }

    #[test]
    fn subcodes_follow_rotating_page_convention() {
        assert_eq!(subcode(0, 1), 0x0000);
        assert_eq!(subcode(0, 3), 0x0001);
        assert_eq!(subcode(9, 12), 0x0010);
        assert_eq!(subcode(11, 12), 0x0012);
    }

    #[test]
    fn text_under_a_double_height_line_is_detected() {
        let mut rows = [[b' '; 40]; 26];
        rows[1][0] = 0x0d;
        assert!(!hides_text_under_double_height(&rows));
        rows[2][5] = b'X';
        assert!(hides_text_under_double_height(&rows));
        let mut rows = [[b' '; 40]; 26];
        rows[23][0] = 0x0f;
        assert!(hides_text_under_double_height(&rows));
    }

    #[test]
    fn hexadecimal_pages_are_not_display_pages() {
        assert_eq!(display_page(0x150), Some(150));
        assert_eq!(display_page(0x1a0), None);
        assert_eq!(display_page(0x0ff), None);
    }
    #[test]
    fn effective_ranges_use_selected_scripted_settings_and_exclude_off_and_host() {
        use ersatzrs_domain::{
            TeletextEffectiveBindingSnapshot as Binding, TeletextEffectiveChannelSelectionSnapshot,
            TeletextOverrideInterval, TeletextOverrideState, TeletextProfileCandidateSnapshot,
            TeletextProfileSetting, TeletextPublishedOverride,
        };
        let settings = |start: &str, end: &str| {
            vec![
                TeletextProfileSetting {
                    key: "PAGE_START".to_owned(),
                    value: TeletextProfileValue::Literal(start.to_owned()),
                },
                TeletextProfileSetting {
                    key: "PAGE_END".to_owned(),
                    value: TeletextProfileValue::Literal(end.to_owned()),
                },
            ]
        };
        let host = ersatzrs_domain::teletext_custom_pages_selection(1);
        let mut base = host.clone();
        base.addon_id = "org.example.base".to_owned();
        base.effective_settings = settings("300", "309");
        let now = Utc::now();
        let scope = |state| {
            Binding::Scripted(TeletextPublishedOverride {
                playout_id: 1,
                interval: TeletextOverrideInterval {
                    start: now,
                    finish: now + ersatzrs_time::Duration::minutes(5),
                    state,
                },
            })
        };
        let selection = TeletextEffectiveChannelSelectionSnapshot {
            channel_id: 1,
            valid_until: Some(now + ersatzrs_time::Duration::minutes(5)),
            bindings: vec![
                Binding::Base(host.clone()),
                Binding::Base(base),
                scope(TeletextOverrideState::Off {
                    channel_id: 1,
                    addon_id: "org.example.off".to_owned(),
                }),
                scope(TeletextOverrideState::Enabled(
                    TeletextProfileCandidateSnapshot {
                        contract: host.contract,
                        channel_id: 1,
                        addon_id: "org.example.target".to_owned(),
                        profile_id: 2,
                        profile_revision: 4,
                        installation: host.installation,
                        effective_settings: settings("150", "159"),
                    },
                )),
            ],
        };
        assert_eq!(
            effective_addon_ranges(&selection),
            vec![
                ("org.example.base".to_owned(), 300, 309),
                ("org.example.target".to_owned(), 150, 159),
            ]
        );
    }
}
