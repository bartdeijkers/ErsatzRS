//! Profile ownership of the application-distributed add-on repository.
use serde::{Deserialize, Serialize};

/// A new profile can bootstrap automatically. Older profiles and recorded removals
/// require an explicit operator decision, even if a newer application ships a bundle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OfficialSourceState {
    Pending,
    #[default]
    Existing,
    Active,
    Removed,
}

/// Source state and the ownership fence displayed to an operator reviewing a change.
#[allow(
    clippy::struct_excessive_bools,
    reason = "The serialized source view exposes separately persisted policy and refresh flags."
)]
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfficialAddonSource {
    pub state: OfficialSourceState,
    pub enabled: bool,
    pub automatic_updates: bool,
    pub downloaded: bool,
    pub last_attempt: Option<String>,
    pub last_success: Option<String>,
    pub next_attempt: Option<String>,
    pub refresh_error: Option<String>,
    pub checking: bool,
    pub manual_pending: bool,
    pub version: Option<String>,
    pub owner_kind: Option<String>,
    pub owner_token: String,
}
