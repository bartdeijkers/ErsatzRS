//! Durable viewer requests and their channel-scoped identities.

use crate::EntityId;
use ersatzrs_time::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Stable lifecycle names shared with the v1 adapter protocol.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum RequestState {
    Pending,
    Accepted,
    Rejected,
    Queued,
    Playing,
    Played,
    Cancelled,
    Expired,
    Failed,
}

/// Source and channel come from authenticated admission. The opaque requester
/// and idempotency key are meaningful only within that source.
#[derive(Clone, Eq, PartialEq)]
pub struct Submission {
    pub channel_id: EntityId,
    pub source_id: String,
    pub requester_id: String,
    pub idempotency_key: String,
    pub media_item_id: EntityId,
}

/// Request projection safe to pass to an authorized source. It omits the
/// requester and the idempotency key.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct VideoRequest {
    pub id: EntityId,
    pub channel_id: EntityId,
    pub media_item_id: EntityId,
    pub state: RequestState,
    pub queue_position: Option<i64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub reason: Option<String>,
}

/// Moderation policy derived from the authenticated source grant.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Admission {
    Moderate,
    AutoApprove,
}

/// Pre-claim commands. The repository checks the current state atomically.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Review {
    Approve,
    Reject,
    Cancel,
}

/// Runtime observations for a particular materialized playout item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PlaybackObservation {
    Started,
    Completed,
    PlaybackFailed,
    CompletionUnconfirmed,
}

/// An authorized status event. Its cursor orders committed transitions.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct RequestEvent {
    pub cursor: i64,
    pub request_id: EntityId,
    pub state: RequestState,
    pub at: DateTime<Utc>,
    pub reason: Option<String>,
}

/// Playable music video exposed by the channel catalogue.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CatalogVideo {
    pub media_item_id: EntityId,
    pub title: String,
    pub artist: String,
    pub duration_ms: i64,
}
