//! Shared per-playout history, as in `RerunHelper` and `RerunMediaCollectionEnumerator`.
use super::{
    item_key, ClassicContext, EntityId, PlayoutBuildMode, PlayoutItem, ProgramScheduleItem,
    SchedulingMediaItem,
};
use ersatzrs_domain::{CollectionType, RerunHistory};

pub(super) fn source(item: &ProgramScheduleItem) -> Option<(EntityId, bool)> {
    let repeat = match item.collection_type {
        CollectionType::RerunFirstRun => false,
        CollectionType::RerunRerun => true,
        _ => return None,
    };
    Some((item.rerun_collection_id?, repeat))
}

impl ClassicContext {
    pub(super) fn load_rerun_history(&mut self) {
        for (id, _) in self.source_items.iter().filter_map(source) {
            self.aired.entry(id).or_default();
        }
        for entry in &self.request.reference_data.existing_rerun_history {
            if let Some(seen) = self.aired.get_mut(&entry.rerun_collection_id) {
                if self.request.mode == PlayoutBuildMode::Reset {
                    self.result.rerun_history_to_remove.push(entry.id);
                } else {
                    seen.insert(entry.media_item_id);
                }
            }
        }
    }

    pub(super) fn record_first_run(&mut self, item: &ProgramScheduleItem, primary: &PlayoutItem) {
        let Some((id, false)) = source(item) else {
            return;
        };
        if self
            .aired
            .entry(id)
            .or_default()
            .insert(primary.media_item_id)
        {
            self.result.added_rerun_history.push(RerunHistory {
                id: 0,
                rerun_collection_id: id,
                media_item_id: primary.media_item_id,
                date: primary.start,
            });
        }
    }

    pub(super) fn rerun_media(
        &mut self,
        item: &ProgramScheduleItem,
        id: EntityId,
        repeat: bool,
    ) -> Option<SchedulingMediaItem> {
        let key = item_key(item);
        let media = self.media.get(&key)?;
        let seen = self.aired.get(&id)?;
        let eligible = |m: &SchedulingMediaItem| seen.contains(&m.id) == repeat;
        let current = media.current()?;
        // Imported history can reference items no longer in this collection.
        // Fall back to the full source when the requested subset is empty.
        if eligible(current) {
            return Some(current.clone());
        }
        let Some(fallback) = media.items.iter().find(|m| eligible(m)).cloned() else {
            return Some(current.clone());
        };
        // One suffix and a full next cycle cover ordered/shuffled sources.
        // Random draws can miss the only eligible item indefinitely.
        for _ in 0..media.len().saturating_mul(2) {
            self.advance_media(item);
            let current = self.media.get(&key)?.current()?;
            if self.aired[&id].contains(&current.id) == repeat {
                return Some(current.clone());
            }
        }
        Some(fallback)
    }
}
