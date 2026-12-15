//! Try an earlier free clip before falling back to the original reserved prefix.
use super::{
    generate_playout, handover, Db, PlayoutBuildMode, PlayoutExecution, PlayoutScheduleKind, Pool,
    Result, SchedulingRequest, SchedulingResult,
};
use std::sync::Arc;

pub(super) async fn before_reservation(
    pool: &Pool<Db>,
    request: &SchedulingRequest,
    execution: PlayoutExecution<'_>,
    handover: Option<handover::Window>,
    started: std::time::Instant,
) -> Result<Option<SchedulingResult>> {
    let data = &request.reference_data;
    if request.mode != PlayoutBuildMode::Refresh
        || request.playout.schedule_kind != PlayoutScheduleKind::Block
    {
        return Ok(None);
    }
    // The usual floor includes the last claim. Only the producer/mirror
    // horizon is immutable when trying to fill a gap ahead of that claim.
    let safe = handover.map_or(request.start, |w| w.not_before.max(request.start));
    let Some(last) = data.preservation_not_before.filter(|last| *last > safe) else {
        return Ok(None);
    };
    let reservations: std::collections::BTreeMap<_, _> = data
        .existing_items
        .iter()
        .filter(|item| item.start > safe)
        .filter_map(|item| Some((item.jukebox_request_id?, item.start)))
        .collect();
    if reservations.is_empty()
        || (reservations.len() == 1 && data.jukebox.as_ref().is_none_or(|r| r.requests.is_empty()))
    {
        return Ok(None);
    }
    if !data.existing_items.iter().any(|item| {
        item.start > safe
            && item.start < last
            && item.jukebox_request_id.is_none()
            && item.filler_kind == ersatzrs_domain::FillerKind::None
    }) {
        return Ok(None);
    }
    let mut trial = request.clone();
    trial.reference_data.preservation_not_before = Some(safe);
    trial.reference_data.jukebox = crate::repositories::jukebox::rotation::load(
        pool,
        request.playout.channel_id,
        request.start,
        data,
        Some(safe),
    )
    .await?
    .map(Arc::new);
    let candidate = generate_playout(
        pool,
        trial,
        execution.cancelled,
        execution.scripted_teletext,
    )
    .await;
    let mut result = match candidate {
        Ok(result) => result,
        Err(error @ super::MaintenanceError::Scheduling(super::SchedulingError::Cancelled)) => {
            return Err(error)
        }
        Err(error) => {
            tracing::debug!(%error, "earlier jukebox boundary unavailable, preserving reservations");
            return Ok(None);
        }
    };
    let Some(seam) = result
        .retain_through
        .filter(|seam| *seam > safe && *seam < last)
    else {
        return Ok(None);
    };
    if !result.added_items.iter().any(|item| {
        item.start < last
            && item
                .jukebox_request_id
                .is_some_and(|id| reservations.get(&id).is_none_or(|old| item.start < *old))
    }) {
        return Ok(None);
    }
    // A changed repertoire, fixed start or expiring request can leave too
    // little room. Never trade a previous promise for a new one.
    for old in data.existing_items.iter().filter(|item| item.start >= seam) {
        let Some(id) = old.jukebox_request_id else {
            continue;
        };
        if !result.added_items.iter().any(|item| {
            item.jukebox_request_id == Some(id) && item.media_item_id == old.media_item_id
        }) {
            return Ok(None);
        }
        result.jukebox_replacements.insert(id, old.id);
    }
    result.publication_deadline =
        handover::build_deadline(handover, &result, request.start, started)?;
    Ok(Some(result))
}
