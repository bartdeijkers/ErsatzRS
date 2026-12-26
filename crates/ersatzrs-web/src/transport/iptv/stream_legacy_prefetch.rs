//! One finite add-on transfer per owned legacy wrapper. The normal callback
//! still selects the programme, reserves its encoder and builds all tracks.

use super::{load_active_media_path, parse_sqlite_utc_timestamp, ActivePlayoutItem, AppState};
use crate::transport::iptv::legacy_wrapper_admission::{
    LegacyWrapperItemCancellation, LegacyWrapperPlaybackCursor,
};
use ersatzrs_infra::{
    external_json::playback::ExternalPlayoutSelection,
    remote_stream::{
        remote_stream_producer, PreparedRemoteStreamInput, RemoteStreamError,
        RemoteStreamSpawnContext,
    },
    transcode_capacity::ActiveTranscodeReservation,
};
use ersatzrs_time::{DateTime, Utc};
use std::time::Duration;
use tokio::{sync::oneshot, time::Instant};

// Overlap provider startup (observed up to 8.4s) without moving the two-second
// concat read burst. An unused input expires even if the client stops reading.
const LEAD: Duration = Duration::from_secs(12);
const GRACE: Duration = Duration::from_secs(20);

pub(in crate::transport::iptv) struct PendingInput(oneshot::Receiver<Offer>);

pub(super) struct Offer {
    source: ActivePlayoutItem,
    claim: oneshot::Sender<oneshot::Sender<PreparedRemoteStreamInput>>,
    // Closing the offer also interrupts an outstanding provider prefix read.
    cancel: oneshot::Sender<()>,
}

fn eligible(source: &ActivePlayoutItem, boundary: DateTime<Utc>, wall: DateTime<Utc>) -> bool {
    source.remote_stream.is_some()
        && source.supports_legacy_wrapper_pacing()
        && source.jukebox_request_id.is_none()
        && parse_sqlite_utc_timestamp(&source.playout_start) == Some(boundary)
        && parse_sqlite_utc_timestamp(&source.playout_finish)
            .is_some_and(|end| boundary < end && wall < end)
}

pub(super) fn matches(
    source: &ActivePlayoutItem,
    selected: &ActivePlayoutItem,
    at: DateTime<Utc>,
    wall: DateTime<Utc>,
) -> bool {
    eligible(selected, at, wall)
        && selected.playout_item_id == source.playout_item_id
        && selected.media_item_id == source.media_item_id
        && selected.media_version_id == source.media_version_id
        && selected.media_file_id == source.media_file_id
        && selected.in_point == source.in_point
        && selected.out_point == source.out_point
        && selected.playout_start == source.playout_start
        && selected.playout_finish == source.playout_finish
        && selected.remote_stream == source.remote_stream
}

async fn lookup(
    state: &AppState,
    channel_id: i64,
    boundary: DateTime<Utc>,
) -> Option<ActivePlayoutItem> {
    if !matches!(
        state
            .playback
            .external_occurrence(channel_id, boundary)
            .await,
        Ok(ExternalPlayoutSelection::NotConfigured)
    ) {
        return None;
    }
    load_active_media_path(
        &state.repositories.playout,
        &state.playback,
        channel_id,
        boundary,
    )
    .await
    .ok()
    .flatten()
    .filter(|source| eligible(source, boundary, Utc::now()))
}

impl PendingInput {
    #[cfg(test)]
    pub(in crate::transport::iptv) fn observe_drop() -> (Self, impl std::future::Future<Output = ()>)
    {
        let (mut send, receive) = oneshot::channel();
        (Self(receive), async move { send.closed().await })
    }

    pub(super) fn schedule(
        state: AppState,
        channel_id: i64,
        channel_number: String,
        cursor: &LegacyWrapperPlaybackCursor,
        capacity: ActiveTranscodeReservation,
    ) -> Self {
        let boundary = cursor.finish;
        let (mut send, receive) = oneshot::channel();
        tokio::spawn(async move {
            let remaining = (boundary - Utc::now()).to_std().unwrap_or_default();
            let start = Instant::now();
            let Some(expiry) = start.checked_add(remaining.saturating_add(GRACE)) else {
                return;
            };
            let candidate = async {
                tokio::time::sleep(remaining.saturating_sub(LEAD)).await;
                lookup(&state, channel_id, boundary).await
            };
            let Some(source) = (tokio::select! {
                biased;
                () = send.closed() => return,
                () = tokio::time::sleep_until(expiry) => return,
                result = candidate => result,
            }) else {
                return;
            };
            let Some(command) = source
                .remote_stream
                .as_ref()
                .and_then(remote_stream_producer)
                .cloned()
            else {
                return;
            };
            let offset = source.in_point;
            // Do not retain a stalled transfer beyond a short programme.
            let Some(end) = parse_sqlite_utc_timestamp(&source.playout_finish) else {
                return;
            };
            let Ok(left) = (end - Utc::now()).to_std() else {
                return;
            };
            let expiry = expiry.min(Instant::now().checked_add(left).unwrap_or(expiry));
            let (cancel, cancellation) = oneshot::channel();
            let (claim, claimed) = oneshot::channel();
            if send
                .send(Offer {
                    source,
                    claim,
                    cancel,
                })
                .is_err()
            {
                return;
            }
            let prepared = PreparedRemoteStreamInput::start_finite_playback(
                &command,
                offset,
                RemoteStreamSpawnContext::mpeg_ts(&channel_number),
                expiry,
                cancellation,
            )
            .await;
            let mut input = match prepared {
                Ok(input) => input,
                Err(RemoteStreamError::PreparedTerminationUnconfirmed) => {
                    capacity.retain_until_restart();
                    return;
                }
                Err(_) => return,
            };
            if input.retain_playback_capacity(capacity).is_err() {
                return;
            }
            if let Ok(Ok(reply)) = tokio::time::timeout_at(expiry, claimed).await {
                let _ = reply.send(input);
            } else {
                let _ = input.cancel().await;
            }
        });
        Self(receive)
    }

    pub(super) fn matching_offer(
        mut self,
        active: &ActivePlayoutItem,
        at: DateTime<Utc>,
    ) -> Option<Offer> {
        // Never delay an opening for a timer or speculative database lookup.
        let offer = self.0.try_recv().ok()?;
        matches(&offer.source, active, at, Utc::now()).then_some(offer)
    }
}

impl Offer {
    // The caller's source-discovery deadline bounds this wait. The producer
    // can still be opening when concat requests the next programme.
    pub(super) async fn claim(
        self,
        cancellation: LegacyWrapperItemCancellation,
    ) -> Option<PreparedRemoteStreamInput> {
        let (reply, result) = oneshot::channel();
        self.claim.send(reply).ok()?;
        let input = tokio::select! {
            biased;
            () = cancellation.cancelled() => None,
            result = result => result.ok(),
        };
        drop(self.cancel);
        input
    }
}
