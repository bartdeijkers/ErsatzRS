//! Dated checkpoints retain an inactive alternate's order and cursor together.
//! The first seam owns the data. Later seams can refer directly to that row
//! within the same UTC day, the unit retained by Classic Continue.

use super::{
    collection_key_for_anchor, history_key_for_collection_key, unique_checkpoint,
    ClassicCheckpointContext, ClassicContext, ClassicMediaCheckpoint, DateTime, PlayoutBuildMode,
    PlayoutProgramScheduleAnchor, SchedulingReferenceData, Utc,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(super) struct Source {
    pub(super) anchor: PlayoutProgramScheduleAnchor,
    pub(super) media: ClassicMediaCheckpoint,
}

type Sources = BTreeMap<String, Source>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum InactiveShuffle {
    Snapshot(Sources),
    At(DateTime<Utc>),
}

impl ClassicCheckpointContext {
    // Resolve only one direct reference. Missing rows, chains and unrelated
    // playouts must fail the same audit used by Health and Refresh.
    pub(super) fn resolve_inactive(
        &mut self,
        data: &SchedulingReferenceData,
        playout_id: i64,
    ) -> bool {
        if let Some(InactiveShuffle::At(at)) = self.inactive_shuffle {
            let seam = self.anchor.next_start;
            if at >= seam || at.date_naive() != seam.date_naive() {
                return false;
            }
            let Some(InactiveShuffle::Snapshot(sources)) =
                unique_checkpoint(data, playout_id, at).and_then(|row| row.inactive_shuffle)
            else {
                return false;
            };
            self.inactive_shuffle = Some(InactiveShuffle::Snapshot(sources));
        }
        let Some(InactiveShuffle::Snapshot(sources)) = &self.inactive_shuffle else {
            return true;
        };
        !sources.is_empty()
            && sources.iter().all(|(key, source)| {
                !self.sources.contains_key(key)
                    && source.anchor.playout_id == playout_id
                    && source.anchor.anchor_date.is_none()
                    && history_key_for_collection_key(&collection_key_for_anchor(&source.anchor))
                        == *key
                    && source.media.is_valid()
                    && usize::try_from(source.anchor.enumerator_state.index).ok()
                        == Some(source.media.current_index)
                    && super::retain_shuffle_order(source.media.playback_order)
            })
    }
}

impl ClassicContext {
    pub(super) fn inactive_checkpoint(&mut self, seam: DateTime<Utc>) -> Option<InactiveShuffle> {
        if self.retained_shuffle_sources.is_empty() {
            return None;
        }
        if let Some(at) = self.inactive_shuffle_at {
            if at < seam && at.date_naive() == seam.date_naive() {
                return Some(InactiveShuffle::At(at));
            }
        }
        let mut sources = Sources::new();
        for anchor in self
            .collection_anchors
            .iter()
            .filter(|a| a.anchor_date.is_none())
        {
            let key = history_key_for_collection_key(&collection_key_for_anchor(anchor));
            if let Some(media) = self.retained_shuffle_sources.get(&key) {
                let mut anchor = anchor.clone();
                // SQLite allocates a fresh ID when this historical cursor returns.
                anchor.id = 0;
                sources.insert(
                    key,
                    Source {
                        anchor,
                        media: media.clone(),
                    },
                );
            }
        }
        if sources.is_empty() {
            return None;
        }
        // A short extension replaces the old horizon row. Reuse its earlier
        // snapshot only if both the inactive orders and their cursors match.
        if self.request.mode == PlayoutBuildMode::Continue && self.generated_checkpoints.is_empty()
        {
            let data = &self.request.reference_data;
            let id = self.request.playout.id;
            if let Some(InactiveShuffle::At(at)) =
                unique_checkpoint(data, id, seam).and_then(|row| row.inactive_shuffle)
            {
                if at < seam
                    && at.date_naive() == seam.date_naive()
                    && matches!(unique_checkpoint(data, id, at).and_then(|row| row.inactive_shuffle),
                        Some(InactiveShuffle::Snapshot(saved)) if saved == sources)
                {
                    self.inactive_shuffle_at = Some(at);
                    return Some(InactiveShuffle::At(at));
                }
            }
        }
        self.inactive_shuffle_at = Some(seam);
        Some(InactiveShuffle::Snapshot(sources))
    }
}
