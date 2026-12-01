//! Video-jukebox commands for an authenticated adapter or channel operator.

use ersatzrs_core::repositories::jukebox::{
    JukeboxCatalog, JukeboxClock, JukeboxRepository, RequestActor, RequestQuery, SourceRights,
    SubmitOutcome,
};
use ersatzrs_core::repositories::Result;
use ersatzrs_domain::jukebox::{
    Admission, CatalogVideo, PlaybackObservation, RequestEvent, Review, Submission, VideoRequest,
};
use ersatzrs_domain::EntityId;

/// Authority resolved by the host for one source on one channel.
#[derive(Clone)]
pub struct SourceGrant {
    pub channel_id: EntityId,
    pub source_id: String,
    pub rights: SourceRights,
}

/// Fields controlled by the adapter. Source and channel authority are
/// supplied separately so a payload cannot override the authenticated grant.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ViewerRequest {
    pub media_item_id: EntityId,
    pub requester_id: String,
    pub idempotency_key: String,
}

/// Search catalogue identities available to this adapter on its granted channel.
pub async fn search(
    catalog: &dyn JukeboxCatalog,
    grant: &SourceGrant,
    query: &str,
    after: EntityId,
) -> Result<Vec<CatalogVideo>> {
    catalog.search(grant.channel_id, query, after).await
}

/// Return only status transitions visible to this adapter after its last cursor.
pub async fn events(
    ledger: &dyn JukeboxRepository,
    grant: &SourceGrant,
    after: i64,
) -> Result<Vec<RequestEvent>> {
    ledger
        .events(
            grant.channel_id,
            RequestActor::Source(&grant.source_id),
            after,
        )
        .await
}

/// Record a confirmed runtime observation against the original playout item.
pub async fn observe(
    ledger: &dyn JukeboxRepository,
    clock: &dyn JukeboxClock,
    item_id: EntityId,
    observation: PlaybackObservation,
) -> Result<()> {
    ledger.observe(item_id, observation, clock.now()).await
}

/// Admit a submission using only the verified source's moderation policy.
pub async fn submit(
    ledger: &dyn JukeboxRepository,
    clock: &dyn JukeboxClock,
    grant: &SourceGrant,
    input: ViewerRequest,
) -> Result<SubmitOutcome> {
    if !grant.rights.can_submit {
        return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
            "source_action_denied".into(),
        ));
    }
    let submission = Submission {
        channel_id: grant.channel_id,
        source_id: grant.source_id.clone(),
        media_item_id: input.media_item_id,
        requester_id: input.requester_id,
        idempotency_key: input.idempotency_key,
    };
    let admission = if grant.rights.automatic_approval {
        Admission::AutoApprove
    } else {
        Admission::Moderate
    };
    let now = clock.now();
    let result = ledger.submit(&submission, admission, now).await;
    let (request_id, outcome) = match &result {
        Ok(SubmitOutcome::Recorded(request)) => (
            Some(request.id),
            request.reason.as_deref().unwrap_or("recorded"),
        ),
        Ok(SubmitOutcome::RateLimited) => (None, "rate_limited"),
        Err(_) => (None, "refused"),
    };
    tracing::info!(operation="submit", source_id=%grant.source_id, channel_id=grant.channel_id, request_id, outcome, at=%now, "jukebox command");
    result
}

/// Cancel an adapter's own request under the same channel and source grant.
pub async fn cancel(
    ledger: &dyn JukeboxRepository,
    clock: &dyn JukeboxClock,
    grant: &SourceGrant,
    id: EntityId,
) -> Result<VideoRequest> {
    if !grant.rights.can_cancel {
        return Err(ersatzrs_core::repositories::RepositoryError::Conflict(
            "source_action_denied".into(),
        ));
    }
    let now = clock.now();
    let result = ledger
        .review(
            grant.channel_id,
            id,
            RequestActor::Source(&grant.source_id),
            Review::Cancel,
            now,
        )
        .await;
    tracing::info!(operation="cancel", source_id=%grant.source_id, channel_id=grant.channel_id, request_id=id, success=result.is_ok(), at=%now, "jukebox command");
    result
}

/// Apply a decision on behalf of the channel operator.
pub async fn moderate(
    ledger: &dyn JukeboxRepository,
    clock: &dyn JukeboxClock,
    channel_id: EntityId,
    id: EntityId,
    review: Review,
) -> Result<VideoRequest> {
    let now = clock.now();
    let result = ledger
        .review(channel_id, id, RequestActor::Operator, review, now)
        .await;
    tracing::info!(operation=?review, actor="operator", channel_id, request_id=id, success=result.is_ok(), at=%now, "jukebox command");
    result
}

/// Read request history or a single status for the authenticated adapter.
pub async fn requests(
    ledger: &dyn JukeboxRepository,
    clock: &dyn JukeboxClock,
    grant: &SourceGrant,
    query: RequestQuery,
) -> Result<Vec<VideoRequest>> {
    ledger
        .requests(
            grant.channel_id,
            RequestActor::Source(&grant.source_id),
            query,
            clock.now(),
        )
        .await
}

/// Reconcile the durable ledger before scheduler and adapter requests begin.
pub async fn recover(ledger: &dyn JukeboxRepository, clock: &dyn JukeboxClock) -> Result<()> {
    ledger.recover(clock.now()).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use async_trait::async_trait;
    use ersatzrs_core::repositories::jukebox::SystemJukeboxClock;
    use ersatzrs_time::{DateTime, Utc};

    struct ModeratedLedger;

    #[async_trait]
    impl JukeboxRepository for ModeratedLedger {
        async fn submit(
            &self,
            sub: &Submission,
            admission: Admission,
            _now: DateTime<Utc>,
        ) -> Result<SubmitOutcome> {
            assert_eq!(sub.channel_id, 2);
            assert_eq!(sub.source_id, "viewer-form");
            assert_eq!(sub.media_item_id, 71);
            assert_eq!(admission, Admission::Moderate);
            Ok(SubmitOutcome::RateLimited)
        }
        async fn review(
            &self,
            _channel: i64,
            _id: i64,
            _actor: RequestActor<'_>,
            _action: Review,
            _now: DateTime<Utc>,
        ) -> Result<VideoRequest> {
            unreachable!()
        }
        async fn observe(
            &self,
            _item: i64,
            _obs: PlaybackObservation,
            _now: DateTime<Utc>,
        ) -> Result<()> {
            unreachable!()
        }
        async fn requests(
            &self,
            _channel: i64,
            _actor: RequestActor<'_>,
            _query: RequestQuery,
            _now: DateTime<Utc>,
        ) -> Result<Vec<VideoRequest>> {
            unreachable!()
        }
        async fn recover(&self, _now: DateTime<Utc>) -> Result<()> {
            unreachable!()
        }
        async fn events(
            &self,
            _channel: i64,
            _actor: RequestActor<'_>,
            _after: i64,
        ) -> Result<Vec<RequestEvent>> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn jukebox_submit_uses_granted_channel_source_and_policy() {
        let grant = SourceGrant {
            channel_id: 2,
            source_id: "viewer-form".into(),
            rights: SourceRights {
                can_submit: true,
                ..Default::default()
            },
        };
        let input = ViewerRequest {
            media_item_id: 71,
            requester_id: "listener".into(),
            idempotency_key: "one".into(),
        };
        let result = submit(&ModeratedLedger, &SystemJukeboxClock, &grant, input)
            .await
            .unwrap();
        assert_eq!(result, SubmitOutcome::RateLimited);
    }
}
