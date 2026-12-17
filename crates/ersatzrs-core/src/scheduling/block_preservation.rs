use super::{
    block_anchor_context_version, cleanup_history, history_key_for_block_item, BlockAnchorContext,
    BlockKey, EffectiveBlock,
};
use crate::scheduling::{
    block_sources::checkpoint_smart_shuffle, PlayoutBuildMode, PlayoutPreservation,
    SchedulingError, SchedulingRequest, SchedulingResult, SchedulingSmartShuffleState,
};
use ersatzrs_domain::FillerKind;
use ersatzrs_domain::PlayoutItem;
use ersatzrs_time::{DateTime, Duration, Utc};

pub(super) struct Preservation {
    pub(super) rebuild: bool,
    pub(super) history_start: Option<DateTime<Utc>>,
    pub(super) smart_shuffle: SchedulingSmartShuffleState,
    original_start: DateTime<Utc>,
    keep: bool,
    remove_before: DateTime<Utc>,
}

impl Preservation {
    pub(super) fn prepare(request: &mut SchedulingRequest) -> Result<Self, SchedulingError> {
        let policy = request.reference_data.preservation;
        let rebuild = policy != PlayoutPreservation::EngineDefault
            && request.mode != PlayoutBuildMode::Continue;
        let reset = rebuild && request.mode == PlayoutBuildMode::Reset;
        if !reset && request.reference_data.jukebox.is_some() {
            restore_jukebox_guide_starts(request);
        }
        let context = if reset {
            BlockAnchorContext::default()
        } else {
            request
                .playout
                .anchor
                .as_ref()
                .and_then(|anchor| anchor.context.as_deref())
                .map(serde_json::from_str::<BlockAnchorContext>)
                .transpose()
                .map_err(|_| {
                    SchedulingError::InvalidRebuild(
                        "incompatible Block anchor; use an explicit Reset".into(),
                    )
                })?
                .unwrap_or_default()
        };
        if context.version != block_anchor_context_version()
            || context.smart_shuffle.version != SchedulingSmartShuffleState::default().version
        {
            return Err(SchedulingError::InvalidRebuild(
                "incompatible Block anchor; use an explicit Reset".into(),
            ));
        }
        let mut state = Self {
            rebuild,
            history_start: context.history_start,
            smart_shuffle: if request.mode == PlayoutBuildMode::Continue {
                context.smart_shuffle
            } else {
                SchedulingSmartShuffleState::default()
            },
            original_start: request.start,
            keep: policy == PlayoutPreservation::KeepCurrent,
            remove_before: request.start - Duration::hours(4),
        };
        if rebuild {
            state.prepare_rebuild(request, reset)?;
        }
        if let Some(floor) = state.history_start {
            request
                .reference_data
                .existing_history
                .retain(|entry| entry.when >= floor);
        }
        Ok(state)
    }

    fn prepare_rebuild(
        &mut self,
        request: &mut SchedulingRequest,
        reset: bool,
    ) -> Result<(), SchedulingError> {
        let mut clip_resume = None;
        let requested_start = request.start;
        let existing = &request.reference_data.existing_items;
        if self.keep {
            let now = crate::scheduling::programme::preservation_clock(
                &request.reference_data,
                request.start,
            );
            // In an unfilled remainder, the currently advertised block still
            // owns its guide interval. Retain that interval through its end.
            let clock = if existing
                .iter()
                .any(|item| item.start <= now && item.finish > now)
            {
                now
            } else {
                existing
                    .iter()
                    .filter(|item| {
                        item.guide_start.is_some_and(|start| start <= now)
                            && item.guide_finish.is_some_and(|finish| finish > now)
                    })
                    .max_by_key(|item| item.start)
                    .map_or(now, |item| item.start)
            };
            request.start = if !reset && request.reference_data.jukebox.is_some() {
                crate::scheduling::programme::jukebox_programme_finish(
                    existing,
                    clock,
                    requested_start,
                )?
            } else {
                crate::scheduling::programme::preserved_programme_finish(existing, clock)?
            };
            if !reset {
                let safe_after = request
                    .reference_data
                    .preservation_not_before
                    .unwrap_or(requested_start)
                    .max(requested_start)
                    .max(now);
                clip_resume = next_jukebox_slot(request, safe_after, request.start);
                if let Some(slot) = &clip_resume {
                    request.start = slot.start;
                }
            }
            if let Some(start) = existing
                .iter()
                .find(|item| item.start <= clock && item.finish > clock)
                .and_then(|item| item.guide_start)
            {
                self.remove_before = self.remove_before.min(start);
            }
        }
        let boundary = request.start;
        request.reference_data.existing_history.retain(|entry| {
            entry.when < boundary
                && entry.finish.is_none_or(|finish| finish <= boundary)
                && self.history_start.is_none_or(|floor| entry.when >= floor)
        });
        if reset {
            self.history_start = Some(crate::scheduling::truncate_to_persisted_precision(boundary));
        } else {
            self.smart_shuffle = restore_boundary_state(request, self.history_start)?;
        }
        request
            .reference_data
            .existing_items
            .retain(|item| self.keep && item.finish <= boundary);
        // A retained overrun can consume the start of the next configured block.
        // Keep its original finish while moving the new output after the seam.
        request
            .reference_data
            .effective_blocks
            .retain(|block| block.start + block.duration > boundary);
        for block in &mut request.reference_data.effective_blocks {
            if let Some(slot) = clip_resume.as_ref().filter(|s| {
                s.guide_start == block.start && s.template_item == block.template_item_id
            }) {
                block.items.drain(..slot.item_index);
                if let Some(deco) = &mut block.deco {
                    deco.break_content.retain(|entry| {
                        entry.placement != ersatzrs_domain::DecoBreakPlacement::BlockStart
                    });
                }
            } else if block.start < boundary {
                block.duration -= boundary - block.start;
                block.start = boundary;
            }
        }
        Ok(())
    }

    pub(super) fn finish(
        &self,
        request: &SchedulingRequest,
        result: &mut SchedulingResult,
        smart_shuffle: SchedulingSmartShuffleState,
    ) -> Result<(), SchedulingError> {
        if self.rebuild {
            crate::scheduling::validate_scripted_timeline(
                result
                    .added_items
                    .iter()
                    .map(|item| (item.start, item.finish)),
                Some(request.start),
            )
            .map_err(|_| {
                SchedulingError::InvalidRebuild(
                    "Block rebuild overlaps the retained programme or contains invalid intervals"
                        .into(),
                )
            })?;
            result.clear_items = true;
            result.retain_through = self.keep.then_some(request.start);
            result.remove_before = Some(self.remove_before);
        }
        result.history_to_remove.extend(cleanup_history(
            &request.reference_data.existing_history,
            // The writer can retain aired rows through an entire guide block.
            // Keep their checkpoints until the same rows leave the timeline.
            result
                .remove_before
                .unwrap_or(self.original_start)
                .min(self.original_start),
            request.reference_data.max_playout_offset,
        ));
        if self.rebuild
            || self.history_start.is_some()
            || request.reference_data.has_active_smart_shuffle()
        {
            result.anchor = Some(ersatzrs_domain::PlayoutAnchor {
                next_start: result
                    .added_items
                    .iter()
                    .map(|item| item.finish)
                    .max()
                    .or_else(|| self.rebuild.then_some(request.start))
                    .or_else(|| {
                        request
                            .playout
                            .anchor
                            .as_ref()
                            .map(|anchor| anchor.next_start)
                    })
                    .unwrap_or(request.start),
                context: Some(
                    serde_json::to_string(&BlockAnchorContext {
                        version: block_anchor_context_version(),
                        smart_shuffle,
                        history_start: self.history_start,
                    })
                    .map_err(|_| {
                        SchedulingError::InvalidRebuild("cannot serialize Block anchor".into())
                    })?,
                ),
                ..ersatzrs_domain::PlayoutAnchor::default()
            });
        }
        Ok(())
    }
}

// A reset or an overrun can shorten a block from the left. The template still
// has its original start on the next build. Use the published window for both
// change detection and clip resumption, but only for the same source revision,
// template slot and end time. A real template edit must still invalidate it.
fn restore_jukebox_guide_starts(request: &mut SchedulingRequest) {
    let reference = &mut request.reference_data;
    for block in &mut reference.effective_blocks {
        let finish = block.start + block.duration;
        let published_start = reference.existing_items.iter().find_map(|item| {
            let start = item.guide_start?;
            (start > block.start
                && start < finish
                && start <= item.start
                && item.start < finish
                && item.guide_finish == Some(finish)
                && i64::from(item.guide_group) == block.template_item_id
                && source_slot(item, std::iter::once(&*block)).is_some())
            .then_some(start)
        });
        if let Some(start) = published_start {
            block.duration = finish - start;
            block.start = start;
        }
    }
}

struct ClipSlot {
    start: DateTime<Utc>,
    guide_start: DateTime<Utc>,
    template_item: i64,
    item_index: usize,
}

#[derive(serde::Deserialize)]
struct SourceSlot {
    #[serde(rename = "BlockItemId")]
    item_id: i64,
}

fn source_slot<'a>(
    item: &PlayoutItem,
    mut blocks: impl Iterator<Item = &'a EffectiveBlock>,
) -> Option<(&'a EffectiveBlock, usize)> {
    let key: BlockKey = serde_json::from_str(item.block_key.as_deref()?).ok()?;
    let slot: SourceSlot = serde_json::from_str(item.scheduling_context.as_deref()?).ok()?;
    let block = blocks.find(|block| block.block_key.as_ref() == Some(&key))?;
    Some((
        block,
        block.items.iter().position(|i| i.id == slot.item_id)?,
    ))
}

pub(super) fn retained_slot(item: &PlayoutItem, block: &EffectiveBlock) -> Option<usize> {
    source_slot(item, std::iter::once(block)).map(|(_, index)| index)
}

fn next_jukebox_slot(
    request: &SchedulingRequest,
    clock: DateTime<Utc>,
    programme_end: DateTime<Utc>,
) -> Option<ClipSlot> {
    let reference = &request.reference_data;
    let rotation = reference.jukebox.as_ref()?;
    reference
        .existing_items
        .iter()
        .filter(|item| {
            item.start > clock
                && item.start < programme_end
                && item.filler_kind == FillerKind::None
                && item.jukebox_request_id.is_none()
        })
        .filter_map(|item| {
            let (block, item_index) = source_slot(
                item,
                reference.effective_blocks.iter().filter(|block| {
                    item.guide_start == Some(block.start)
                        && block.template_item_id == i64::from(item.guide_group)
                }),
            )?;
            let slot = &block.items[item_index];
            if !slot.include_in_program_guide
                || !rotation
                    .requests
                    .iter()
                    .any(|r| Some(r.collection_id) == slot.collection_key.collection_id)
            {
                return None;
            }
            Some(ClipSlot {
                start: item.start,
                guide_start: block.start,
                template_item: block.template_item_id,
                item_index,
            })
        })
        .min_by_key(|slot| slot.start)
}

fn restore_boundary_state(
    request: &SchedulingRequest,
    history_start: Option<DateTime<Utc>>,
) -> Result<SchedulingSmartShuffleState, SchedulingError> {
    validate_block_history_through(&request.reference_data, request.start, history_start)?;
    if let Some(entry) = request
        .reference_data
        .existing_history
        .iter()
        .filter(|entry| entry.key.contains("\"BlockId\""))
        .max_by_key(|entry| entry.when)
    {
        return checkpoint_smart_shuffle(&entry.details);
    }
    Ok(SchedulingSmartShuffleState::default())
}

/// Verify that each source consumed through the boundary has a retained cursor.
/// A newer verified draw of the same source covers an older pruned checkpoint.
///
/// # Errors
/// Returns an error when retained state cannot safely resume the programme.
pub fn validate_block_history_through(
    reference: &crate::scheduling::SchedulingReferenceData,
    boundary: DateTime<Utc>,
    history_start: Option<DateTime<Utc>>,
) -> Result<(), SchedulingError> {
    // A later cursor can supersede an earlier draw only if it belongs to a
    // retained programme. Detached history must never justify a missing row.
    let mut checkpoints: std::collections::BTreeMap<_, _> = reference
        .existing_history
        .iter()
        .filter(|entry| entry.key.contains("\"BlockId\""))
        .filter_map(|entry| Some(((entry.when, entry.finish?), entry)))
        .collect();
    let mut retained: Vec<_> = reference
        .existing_items
        .iter()
        .filter(|item| {
            item.finish <= boundary
                && matches!(item.filler_kind, FillerKind::None | FillerKind::GuideMode)
                && history_start.is_none_or(|floor| item.start >= floor)
        })
        .collect();
    retained.sort_unstable_by_key(|item| std::cmp::Reverse(item.start));
    let mut later_sources = std::collections::BTreeSet::new();
    for item in retained {
        if let Some(entry) = checkpoints.remove(&(item.start, item.finish)) {
            checkpoint_smart_shuffle(&entry.details)?;
            later_sources.insert(entry.key.as_str());
            continue;
        }
        let superseded =
            source_slot(item, reference.effective_blocks.iter()).is_some_and(|(block, index)| {
                later_sources.contains(history_key_for_block_item(&block.items[index]).as_str())
            });
        if !superseded {
            return Err(SchedulingError::InvalidRebuild(
                "missing Block programme history; use an explicit Reset".into(),
            ));
        }
    }
    Ok(())
}
