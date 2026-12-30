use super::super::{
    eval_count_expression, history, history_details_for_media_item, playout_item,
    CurrentHistoryContext, Datelike, Duration, FillerKind, PlaybackOrder, PlayoutItem,
    SchedulingError, SchedulingMediaItem, YamlContext, YamlInstruction, YamlPlayoutDefinition,
};
use super::execute_sequence;
use crate::scheduling::{
    is_randomized_playback_order, SchedulingSmartShuffleRecordContext, SchedulingSmartShuffleUnit,
};

pub(super) fn handle_all(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    definition: &YamlPlayoutDefinition,
) -> Result<(), SchedulingError> {
    let Some(content) = instruction
        .content
        .as_deref()
        .or(instruction.all.as_deref())
    else {
        return Ok(());
    };
    let count = context.content_len(content);
    schedule_count(context, instruction, definition, content, count)
}

pub(super) fn handle_count(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    definition: &YamlPlayoutDefinition,
) -> Result<(), SchedulingError> {
    let Some(content) = instruction.content.as_deref() else {
        return Ok(());
    };
    let enumerator_len = context.count_expression_len(content);
    let seed = context
        .playout
        .id
        .cast_unsigned()
        .wrapping_add(context.instruction_index as u64)
        .wrapping_add(u64::from(context.current_time.ordinal()));
    let count = instruction
        .count
        .as_deref()
        .map_or_default(|expr| eval_count_expression(expr, enumerator_len, seed));
    schedule_count(context, instruction, definition, content, count)
}

pub(super) fn schedule_count(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    definition: &YamlPlayoutDefinition,
    content: &str,
    count: usize,
) -> Result<(), SchedulingError> {
    for index in 0..count {
        let before_items = context.added_items.len();
        schedule_next_with_rolls(context, instruction, definition, content)?;
        if index + 1 < count && context.added_items.len() > before_items {
            context.capture_checkpoint(
                definition,
                Some(super::super::checkpoints::PendingInstruction::Count(
                    count - index - 1,
                )),
            )?;
        }
    }
    Ok(())
}

pub(super) fn schedule_next_with_rolls(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    definition: &YamlPlayoutDefinition,
    content: &str,
) -> Result<(), SchedulingError> {
    if context.filler_stack.is_empty() {
        if let Some(sequence) = context.pre_roll_sequence.clone() {
            context.filler_stack.push(FillerKind::PreRoll);
            execute_sequence(context, definition, &sequence)?;
            context.filler_stack.pop();
        }
    }

    let media_item = context.current_media_for_content(content);
    if let Some((media_item, history_context)) = media_item {
        let item = prepare_media_item(
            context,
            instruction,
            content,
            &media_item,
            media_item.duration,
            history_context,
        );
        // Only Count and All use AddItemAndMidRoll upstream. A timed fill
        // must not overrun its target by inserting chapter breaks.
        if context.filler_stack.is_empty()
            && (instruction.count.is_some() || instruction.all.is_some())
        {
            add_item_and_mid_roll(context, definition, &media_item, item)?;
        } else {
            context.current_time = item.finish;
            context.added_items.push(item);
        }
        context.advance_content(content);
    }

    if context.filler_stack.is_empty() {
        if let Some(sequence) = context.post_roll_sequence.clone() {
            context.filler_stack.push(FillerKind::PostRoll);
            execute_sequence(context, definition, &sequence)?;
            context.filler_stack.pop();
        }
    }
    Ok(())
}

pub(super) fn add_media_item(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    content: &str,
    media_item: &SchedulingMediaItem,
    duration: Duration,
    history_context: CurrentHistoryContext,
) {
    let item = prepare_media_item(
        context,
        instruction,
        content,
        media_item,
        duration,
        history_context,
    );
    context.current_time = item.finish;
    context.added_items.push(item);
}

// Capture the original selection, graphics, history and shuffle unit once.
// Inserting breaks must never consume another item from the main enumerator.
fn prepare_media_item(
    context: &mut YamlContext,
    instruction: &YamlInstruction,
    content: &str,
    media_item: &SchedulingMediaItem,
    duration: Duration,
    history_context: CurrentHistoryContext,
) -> PlayoutItem {
    let graphics_element_ids = context
        .graphics_elements
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let mut item = playout_item(
        context.playout.id,
        media_item,
        context.current_time,
        duration,
        context.peek_guide_group(),
        context.current_filler_kind(instruction),
        instruction.custom_title.clone(),
        instruction.disable_watermarks,
        context.watermark_ids.iter().copied().collect(),
        graphics_element_ids,
        Some(format!(
            r#"{{"content":"{}","instructionIndex":{}}}"#,
            content, context.instruction_index
        )),
    );
    record_smart_shuffle_unit(context, content, media_item, duration, &item);
    item.graphics_elements = context
        .graphics_elements
        .iter()
        .map(
            |(&graphics_element_id, variables)| ersatzrs_domain::PlayoutItemGraphicsElement {
                playout_item_id: 0,
                graphics_element_id: Some(graphics_element_id),
                variables: variables.clone(),
            },
        )
        .collect();
    let history_key = context.history_key(content);
    match history_context {
        CurrentHistoryContext::Single { index } => {
            context.added_history.push(history(
                context.playout.id,
                history_key,
                &item,
                None,
                index,
                history_details_for_media_item(media_item),
                false,
            ));
        }
        CurrentHistoryContext::Playlist {
            index,
            child_key,
            child_index,
            child_details,
        } => {
            let details = context
                .playlist_history_details(content, history_details_for_media_item(media_item));
            context.added_history.push(history(
                context.playout.id,
                history_key.clone(),
                &item,
                None,
                index,
                details,
                false,
            ));
            context.added_history.push(history(
                context.playout.id,
                history_key,
                &item,
                Some(child_key),
                child_index,
                child_details,
                true,
            ));
        }
    }
    context.advance_guide_group();
    item
}

fn add_item_and_mid_roll(
    context: &mut YamlContext,
    definition: &YamlPlayoutDefinition,
    media: &SchedulingMediaItem,
    item: PlayoutItem,
) -> Result<(), SchedulingError> {
    let Some((sequence, chapters)) = selected_chapters(context, media) else {
        context.current_time = item.finish;
        context.added_items.push(item);
        return Ok(());
    };

    let mut start = item.in_point;
    for (index, chapter) in chapters.iter().enumerate() {
        let last = index + 1 == chapters.len();
        let end = if last {
            item.out_point
        } else {
            chapter.end_time
        };
        let mut part = item.clone();
        part.in_point = start;
        part.out_point = end;
        part.start = context.current_time;
        part.finish = part.start + (end - start);
        part.chapter_title = (!chapter.title.is_empty()).then(|| chapter.title.clone());
        context.current_time = part.finish;
        context.added_items.push(part);
        start = end;
        if !last {
            // Preserve a single programme boundary, including every nested
            // filler, so Refresh inside a break resumes after the final part.
            let first = context.added_items.len();
            context.filler_stack.push(FillerKind::MidRoll);
            execute_sequence(context, definition, &sequence)?;
            context.filler_stack.pop();
            for filler in &mut context.added_items[first..] {
                filler.guide_group = item.guide_group;
            }
        }
    }
    Ok(())
}

fn selected_chapters(
    context: &mut YamlContext,
    media: &SchedulingMediaItem,
) -> Option<(String, Vec<ersatzrs_domain::MediaChapter>)> {
    let (sequence, expression) = context.mid_roll_sequence.as_ref()?;
    let chapters = context
        .reference_data
        .classic_chapters_by_media_id
        .get(&media.chapter_key(None))?;
    if chapters.len() < 2 || media.chapter.is_some() {
        return None;
    }
    let Ok(selected) = crate::scheduling::classic::chapter_expression::filter_chapters(
        expression,
        chapters,
        media.duration,
    ) else {
        context.warnings.insert(format!(
            "Invalid YAML chapter filler expression at instruction {}. Playing the full programme without mid-roll.",
            context.instruction_index + 1
        ));
        return None;
    };
    if selected.len() < 2 {
        return None;
    }
    // Use only internal cut points. A missing intro/outro chapter must
    // neither discard source material nor extend a programme past its end.
    let mut previous = Duration::zero();
    for point in &selected[..selected.len() - 1] {
        if point.end_time <= previous || point.end_time >= media.duration {
            context.warnings.insert(format!(
                "Invalid YAML chapter boundaries for media item {}. Playing the full programme without mid-roll.",
                media.id
            ));
            return None;
        }
        previous = point.end_time;
    }
    Some((sequence.clone(), selected))
}

fn record_smart_shuffle_unit(
    context: &mut YamlContext,
    content: &str,
    media_item: &SchedulingMediaItem,
    duration: Duration,
    item: &PlayoutItem,
) {
    let playback_order = context
        .playlist_enumerators
        .get(content)
        .map(super::PlaylistEnumerator::current_playback_order)
        .or_else(|| {
            context
                .enumerators
                .get(content)
                .map(super::MediaEnumerator::playback_order)
        })
        .or_else(|| {
            context
                .content_sources
                .get(content)
                .map(|resolved| resolved.playback_order)
        })
        .unwrap_or(PlaybackOrder::None);
    let policy = context
        .reference_data
        .smart_shuffle_policy_for_unit(content);
    let scope_key = policy.scope_key(context.playout.id, None, Some(content));
    let tags = context.reference_data.smart_shuffle_tags_for_unit(content);
    // Selection already initialized the source, including any restored playlist state.
    let unit = context.playlist_enumerators.get(content).map_or_else(
        || {
            Some(SchedulingSmartShuffleUnit::single(
                media_item.id,
                tags.get(&media_item.id).cloned().unwrap_or_default(),
                duration,
            ))
        },
        |playlist| playlist.smart_shuffle_unit(tags),
    );
    if let Some(unit) = unit {
        context.smart_shuffle_state.record_unit(
            policy,
            context.playout.id,
            &scope_key,
            item.start,
            &unit,
            SchedulingSmartShuffleRecordContext::new(
                is_randomized_playback_order(playback_order),
                item.filler_kind != FillerKind::None,
            ),
        );
    }
}
