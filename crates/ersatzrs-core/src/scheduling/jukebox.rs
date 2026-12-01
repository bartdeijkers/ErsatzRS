//! Pick an approved request against an engine's real rotation window.

use super::{SchedulingMediaItem, SchedulingResult};
use crate::repositories::jukebox::{DefaultJukeboxPolicy, JukeboxPolicy};
use ersatzrs_domain::{EntityId, PlayoutItem};
use ersatzrs_time::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet};

/// One accepted request in channel approval order.
#[derive(Clone, Debug, PartialEq)]
pub struct RotationRequest {
    pub id: EntityId,
    pub collection_id: EntityId,
    pub media_id: EntityId,
    pub expires_at: DateTime<Utc>,
}

/// Snapshot for one build. The publication transaction independently checks
/// eligibility, expiry, cancellation and ownership before committing each item.
#[derive(Clone, Debug, PartialEq)]
pub struct JukeboxRotation {
    pub not_before: DateTime<Utc>,
    pub requests: Vec<RotationRequest>,
    pub artist_keys: BTreeMap<EntityId, BTreeSet<String>>,
    pub prior_starts: BTreeMap<EntityId, DateTime<Utc>>,
}

impl JukeboxRotation {
    /// Select the first eligible request that fits the engine's hard boundary.
    /// The caller records its ID on the item actually emitted by the engine.
    #[must_use]
    pub fn select<'a>(
        &self,
        collection: Option<EntityId>,
        start: DateTime<Utc>,
        finish: DateTime<Utc>,
        media: &'a [SchedulingMediaItem],
        existing: &[PlayoutItem],
        result: &SchedulingResult,
    ) -> Option<(EntityId, &'a SchedulingMediaItem)> {
        let collection = collection?;
        if start < self.not_before {
            return None;
        }
        for request in &self.requests {
            if collection != request.collection_id
                || start >= request.expires_at
                || result
                    .added_items
                    .iter()
                    .any(|i| i.jukebox_request_id == Some(request.id))
            {
                continue;
            }
            let Some(video) = media.iter().find(|m| m.id == request.media_id) else {
                continue;
            };
            if video.duration <= ersatzrs_time::Duration::zero() || video.duration > finish - start
            {
                continue;
            }
            let mut last_video = self.prior_starts.get(&video.id).copied();
            let artists = self.artist_keys.get(&video.id);
            let shares_artist = |id| {
                artists
                    .zip(self.artist_keys.get(&id))
                    .is_some_and(|(a, b)| !a.is_disjoint(b))
            };
            let mut last_artist = self
                .prior_starts
                .iter()
                .filter_map(|(&id, &at)| shares_artist(id).then_some(at))
                .max();
            let retained = existing.iter().filter(|item| {
                item.finish > self.not_before
                    && !result.items_to_remove.contains(&item.id)
                    && (!result.clear_items
                        || result.retain_through.is_some_and(|end| item.finish <= end))
            });
            for item in retained.chain(result.added_items.iter()) {
                if item.start <= start {
                    if item.media_item_id == video.id {
                        last_video = last_video.max(Some(item.start));
                    }
                    if shares_artist(item.media_item_id) {
                        last_artist = last_artist.max(Some(item.start));
                    }
                }
            }
            if DefaultJukeboxPolicy
                .earliest_repeat(last_video, last_artist)
                .is_none_or(|allowed| start >= allowed)
            {
                return Some((request.id, video));
            }
        }
        None
    }
}
