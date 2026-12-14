//! Ephemeral observations of individual outputs, never publication authority.

use serde::{Deserialize, Serialize};

use crate::EntityId;

/// The selected manual origin, with an optional derived guide runtime snapshot.
/// These diagnostics do not grant publication or source authority.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextOutputGenerationObservation {
    pub generation_id: EntityId,
    pub request_id: EntityId,
    pub design_id: EntityId,
    pub revision: i64,
    pub effective: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide_refresh: Option<TeletextGuideRefreshOutputObservation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_fields: Option<TeletextCustomFieldOutputObservation>,
}

/// Response-local field derivation, separate from the immutable manual revision.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextCustomFieldOutputObservation {
    pub revision: u64,
    /// Decimal logical page numbers from the validated published recipe.
    /// Every dynamic field on these pages is blank in this proposed output.
    pub failed_pages: Vec<u16>,
}

/// Explicit automatic-guide association, separate from manual generation IDs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextGuideRefreshOutputObservation {
    pub seed_id: EntityId,
    /// Absence means the retained initial seed, not a fabricated runtime ID.
    pub snapshot_id: Option<EntityId>,
    pub revision: i64,
    pub captured_at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
    pub stale: bool,
    /// Only the independent subset was proposed or acknowledged.
    #[serde(default)]
    pub static_only: bool,
}

/// Requested or last acknowledged output, including explicit absence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextOutputSelectionObservation {
    /// Zero identifies the initial seed, not a later proposal.
    pub sequence: u64,
    pub generation: Option<TeletextOutputGenerationObservation>,
    pub authored: bool,
}

/// Observation state for the latest request on one physical output.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeletextOutputObservationPhase {
    Waiting,
    Applied,
    Rejected,
}

/// A response-owned snapshot. Applied means a sink acknowledgement, not rendering.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextOutputObservation {
    pub epoch: uuid::Uuid,
    pub requested: TeletextOutputSelectionObservation,
    /// Historical last confirmed delivery; it may differ from the latest request.
    pub applied: Option<TeletextOutputSelectionObservation>,
    pub phase: TeletextOutputObservationPhase,
}

/// Bounded host-local observations. Missing entries never imply applied output.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextChannelOutputObservations {
    pub outputs: Vec<TeletextOutputObservation>,
    /// The host cannot account for every active output in this snapshot.
    pub incomplete: bool,
    /// Last terminal transport failure of an authored output on this channel,
    /// kept after that output ended until a later output delivers teletext.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failure: Option<TeletextOutputFailure>,
    /// Last acknowledged blank fields, retained after the output ends until
    /// later delivery recovers them. An unacknowledged proposal cannot clear it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_field_failure: Option<TeletextCustomFieldFailure>,
}

/// Host-local field failure; unrelated pages and audio/video can continue.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextCustomFieldFailure {
    pub pages: Vec<u16>,
    pub at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
}

/// Why an authored output stopped; a stable code, never raw error text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TeletextOutputFailureKind {
    /// The constant-rate output had too few null packets for teletext.
    TransportCapacity,
    /// The output missed its holding or delivery deadline.
    Deadline,
    /// The encoder output ended or failed before teletext could be carried.
    Source,
    /// Any other transport, framing or timing rejection.
    Transport,
}

/// A host-local diagnostic of one terminal authored-output failure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeletextOutputFailure {
    pub kind: TeletextOutputFailureKind,
    pub at: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_observations_keep_absent_fields_without_inventing_success() {
        let generation: TeletextOutputGenerationObservation = serde_json::from_str(
            r#"{"generation_id":3,"request_id":2,"design_id":1,"revision":1,"effective":false}"#,
        )
        .unwrap();
        assert!(generation.custom_fields.is_none());
        let channel: TeletextChannelOutputObservations =
            serde_json::from_str(r#"{"outputs":[],"incomplete":false}"#).unwrap();
        assert!(channel.last_field_failure.is_none());
        assert!(!serde_json::to_string(&generation)
            .unwrap()
            .contains("custom_fields"));
        assert!(!serde_json::to_string(&channel)
            .unwrap()
            .contains("last_field_failure"));
    }
}
