//! Shared element group editor and review contracts. Page numbers use the
//! packed magazine format of the teletext library, including channel overrides.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupCatalog {
    pub snapshot: String,
    pub groups: Vec<GroupDraft>,
    pub teletext: Vec<GroupPage>,
    pub graphics: Vec<GroupGraphic>,
    pub channels: Vec<GroupChannel>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupPage {
    pub id: i64,
    pub name: String,
    pub page: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupGraphic {
    pub id: i64,
    pub name: String,
    pub kind: i32,
    pub missing: bool,
    pub portable: bool,
    pub fonts: Vec<String>,
    pub images: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupChannel {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub pending: bool,
    pub teletext_enabled: bool,
}

/// The proposed group membership. Only a new group has zero ID and revision.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupDraft {
    pub id: i64,
    pub revision: i64,
    pub name: String,
    pub teletext: Vec<i64>,
    pub graphics: Vec<i64>,
    pub channels: Vec<i64>,
    pub choices: Vec<GroupChoice>,
    pub exportable: bool,
    pub rename_for_export: bool,
    pub catalog_token: String,
}

/// A reviewed page override. A missing page skips the entire new channel.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupChoice {
    pub channel_id: i64,
    pub element_id: i64,
    pub page: Option<u16>,
}

/// Bound to the current definitions, channel instances and submitted choices.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupReview {
    pub token: String,
    pub conflicts: Vec<GroupConflict>,
    pub impacts: Vec<GroupImpact>,
    pub blocked: bool,
    pub ready: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupConflict {
    pub channel_id: i64,
    pub element_id: i64,
    pub page: u16,
    pub proposal: u16,
    pub reuse: bool,
}

/// Independent before/after flags for a channel's membership, content and publication.
#[allow(
    clippy::struct_excessive_bools,
    reason = "Independent change and publication indicators are serialized for the review table"
)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupImpact {
    pub channel_id: i64,
    pub added: bool,
    pub removed: bool,
    pub skipped: bool,
    pub graphics_changed: bool,
    pub teletext_changed: bool,
    pub pending: bool,
    pub retained: Vec<i64>,
    pub retained_pages: Vec<GroupChoice>,
    pub retained_graphics: Vec<i64>,
    pub pages: Vec<GroupChoice>,
}

/// Stable, platform-independent ZIP name, including an ID for ambiguous slugs.
#[must_use]
pub fn group_filename(group: &GroupDraft) -> String {
    let mut slug = String::new();
    for ch in group.name.chars().flat_map(char::to_lowercase).take(52) {
        if ch.is_alphanumeric() {
            slug.push(ch);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let slug = if slug.is_empty() { "group" } else { slug };
    format!("element-group-{}-{slug}.zip", group.id)
}
