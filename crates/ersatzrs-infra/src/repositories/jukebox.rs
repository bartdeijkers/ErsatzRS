mod access;
mod catalog;
mod monitoring;
pub(crate) mod preservation;
pub(crate) mod replan;
pub(crate) mod retry;
pub(crate) mod rotation;

use super::common::{decode_datetime, encode_datetime};
use super::SqlxResultExt;
use crate::db::{begin_write, DbPool, DbRow};
use async_trait::async_trait;
use ersatzrs_core::repositories::jukebox::{
    DefaultJukeboxPolicy, JukeboxPolicy, JukeboxRepository, RequestActor, RequestQuery,
    SubmitOutcome,
};
use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::jukebox::{
    Admission, PlaybackObservation, RequestEvent, RequestState, Review, Submission, VideoRequest,
};
use ersatzrs_time::{DateTime, Duration, Utc};
use sqlx::{Row, SqliteConnection};

/// `SQLite` request ledger. Every read/decide/write operation owns the write
/// lock from its first read through its event and final state.
#[derive(Clone)]
pub struct SqliteJukeboxRepository(pub(crate) DbPool);

fn decode_state(name: &str) -> Result<RequestState> {
    serde::Deserialize::deserialize(
        serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name),
    )
    .map_err(|_| RepositoryError::Decode {
        kind: "jukebox state",
        value: name.to_owned(),
    })
}

pub(crate) fn decode(row: &DbRow) -> Result<VideoRequest> {
    let state = decode_state(row.try_get("State").repository()?)?;
    let timestamp = |field| decode_datetime(field, row.try_get(field).repository()?);
    Ok(VideoRequest {
        id: row.try_get("Id").repository()?,
        channel_id: row.try_get("ChannelId").repository()?,
        media_item_id: row.try_get("MediaItemId").repository()?,
        state,
        queue_position: row.try_get("QueuePosition").repository()?,
        reason: row.try_get("Reason").repository()?,
        created_at: timestamp("CreatedAt")?,
        updated_at: timestamp("UpdatedAt")?,
        expires_at: timestamp("ExpiresAt")?,
    })
}

async fn expire(db: &mut SqliteConnection, channel: i64, now: &str) -> Result<()> {
    sqlx::query(
        r#"UPDATE "JukeboxRequest" SET "State"='Expired', "UpdatedAt"=?, "Reason"='expired'
        WHERE "ChannelId"=? AND "State" IN ('Pending','Accepted') AND "ExpiresAt"<=?"#,
    )
    .bind(now)
    .bind(channel)
    .bind(now)
    .execute(db)
    .await
    .repository()?;
    Ok(())
}

/// Polling a healthy channel should use a reader. Acquire a writer only when
/// there are unclaimed requests whose expiry must produce an event.
pub(crate) async fn expire_due(pool: &DbPool, channel: i64, now: DateTime<Utc>) -> Result<()> {
    let now = encode_datetime(now);
    let due: bool = sqlx::query_scalar(
        r#"SELECT EXISTS(SELECT 1 FROM "JukeboxRequest"
        WHERE "ChannelId"=? AND "State" IN ('Pending','Accepted') AND "ExpiresAt"<=?)"#,
    )
    .bind(channel)
    .bind(&now)
    .fetch_one(pool)
    .await
    .repository()?;
    if due {
        let mut tx = begin_write(pool).await.repository()?;
        expire(&mut tx, channel, &now).await?;
        tx.commit().await.repository()?;
    }
    Ok(())
}

async fn read_request(db: &mut SqliteConnection, id: i64) -> Result<VideoRequest> {
    let row = sqlx::query(r#"SELECT * FROM "JukeboxRequest" WHERE "Id"=?"#)
        .bind(id)
        .fetch_one(db)
        .await
        .repository()?;
    decode(&row)
}

pub(crate) async fn request_refresh(
    tx: &mut sqlx::Transaction<'_, crate::db::Db>,
    channel: i64,
) -> Result<()> {
    let ids: Vec<i64> = sqlx::query_scalar(
        r#"SELECT "Id" FROM "Playout" WHERE "ChannelId"=? AND "ScheduleKind"<>0"#,
    )
    .bind(channel)
    .fetch_all(&mut **tx)
    .await
    .repository()?;
    crate::scan_refresh::persist_unowned_refresh_intents(
        tx,
        ersatzrs_domain::ScanPlayoutRefreshReason::JukeboxQueueChanged,
        &ids,
    )
    .await
    .repository()
}

// A vote approved after publication shares the existing occurrence, including a
// clip already on air. The writer lock serializes approval with completion.
async fn join_reservation(db: &mut SqliteConnection, id: i64, now: &str) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE JukeboxRequest AS vote SET
        (State,PlayoutItemId,ScheduledStart,ScheduledFinish,RetryAfter,UpdatedAt)=
        (slot.State,slot.PlayoutItemId,slot.ScheduledStart,slot.ScheduledFinish,NULL,?2)
        FROM JukeboxActiveReservation slot WHERE vote.Id=?1 AND vote.State='Accepted'
        AND slot.ChannelId=vote.ChannelId AND slot.MediaItemId=vote.MediaItemId
        AND julianday(slot.ScheduledFinish)>julianday(?2)
        AND julianday(vote.ExpiresAt)>julianday(slot.ScheduledStart)",
    )
    .bind(id)
    .bind(now)
    .execute(db)
    .await
    .repository()?;
    Ok(result.rows_affected() != 0)
}

pub(crate) async fn submit_in_transaction(
    tx: &mut sqlx::Transaction<'_, crate::db::Db>,
    s: &Submission,
    admission: Admission,
    now: DateTime<Utc>,
    collection: Option<i64>,
) -> Result<SubmitOutcome> {
    for (field, value) in [
        ("source", &s.source_id),
        ("requester", &s.requester_id),
        ("idempotency key", &s.idempotency_key),
    ] {
        if value.trim().is_empty() || value.len() > 256 {
            return Err(RepositoryError::Validation {
                field,
                message: "expected 1 to 256 bytes".into(),
            });
        }
    }
    let time = encode_datetime(now);
    expire(tx, s.channel_id, &time).await?;
    let existing = sqlx::query(
        r#"SELECT * FROM "JukeboxRequest"
            WHERE "ChannelId"=? AND "SourceId"=? AND "IdempotencyKey"=?"#,
    )
    .bind(s.channel_id)
    .bind(&s.source_id)
    .bind(&s.idempotency_key)
    .fetch_optional(&mut **tx)
    .await
    .repository()?;
    if let Some(row) = existing {
        let request = decode(&row)?;
        let requester: &str = row.try_get("RequesterId").repository()?;
        if requester != s.requester_id || request.media_item_id != s.media_item_id {
            return Err(RepositoryError::Conflict("idempotency_key_reused".into()));
        }
        return Ok(SubmitOutcome::Recorded(request));
    }
    let count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "JukeboxRequest" WHERE
            "ChannelId"=? AND "SourceId"=? AND "CreatedAt">?"#,
    )
    .bind(s.channel_id)
    .bind(&s.source_id)
    .bind(encode_datetime(now - Duration::minutes(1)))
    .fetch_one(&mut **tx)
    .await
    .repository()?;
    if count >= DefaultJukeboxPolicy.submissions_per_minute() {
        return Ok(SubmitOutcome::RateLimited);
    }

    let duplicate: bool = sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "JukeboxRequest"
            WHERE "ChannelId"=? AND "MediaItemId"=? AND "SourceId"=? AND "RequesterId"=? AND "State" IN ('Pending','Accepted','Queued','Playing'))"#)
            .bind(s.channel_id).bind(s.media_item_id).bind(&s.source_id).bind(&s.requester_id).fetch_one(&mut **tx).await.repository()?;
    let eligible = if let Some(id) = collection {
        let duration: Option<String> = sqlx::query_scalar(
            "SELECT Duration FROM JukeboxCollectionCatalog WHERE CollectionId=? AND MediaItemId=?",
        )
        .bind(id)
        .bind(s.media_item_id)
        .fetch_optional(&mut **tx)
        .await
        .repository()?;
        duration.is_some_and(|s| super::common::decode_duration_text(&s).num_milliseconds() > 0)
    } else {
        catalog::eligible(tx, s.channel_id, s.media_item_id).await?
    };
    let (initial, reason) = if !eligible {
        ("Rejected", Some("ineligible_media"))
    } else if duplicate {
        ("Rejected", Some("duplicate_video"))
    } else {
        ("Pending", None)
    };
    let id = sqlx::query(r#"INSERT INTO "JukeboxRequest"
            ("ChannelId","SourceId","RequesterId","IdempotencyKey","MediaItemId","CreatedAt","UpdatedAt","ExpiresAt","State","Reason","JukeboxCollectionId")
            VALUES (?,?,?,?,?,?,?,?,?,?,?)"#)
            .bind(s.channel_id).bind(&s.source_id).bind(&s.requester_id).bind(&s.idempotency_key)
            .bind(s.media_item_id).bind(&time).bind(&time).bind(encode_datetime(now + DefaultJukeboxPolicy.request_lifetime()))
            .bind(initial).bind(reason).bind(collection).execute(&mut **tx).await.repository()?.last_insert_rowid();
    if admission == Admission::AutoApprove && reason.is_none() {
        sqlx::query(r#"UPDATE "JukeboxRequest" SET "State"='Accepted' WHERE "Id"=?"#)
            .bind(id)
            .execute(&mut **tx)
            .await
            .repository()?;
        if !join_reservation(tx, id, &time).await? {
            request_refresh(tx, s.channel_id).await?;
        }
    }
    let req = read_request(tx, id).await?;
    Ok(SubmitOutcome::Recorded(req))
}

#[async_trait]
impl JukeboxRepository for SqliteJukeboxRepository {
    async fn submit(
        &self,
        s: &Submission,
        admission: Admission,
        now: DateTime<Utc>,
    ) -> Result<SubmitOutcome> {
        let mut tx = begin_write(&self.0).await.repository()?;
        let result = submit_in_transaction(&mut tx, s, admission, now, None).await?;
        tx.commit().await.repository()?;
        Ok(result)
    }

    async fn review(
        &self,
        channel_id: i64,
        id: i64,
        actor: RequestActor<'_>,
        action: Review,
        now: DateTime<Utc>,
    ) -> Result<VideoRequest> {
        let source = match actor {
            RequestActor::Operator => None,
            RequestActor::Source(source) if action == Review::Cancel => Some(source),
            RequestActor::Source(_) => {
                return Err(RepositoryError::Conflict("operator_required".into()))
            }
        };
        let mut tx = begin_write(&self.0).await.repository()?;
        let time = encode_datetime(now);
        expire(&mut tx, channel_id, &time).await?;
        let row = sqlx::query(
            r#"SELECT * FROM "JukeboxRequest" WHERE "Id"=? AND "ChannelId"=?
            AND (? IS NULL OR "SourceId"=?)"#,
        )
        .bind(id)
        .bind(channel_id)
        .bind(source)
        .bind(source)
        .fetch_optional(&mut *tx)
        .await
        .repository()?
        .ok_or(RepositoryError::NotFound {
            kind: "jukebox request",
            id,
        })?;
        let current = decode(&row)?;
        let (new, reason) = match (current.state, action) {
            (RequestState::Pending, Review::Approve) => ("Accepted", None),
            (RequestState::Pending, Review::Reject) => ("Rejected", Some("moderator_rejected")),
            (RequestState::Pending | RequestState::Accepted, Review::Cancel) => {
                ("Cancelled", Some("cancelled"))
            }
            (RequestState::Accepted, Review::Approve)
            | (RequestState::Cancelled, Review::Cancel) => {
                tx.commit().await.repository()?;
                return Ok(current);
            }
            (RequestState::Rejected, Review::Reject)
                if current.reason.as_deref() == Some("moderator_rejected") =>
            {
                tx.commit().await.repository()?;
                return Ok(current);
            }
            _ => {
                tx.commit().await.repository()?;
                return Err(RepositoryError::Conflict("request_state_changed".into()));
            }
        };
        sqlx::query(
            r#"UPDATE "JukeboxRequest" SET "State"=?, "Reason"=?, "UpdatedAt"=? WHERE "Id"=?"#,
        )
        .bind(new)
        .bind(reason)
        .bind(&time)
        .bind(id)
        .execute(&mut *tx)
        .await
        .repository()?;
        if (new == "Accepted" && !join_reservation(&mut tx, id, &time).await?)
            || current.state == RequestState::Accepted
        {
            request_refresh(&mut tx, channel_id).await?;
        }
        let updated = read_request(&mut tx, id).await?;
        tx.commit().await.repository()?;
        Ok(updated)
    }

    async fn requests(
        &self,
        channel_id: i64,
        actor: RequestActor<'_>,
        query: RequestQuery,
        now: DateTime<Utc>,
    ) -> Result<Vec<VideoRequest>> {
        let source = match actor {
            RequestActor::Operator => None,
            RequestActor::Source(source) => Some(source),
        };
        expire_due(&self.0, channel_id, now).await?;
        let mut sql = sqlx::QueryBuilder::new("SELECT * FROM JukeboxRequest WHERE ChannelId=");
        sql.push_bind(channel_id)
            .push(" AND (")
            .push_bind(source)
            .push(" IS NULL OR SourceId=")
            .push_bind(source)
            .push(")");
        match query {
            RequestQuery::After(after) | RequestQuery::ActiveAfter(after) => {
                if matches!(query, RequestQuery::ActiveAfter(_)) {
                    sql.push(" AND State IN ('Pending','Accepted','Queued','Playing')");
                }
                sql.push(" AND Id>")
                    .push_bind(after)
                    .push(" ORDER BY Id LIMIT 100");
            }
            RequestQuery::ById(id) => {
                sql.push(" AND Id=").push_bind(id);
            }
            RequestQuery::RecentFinished => {
                sql.push(
                    " AND State NOT IN ('Pending','Accepted','Queued','Playing') AND UpdatedAt>=",
                )
                .push_bind(encode_datetime(now - ersatzrs_time::Duration::hours(12)))
                .push(" ORDER BY UpdatedAt DESC, Id DESC LIMIT 8");
            }
        }
        let rows = sql.build().fetch_all(&self.0).await.repository()?;
        rows.iter().map(decode).collect()
    }

    async fn observe(
        &self,
        item_id: i64,
        observation: PlaybackObservation,
        now: DateTime<Utc>,
    ) -> Result<()> {
        let (from, also_from, to, reason) = match observation {
            PlaybackObservation::Started => ("Queued", "Queued", "Playing", None),
            PlaybackObservation::Completed => ("Playing", "Playing", "Played", None),
            PlaybackObservation::PlaybackFailed => {
                ("Queued", "Playing", "Failed", Some("playback_failed"))
            }
            PlaybackObservation::CompletionUnconfirmed => (
                "Queued",
                "Playing",
                "Failed",
                Some("completion_unconfirmed"),
            ),
        };
        sqlx::query(
            r#"UPDATE "JukeboxRequest" SET "State"=?, "Reason"=?, "UpdatedAt"=?
            WHERE "PlayoutItemId"=? AND "State" IN (?,?)"#,
        )
        .bind(to)
        .bind(reason)
        .bind(encode_datetime(now))
        .bind(item_id)
        .bind(from)
        .bind(also_from)
        .execute(&self.0)
        .await
        .repository()?;
        Ok(())
    }

    async fn recover(&self, now: DateTime<Utc>) -> Result<()> {
        let now = encode_datetime(now);
        let mut tx = begin_write(&self.0).await.repository()?;
        sqlx::query(
            r#"UPDATE "JukeboxRequest" SET "State"='Expired', "UpdatedAt"=?, "Reason"='expired'
            WHERE "State" IN ('Pending','Accepted') AND "ExpiresAt"<=?"#,
        )
        .bind(&now)
        .bind(&now)
        .execute(&mut *tx)
        .await
        .repository()?;
        sqlx::query(r#"UPDATE "JukeboxRequest" SET "State"='Failed', "UpdatedAt"=?, "Reason"='completion_unconfirmed'
            WHERE "State" IN ('Queued','Playing') AND
            (julianday("ScheduledFinish")<=julianday(?) OR NOT EXISTS
              (SELECT 1 FROM "PlayoutItem" p WHERE p."Id"="JukeboxRequest"."PlayoutItemId"
               AND p."JukeboxRequestId" IS NOT NULL AND p."MediaItemId"="JukeboxRequest"."MediaItemId"))"#)
            .bind(&now).bind(&now).execute(&mut *tx).await.repository()?;
        tx.commit().await.repository()
    }

    async fn events(
        &self,
        channel_id: i64,
        actor: RequestActor<'_>,
        after: i64,
    ) -> Result<Vec<RequestEvent>> {
        expire_due(&self.0, channel_id, Utc::now()).await?;
        let source = match actor {
            RequestActor::Operator => None,
            RequestActor::Source(source) => Some(source),
        };
        let rows = sqlx::query(
            r#"SELECT e."Id",e."RequestId",e."State",e."OccurredAt",e."Reason"
            FROM "JukeboxEvent" e JOIN "JukeboxRequest" r ON r."Id"=e."RequestId"
            WHERE r."ChannelId"=? AND (? IS NULL OR r."SourceId"=?) AND e."Id">?
            ORDER BY e."Id" LIMIT 100"#,
        )
        .bind(channel_id)
        .bind(source)
        .bind(source)
        .bind(after)
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                Ok(RequestEvent {
                    cursor: row.try_get("Id").repository()?,
                    request_id: row.try_get("RequestId").repository()?,
                    state: decode_state(row.try_get("State").repository()?)?,
                    at: decode_datetime("OccurredAt", row.try_get("OccurredAt").repository()?)?,
                    reason: row.try_get("Reason").repository()?,
                })
            })
            .collect()
    }
}
