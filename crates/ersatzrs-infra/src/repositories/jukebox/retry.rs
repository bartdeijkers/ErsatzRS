//! Retry failed publication of candidate requests using the existing durable
//! refresh worker. A stale build, cancellation or already committed request
//! consumes no attempt.
use crate::db::{begin_write, DbPool};
use crate::repositories::common::{decode_datetime, encode_datetime};
use crate::repositories::SqlxResultExt;
use ersatzrs_core::repositories::Result;
use ersatzrs_core::scheduling::{PlayoutPublicationGuard, SchedulingResult};
use ersatzrs_domain::ScanPlayoutRefreshReason;
use ersatzrs_time::{DateTime, Duration, Utc};

const MAX_ATTEMPTS: i64 = 5;

pub(crate) fn after_publication_failure(
    pool: &DbPool,
    result: &SchedulingResult,
    now: DateTime<Utc>,
) -> futures_util::future::BoxFuture<'static, Result<()>> {
    let candidates: Vec<_> = result
        .added_items
        .iter()
        .filter_map(|item| item.jukebox_request_id)
        .collect();
    after_scheduling_failure(pool, candidates, result.publication_guard.clone(), now)
}

pub(crate) fn after_scheduling_failure(
    pool: &DbPool,
    candidates: Vec<i64>,
    guard: Option<PlayoutPublicationGuard>,
    now: DateTime<Utc>,
) -> futures_util::future::BoxFuture<'static, Result<()>> {
    let pool = pool.clone();
    Box::pin(async move {
        let Some(guard) = guard else {
            return Ok(());
        };
        if candidates.is_empty() {
            return Ok(());
        }
        let mut tx = begin_write(&pool).await.repository()?;
        if !crate::scan_refresh::publication_guard_matches(&mut tx, guard.playout_id, &guard)
            .await
            .repository()?
        {
            return Ok(());
        }
        let timestamp = encode_datetime(now);
        let mut earliest: Option<DateTime<Utc>> = None;
        for id in candidates {
            let row: Option<(i64, Option<String>)> = sqlx::query_as(
                r#"SELECT "SchedulingAttempts","RetryAfter" FROM "JukeboxRequest"
            WHERE "Id"=? AND "State"='Accepted' AND "ExpiresAt">?"#,
            )
            .bind(id)
            .bind(&timestamp)
            .fetch_optional(&mut *tx)
            .await
            .repository()?;
            let Some((attempts, retry_after)) = row else {
                continue;
            };
            if let Some(due) = retry_after
                .as_deref()
                .map(|text| decode_datetime("jukebox retry", text))
                .transpose()?
            {
                if due > now {
                    earliest = Some(earliest.map_or(due, |other| other.min(due)));
                    continue;
                }
            }
            let attempts = attempts + 1;
            if attempts >= MAX_ATTEMPTS {
                sqlx::query(r#"UPDATE "JukeboxRequest" SET "SchedulingAttempts"=?, "RetryAfter"=NULL,
                "State"='Failed', "Reason"='scheduling_retries_exhausted', "UpdatedAt"=? WHERE "Id"=?"#)
                .bind(attempts).bind(&timestamp).bind(id).execute(&mut *tx).await.repository()?;
            } else {
                let due = now + Duration::seconds(30 * (1_i64 << (attempts - 1)));
                sqlx::query(r#"UPDATE "JukeboxRequest" SET "SchedulingAttempts"=?, "RetryAfter"=? WHERE "Id"=?"#)
                .bind(attempts).bind(encode_datetime(due)).bind(id).execute(&mut *tx).await.repository()?;
                earliest = Some(earliest.map_or(due, |other| other.min(due)));
            }
        }
        if let Some(due) = earliest {
            crate::scan_refresh::persist_unowned_refresh_intents(
                &mut tx,
                ScanPlayoutRefreshReason::JukeboxQueueChanged,
                &[guard.playout_id],
            )
            .await
            .repository()?;
            sqlx::query(r#"UPDATE "ScanPlayoutRefreshIntent" SET "NextAttempt"=?, "Diagnostic"='jukebox-publication-retry'
            WHERE "PlayoutId"=?"#)
            .bind(encode_datetime(due)).bind(guard.playout_id).execute(&mut *tx).await.repository()?;
        }
        tx.commit().await.repository()
    })
}
