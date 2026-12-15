//! Pick an approved request against an engine's real rotation window.

use super::{SchedulingMediaItem, SchedulingResult};
use ersatzrs_domain::{EntityId, PlayoutItem};
use ersatzrs_time::{DateTime, Duration, Utc};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Effective minimum start-to-start spacing for a request in its collection.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct JukeboxCooldowns {
    /// Minimum interval between starts of the same video, in whole minutes.
    pub video_minutes: u32,
    /// Minimum interval between starts with any shared artist credit, in whole minutes.
    pub artist_minutes: u32,
}

impl Default for JukeboxCooldowns {
    fn default() -> Self {
        Self {
            video_minutes: 60,
            artist_minutes: 15,
        }
    }
}

impl JukeboxCooldowns {
    /// Longest interval for which a previous start can affect this decision.
    #[must_use]
    pub fn lookback(self) -> Duration {
        Duration::minutes(i64::from(self.video_minutes.max(self.artist_minutes)))
    }

    /// The proposed start must satisfy both independently inherited intervals.
    #[must_use]
    pub fn permits(
        self,
        start: DateTime<Utc>,
        last_video: Option<DateTime<Utc>>,
        last_artist: Option<DateTime<Utc>>,
    ) -> bool {
        self.remaining(start, last_video, last_artist) == Duration::zero()
    }

    /// Time left until both repeat restrictions have elapsed.
    #[must_use]
    pub fn remaining(
        self,
        start: DateTime<Utc>,
        last_video: Option<DateTime<Utc>>,
        last_artist: Option<DateTime<Utc>>,
    ) -> Duration {
        let wait = |last: Option<DateTime<Utc>>, minutes: u32| {
            last.map_or(Duration::zero(), |at| {
                Duration::minutes(i64::from(minutes)) - (start - at)
            })
        };
        Duration::zero()
            .max(wait(last_video, self.video_minutes))
            .max(wait(last_artist, self.artist_minutes))
    }
}

/// One accepted request in channel approval order.
#[derive(Clone, Debug, PartialEq)]
pub struct RotationRequest {
    pub id: EntityId,
    pub collection_id: EntityId,
    pub media_id: EntityId,
    pub expires_at: DateTime<Utc>,
    pub cooldowns: JukeboxCooldowns,
    /// Provisional boundaries ruled out by the first fully decorated candidate in this build.
    pub deferred: Vec<Range<DateTime<Utc>>>,
}

/// Repeat rules for ordinary rotation in one published jukebox collection.
#[derive(Clone, Debug, PartialEq)]
pub struct CollectionRotation {
    pub defaults: JukeboxCooldowns,
    pub video_minutes: BTreeMap<EntityId, u32>,
}

/// Snapshot for one build. The publication transaction independently checks
/// eligibility, expiry, cancellation and ownership before committing each item.
#[derive(Clone, Debug, PartialEq)]
pub struct JukeboxRotation {
    pub not_before: DateTime<Utc>,
    pub requests: Vec<RotationRequest>,
    pub collections: BTreeMap<EntityId, CollectionRotation>,
    pub artist_keys: BTreeMap<EntityId, BTreeSet<String>>,
    pub prior_starts: BTreeMap<EntityId, DateTime<Utc>>,
    pub prior_artist_starts: BTreeMap<String, DateTime<Utc>>,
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
                || existing
                    .iter()
                    .any(|item| item.jukebox_request_id == Some(request.id))
                || request
                    .deferred
                    .iter()
                    .any(|window| window.contains(&start))
                || result
                    .added_items
                    .iter()
                    .any(|i| i.jukebox_request_id.is_some() && i.media_item_id == request.media_id)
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
            let (last_video, last_artist) =
                self.last_starts(video.id, start, existing, result, None);
            if request.cooldowns.permits(start, last_video, last_artist) {
                return Some((request.id, video));
            }
        }
        None
    }

    pub(super) fn ordinary_permitted(
        &self,
        policy: &CollectionRotation,
        video: EntityId,
        start: DateTime<Utc>,
        existing: &[PlayoutItem],
        result: &SchedulingResult,
    ) -> bool {
        let intervals = JukeboxCooldowns {
            video_minutes: policy
                .video_minutes
                .get(&video)
                .copied()
                .unwrap_or(policy.defaults.video_minutes),
            ..policy.defaults
        };
        let (last_video, last_artist) = self.last_starts(video, start, existing, result, None);
        intervals.permits(start, last_video, last_artist)
    }

    fn last_starts(
        &self,
        video: EntityId,
        start: DateTime<Utc>,
        existing: &[PlayoutItem],
        result: &SchedulingResult,
        exclude: Option<EntityId>,
    ) -> (Option<DateTime<Utc>>, Option<DateTime<Utc>>) {
        let mut last_video = self.prior_starts.get(&video).copied();
        let artists = self.artist_keys.get(&video);
        let shares_artist = |id| {
            artists
                .zip(self.artist_keys.get(&id))
                .is_some_and(|(a, b)| !a.is_disjoint(b))
        };
        let mut last_artist = artists
            .into_iter()
            .flatten()
            .filter_map(|key| self.prior_artist_starts.get(key).copied())
            .max();
        let retained = existing.iter().filter(|item| {
            item.finish > self.not_before
                && !result.items_to_remove.contains(&item.id)
                && (!result.clear_items
                    || result.retain_through.is_some_and(|end| item.finish <= end))
        });
        for item in retained.chain(result.added_items.iter()) {
            if item.start <= start && (exclude.is_none() || item.jukebox_request_id != exclude) {
                if item.media_item_id == video {
                    last_video = last_video.max(Some(item.start));
                }
                if shares_artist(item.media_item_id) {
                    last_artist = last_artist.max(Some(item.start));
                }
            }
        }
        (last_video, last_artist)
    }

    /// Examine the final decorated/fallback timeline. A second in-memory build
    /// can try another clip at this slot or this clip at a later boundary.
    pub(crate) fn decoration_deferrals(
        &self,
        existing: &[PlayoutItem],
        result: &SchedulingResult,
        block_fallback: bool,
    ) -> BTreeMap<EntityId, Vec<Range<DateTime<Utc>>>> {
        let mut deferrals: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for item in &result.added_items {
            let Some(id) = item.jukebox_request_id else {
                continue;
            };
            let Some(&boundary) = result.jukebox_boundaries.get(&id) else {
                continue;
            };
            let Some(request) = self.requests.iter().find(|r| r.id == id) else {
                continue;
            };
            let remaining = |candidate: &RotationRequest| {
                let (video, artist) =
                    self.last_starts(candidate.media_id, item.start, existing, result, Some(id));
                candidate.cooldowns.remaining(item.start, video, artist)
            };
            if remaining(request) == Duration::zero() {
                continue;
            }
            if block_fallback {
                // The physical timeline changed again on the first replan.
                // Keep this request for a later block, retaining every other
                // request that the current block can actually accommodate.
                let start = item.guide_start.unwrap_or(boundary);
                let end = item.guide_finish.unwrap_or(item.finish);
                deferrals.entry(id).or_default().push(start..end);
            }
            // Apply this boundary's known preceding starts to all alternatives
            // from the same repertoire, including other clips by that artist.
            for candidate in self
                .requests
                .iter()
                .filter(|r| r.collection_id == request.collection_id)
            {
                let wait = remaining(candidate);
                if wait > Duration::zero() {
                    let end = boundary
                        .checked_add_signed(wait)
                        .unwrap_or(DateTime::MAX_UTC);
                    deferrals
                        .entry(candidate.id)
                        .or_default()
                        .push(boundary..end);
                }
            }
        }
        deferrals
    }
}
