//! Move a queued occurrence and all its votes in the same writer transaction.
use super::{encode_datetime, RepositoryError, Result, SqlxResultExt};
use ersatzrs_core::scheduling::SchedulingResult;
use ersatzrs_domain::PlayoutItem;
use sqlx::SqliteConnection;

fn changed() -> RepositoryError {
    RepositoryError::Conflict("jukebox_claim_requires_preserving_refresh".into())
}

/// Check original ownership before deleting the suffix. A concurrent vote
/// follows its occurrence, but a started or expired vote vetoes the move.
pub(crate) async fn validate(
    db: &mut SqliteConnection,
    playout: i64,
    result: &SchedulingResult,
    now: &str,
) -> Result<i64> {
    let mut count = 0;
    for (&lead, &old) in &result.jukebox_replacements {
        let seam = result
            .retain_through
            .filter(|_| result.clear_items)
            .ok_or_else(changed)?;
        let item = result
            .added_items
            .iter()
            .find(|item| item.jukebox_request_id == Some(lead))
            .filter(|item| item.start >= seam)
            .ok_or_else(changed)?;
        let valid: bool = sqlx::query_scalar(
            r"SELECT EXISTS(
                SELECT 1 FROM PlayoutItem p JOIN JukeboxActiveReservation r ON r.Id=p.JukeboxRequestId
                JOIN Playout pl ON pl.Id=p.PlayoutId AND pl.ChannelId=r.ChannelId
                WHERE p.Id=?1 AND p.PlayoutId=?2 AND r.Id=?3 AND r.State='Queued'
                  AND p.MediaItemId=?4 AND r.MediaItemId=p.MediaItemId
                  AND p.Start>=?5 AND p.Start>?6 AND r.ScheduledStart=p.Start
                  AND NOT EXISTS (SELECT 1 FROM JukeboxRequest v WHERE v.PlayoutItemId=p.Id
                    AND (v.State<>'Queued' OR v.ChannelId<>r.ChannelId OR v.MediaItemId<>r.MediaItemId
                         OR julianday(v.ExpiresAt)<=julianday(?7))))",
        )
        .bind(old).bind(playout).bind(lead).bind(item.media_item_id)
        .bind(encode_datetime(seam)).bind(now).bind(encode_datetime(item.start))
        .fetch_one(&mut *db).await.repository()?;
        if !valid {
            return Err(changed());
        }
        count += 1;
    }
    Ok(count)
}

/// This is an existing claim. Give its new physical airing a fresh identity
/// so delayed playback notifications for the old timeline cannot fulfil it.
pub(crate) async fn relink(
    db: &mut SqliteConnection,
    old: i64,
    new: i64,
    item: &PlayoutItem,
    now: &str,
) -> Result<()> {
    let lead = item.jukebox_request_id.ok_or_else(changed)?;
    let linked = sqlx::query(
        "UPDATE PlayoutItem SET JukeboxRequestId=? WHERE Id=? AND JukeboxRequestId IS NULL",
    )
    .bind(lead)
    .bind(new)
    .execute(&mut *db)
    .await
    .repository()?;
    let votes = sqlx::query(
        "UPDATE JukeboxRequest SET PlayoutItemId=?,ScheduledStart=?,ScheduledFinish=?,UpdatedAt=?
         WHERE PlayoutItemId=? AND State='Queued'",
    )
    .bind(new)
    .bind(encode_datetime(item.start))
    .bind(encode_datetime(item.finish))
    .bind(now)
    .bind(old)
    .execute(&mut *db)
    .await
    .repository()?;
    if linked.rows_affected() != 1 || votes.rows_affected() == 0 {
        return Err(changed());
    }
    Ok(())
}
