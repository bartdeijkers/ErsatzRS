//! Storage-neutral durable submission and moderation operations.

use super::Result;
use async_trait::async_trait;
use ersatzrs_domain::jukebox::{
    Admission, PlaybackObservation, RequestEvent, Review, Submission, VideoRequest,
};
use ersatzrs_domain::EntityId;
use ersatzrs_time::{DateTime, Utc};

/// Actor scope already authenticated by the application boundary.
pub enum RequestActor<'a> {
    /// Operator of the selected channel.
    Operator,
    /// Adapter actions are restricted to the source's own requests.
    Source(&'a str),
}

/// Cursor for queue history or the identity of a single submission.
pub enum RequestQuery {
    /// Up to 100 requests in ascending identity order.
    After(EntityId),
    /// The matching request, if visible to the caller.
    ById(EntityId),
}

/// Outcome of an authenticated submission.
#[derive(Debug, PartialEq, Eq)]
pub enum SubmitOutcome {
    /// Newly recorded request or idempotent replay.
    Recorded(VideoRequest),
    /// Source exhausted its durable rolling submission quota.
    RateLimited,
}

/// Channel policy evaluated against facts read under the ledger's writer lock.
pub trait JukeboxPolicy: Send + Sync {
    /// Maximum new submissions from one source/channel in a rolling minute.
    fn submissions_per_minute(&self) -> i64;
    /// Time to keep unclaimed requests eligible from their initial submission.
    fn request_lifetime(&self) -> ersatzrs_time::Duration;
    /// Earliest permitted repeat for this video and its known artists.
    fn earliest_repeat(
        &self,
        video_start: Option<DateTime<Utc>>,
        artist_start: Option<DateTime<Utc>>,
    ) -> Option<DateTime<Utc>>;
}

/// Accepted defaults from ADR 0141.
pub struct DefaultJukeboxPolicy;

impl JukeboxPolicy for DefaultJukeboxPolicy {
    fn submissions_per_minute(&self) -> i64 {
        10
    }
    fn request_lifetime(&self) -> ersatzrs_time::Duration {
        ersatzrs_time::Duration::hours(24)
    }
    fn earliest_repeat(
        &self,
        video_start: Option<DateTime<Utc>>,
        artist_start: Option<DateTime<Utc>>,
    ) -> Option<DateTime<Utc>> {
        video_start
            .map(|at| at + ersatzrs_time::Duration::minutes(60))
            .max(artist_start.map(|at| at + ersatzrs_time::Duration::minutes(15)))
    }
}

/// Persist a request and its observable events within the same transaction.
#[async_trait]
pub trait JukeboxRepository: Send + Sync {
    /// Replay identical submissions before applying quota and duplicate checks.
    async fn submit(
        &self,
        submission: &Submission,
        admission: Admission,
        now: DateTime<Utc>,
    ) -> Result<SubmitOutcome>;

    /// Apply a moderation or cancellation decision under the writer lock.
    async fn review(
        &self,
        channel_id: EntityId,
        id: EntityId,
        actor: RequestActor<'_>,
        action: Review,
        now: DateTime<Utc>,
    ) -> Result<VideoRequest>;

    /// Return a source-scoped page or one specific request after applying due expiry.
    async fn requests(
        &self,
        channel_id: EntityId,
        actor: RequestActor<'_>,
        query: RequestQuery,
        now: DateTime<Utc>,
    ) -> Result<Vec<VideoRequest>>;

    /// Record observed playout for the linked item. Ordinary items are ignored.
    async fn observe(
        &self,
        item_id: EntityId,
        observation: PlaybackObservation,
        now: DateTime<Utc>,
    ) -> Result<()>;

    /// Reconcile unclaimed expiry and lost or elapsed materializations on host startup.
    /// A surviving in-flight item retains its original identity.
    async fn recover(&self, now: DateTime<Utc>) -> Result<()>;

    /// Read a bounded, ordered page after the last acknowledged event.
    async fn events(
        &self,
        channel_id: EntityId,
        actor: RequestActor<'_>,
        after: i64,
    ) -> Result<Vec<RequestEvent>>;
}

/// Channel catalogue shared by submission and scheduling.
#[async_trait]
pub trait JukeboxCatalog: Send + Sync {
    /// Bind an opted-in channel to its regular collection. None disables requests.
    async fn configure_collection(
        &self,
        channel_id: EntityId,
        collection_id: Option<EntityId>,
    ) -> Result<()>;

    /// Search playable music videos after a catalogue identity, in identity order.
    async fn search(
        &self,
        channel_id: EntityId,
        query: &str,
        after: EntityId,
    ) -> Result<Vec<ersatzrs_domain::jukebox::CatalogVideo>>;
}

/// Supplies the UTC instant shared by admission, policy and persistence.
pub trait JukeboxClock: Send + Sync {
    /// Read once per operation.
    fn now(&self) -> DateTime<Utc>;
}

/// Production clock for jukebox use cases.
pub struct SystemJukeboxClock;

impl JukeboxClock for SystemJukeboxClock {
    fn now(&self) -> DateTime<Utc> {
        Utc::now()
    }
}

/// Capabilities granted to a source on one channel. Read access is implicit.
#[derive(Clone, Copy, Default, serde::Deserialize, serde::Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SourceRights {
    /// May submit new requests.
    pub can_submit: bool,
    /// May cancel requests from this source.
    pub can_cancel: bool,
    /// Submissions may enter the accepted queue immediately.
    pub automatic_approval: bool,
}

/// Operator-owned source credentials and channel grants.
#[async_trait]
pub trait JukeboxAccess: Send + Sync {
    /// Issue a new random bearer for this source, rotating any previous one.
    async fn issue(&self, source: &str) -> Result<String>;
    /// Revoke a source and its grants immediately.
    async fn revoke(&self, source: &str) -> Result<()>;
    /// Grant channel access, or remove that grant.
    async fn grant(
        &self,
        source: &str,
        channel: EntityId,
        rights: Option<SourceRights>,
    ) -> Result<()>;
    /// Authenticate a digest of a high-entropy bearer and resolve its current grant.
    async fn resolve(
        &self,
        digest: &[u8; 32],
        channel: EntityId,
    ) -> Result<Option<(String, SourceRights)>>;
}

/// Operator-only aggregate measurements with bounded state labels.
#[derive(Default, Debug, serde::Serialize)]
pub struct JukeboxMetrics {
    /// Number of channels with a catalogue binding.
    pub configured_channels: i64,
    /// Unexpired requests waiting for approval or scheduling.
    pub queue_depth: i64,
    /// Age of the oldest waiting request, in seconds.
    pub oldest_wait_seconds: i64,
    /// Total committed events by durable state.
    pub transitions: std::collections::BTreeMap<String, i64>,
    /// Grants on channels with no configured catalogue.
    pub invalid_grants: i64,
    /// Channels whose saved viewer binding needs a compatible enabled producer or video profile.
    pub unavailable_viewer_channels: i64,
    /// Distinct waiting or reserved videos unavailable in their channel catalogue.
    pub unavailable_media: i64,
    /// Outstanding reservations past their finish or missing their playout item.
    pub stalled_claims: i64,
    /// Scheduling or playback handoffs that failed in the preceding 24 hours.
    pub failed_handoffs_last_day: i64,
}

/// Read monitoring facts from one consistent ledger snapshot.
#[async_trait]
pub trait JukeboxMonitoring: Send + Sync {
    /// Collect queue counters and operational diagnostics at the supplied instant.
    async fn metrics(&self, now: DateTime<Utc>) -> Result<JukeboxMetrics>;
}
