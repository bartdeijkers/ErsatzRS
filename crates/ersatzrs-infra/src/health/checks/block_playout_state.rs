use super::super::{
    async_trait, sqlx_error, Db, HealthCheck, HealthCheckResult, HealthCheckStatus, Pool, Result,
    Row,
};
use crate::repositories::common::{decode_datetime, encode_enum};
use ersatzrs_core::scheduling::{validate_block_history_checkpoint, SchedulingSmartShuffleState};
use ersatzrs_domain::{FillerKind, PlayoutScheduleKind};
use std::collections::{BTreeMap, HashMap};

pub(crate) struct BlockPlayoutStateHealthCheck {
    pool: Pool<Db>,
}

impl BlockPlayoutStateHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self { pool }
    }
}

#[derive(serde::Deserialize)]
struct Anchor {
    #[serde(default)]
    version: Option<u32>,
    #[serde(default, alias = "cooldown")]
    smart_shuffle: SchedulingSmartShuffleState,
    #[serde(default)]
    history_start: Option<ersatzrs_time::DateTime<ersatzrs_time::Utc>>,
}

fn checkpoint_required(start: &str, context: Option<&str>) -> Option<bool> {
    if let Some(context) = context {
        let Ok(anchor) = serde_json::from_str::<Anchor>(context) else {
            return None;
        };
        if anchor.version.is_some_and(|version| version != 1)
            || anchor.smart_shuffle.version != SchedulingSmartShuffleState::default().version
        {
            return None;
        }
        if let Some(floor) = anchor.history_start {
            let Ok(start) = decode_datetime("Block programme start", start) else {
                return None;
            };
            // Explicit Reset keeps the old programme but starts fresh state at
            // its end. Retained pre-Reset rows are not restoration checkpoints.
            if start < floor {
                return Some(false);
            }
        }
    }
    Some(true)
}

// A history row can hold a large shuffle checkpoint. Match its narrow keys
// once per check, rather than walking every checkpoint for every programme.
// Keep all matches (including duplicates) and the original unmatched rows.
const BLOCK_ROWS: &str = r#"
    WITH "BlockHistory" AS MATERIALIZED (
        SELECT h."Id", h."PlayoutId", h."When", h."Finish"
        FROM "Playout" bp JOIN "PlayoutHistory" h ON h."PlayoutId" = bp."Id"
        WHERE bp."ScheduleKind" IN (?1, 'Block') AND h."Key" LIKE '%"BlockId"%'
    )
    SELECT p."Id", c."Number", c."Name", i."Start", i."Finish", h."Id" AS "HistoryId", a."Context"
    FROM "Playout" p JOIN "Channel" c ON c."Id" = p."ChannelId"
    LEFT JOIN "PlayoutItem" i ON i."PlayoutId" = p."Id"
    LEFT JOIN "PlayoutAnchor" a ON a."PlayoutId" = p."Id"
    LEFT JOIN "BlockHistory" h ON h."PlayoutId" = p."Id"
        AND h."When" = i."Start" AND h."Finish" = i."Finish"
    WHERE p."ScheduleKind" IN (?1, 'Block')
        AND (i."FillerKind" IN (?2, ?3, 'None', 'GuideMode')
             OR (i."Id" IS NULL AND c."IsEnabled" = 1 AND c."PlayoutSource" = 0))
    ORDER BY c."SortNumber", p."Id", i."Start"
"#;

async fn read_checkpoints(
    pool: &Pool<Db>,
) -> Result<(Vec<crate::db::DbRow>, HashMap<i64, Option<String>>)> {
    // A read-only transaction keeps IDs and details together across a concurrent
    // rebuild. Release it before any recovery checks acquire the pool again.
    let mut tx = pool.begin().await.map_err(sqlx_error)?;
    let rows = sqlx::query(BLOCK_ROWS)
        .bind(encode_enum(PlayoutScheduleKind::Block))
        .bind(encode_enum(FillerKind::None))
        .bind(encode_enum(FillerKind::GuideMode))
        .fetch_all(&mut *tx)
        .await
        .map_err(sqlx_error)?;
    let mut keys = Vec::new();
    for row in &rows {
        if let Some(key) = row
            .try_get::<Option<i64>, _>("HistoryId")
            .map_err(sqlx_error)?
        {
            keys.push(key);
        }
    }
    keys.sort_unstable();
    keys.dedup();
    let mut history = HashMap::with_capacity(keys.len());
    for batch in keys.chunks(500) {
        let mut query = sqlx::QueryBuilder::<Db>::new(
            r#"SELECT "Id", "Details" FROM "PlayoutHistory" WHERE "Id" IN ("#,
        );
        let mut ids = query.separated(", ");
        for key in batch {
            ids.push_bind(*key);
        }
        query.push(")");
        history.extend(
            query
                .build_query_as::<(i64, Option<String>)>()
                .fetch_all(&mut *tx)
                .await
                .map_err(sqlx_error)?,
        );
    }
    tx.commit().await.map_err(sqlx_error)?;
    Ok((rows, history))
}

#[async_trait]
impl HealthCheck for BlockPlayoutStateHealthCheck {
    fn title(&self) -> &'static str {
        "Block Playout State"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let (rows, history) = read_checkpoints(&self.pool).await?;
        let mut failures = BTreeMap::new();
        let mut empty = Vec::new();
        let now = ersatzrs_time::Utc::now();
        let mut recovered = std::collections::BTreeSet::new();
        for row in rows {
            let id: i64 = row.try_get("Id").map_err(sqlx_error)?;
            if failures.contains_key(&id) {
                continue;
            }
            // A gap between scheduled blocks can be intentional. Only warn
            // when the enabled playout has no timeline at all.
            let Some(start) = row
                .try_get::<Option<String>, _>("Start")
                .map_err(sqlx_error)?
            else {
                let number: Option<String> = row.try_get("Number").map_err(sqlx_error)?;
                let name: Option<String> = row.try_get("Name").map_err(sqlx_error)?;
                empty.push(format!(
                    "{} - {} (playout {id}): no scheduled Block items. Check templates, calendar and source collections, then rebuild the playout.",
                    number.unwrap_or_default(), name.unwrap_or_default()
                ));
                continue;
            };
            let context: Option<String> = row.try_get("Context").map_err(sqlx_error)?;
            let history_id: Option<i64> = row.try_get("HistoryId").map_err(sqlx_error)?;
            let details = history_id.and_then(|key| history.get(&key)?.as_deref());
            let required = checkpoint_required(&start, context.as_deref());
            if required == Some(false) {
                continue;
            }
            if required == Some(true) {
                match details {
                    Some(details) if validate_block_history_checkpoint(details).is_ok() => continue,
                    None if decode_datetime(
                        "Block finish",
                        row.try_get("Finish").map_err(sqlx_error)?,
                    )
                    .is_ok_and(|finish| finish <= now) =>
                    {
                        if recovered.contains(&id) {
                            continue;
                        }
                        // Older databases may already have pruned the checkpoint for
                        // an aired row. Run the scheduler's source validation once for
                        // this playout before recommending a destructive Reset.
                        let reference =
                            crate::repositories::SqliteSchedulingContentRepository::new(
                                self.pool.clone(),
                            )
                            .block_reference_data(id, now, 1, ersatzrs_time::Duration::zero())
                            .await
                            .map_err(|error| {
                                super::super::HealthCheckError::Database(error.to_string())
                            })?;
                        let boundary = reference
                            .existing_items
                            .iter()
                            .find(|i| i.start <= now && now < i.finish)
                            .map_or(now, |i| i.finish);
                        let floor = context
                            .as_deref()
                            .and_then(|c| serde_json::from_str::<Anchor>(c).ok())
                            .and_then(|a| a.history_start);
                        if ersatzrs_core::scheduling::validate_block_history_through(
                            &reference, boundary, floor,
                        )
                        .is_ok()
                        {
                            recovered.insert(id);
                            continue;
                        }
                    }
                    _ => {}
                }
            }
            {
                let number: Option<String> = row.try_get("Number").map_err(sqlx_error)?;
                let name: Option<String> = row.try_get("Name").map_err(sqlx_error)?;
                failures.insert(id, format!("{} - {} (playout {id}): missing or incompatible Block boundary checkpoint; Refresh is unsafe. Use an explicit Reset to create compatible state.", number.unwrap_or_default(), name.unwrap_or_default()));
            }
        }
        Ok(report(self.title(), failures, empty))
    }
}

fn report(title: &str, failures: BTreeMap<i64, String>, empty: Vec<String>) -> HealthCheckResult {
    if failures.is_empty() && empty.is_empty() {
        return HealthCheckResult::pass(title);
    }
    let (severity, brief) = if failures.is_empty() {
        (
            HealthCheckStatus::Warning,
            format!("{} empty Block playout(s)", empty.len()),
        )
    } else {
        (
            HealthCheckStatus::Fail,
            format!("{} Block state error(s)", failures.len()),
        )
    };
    HealthCheckResult::new(
        title,
        severity,
        failures
            .into_values()
            .chain(empty)
            .collect::<Vec<_>>()
            .join("\n"),
        brief,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Executor as _;

    #[tokio::test]
    async fn block_health_keeps_every_matching_checkpoint_and_missing_boundaries() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        pool.execute(r#"
            CREATE TABLE Channel (Id INTEGER PRIMARY KEY, Number TEXT, Name TEXT, SortNumber INTEGER, IsEnabled INTEGER, PlayoutSource INTEGER);
            CREATE TABLE Playout (Id INTEGER PRIMARY KEY, ChannelId INTEGER, ScheduleKind INTEGER);
            CREATE TABLE PlayoutItem (Id INTEGER PRIMARY KEY, PlayoutId INTEGER, Start TEXT, Finish TEXT, FillerKind INTEGER);
            CREATE TABLE PlayoutAnchor (PlayoutId INTEGER PRIMARY KEY, Context TEXT);
            CREATE TABLE PlayoutHistory (Id INTEGER PRIMARY KEY, PlayoutId INTEGER, "When" TEXT, Finish TEXT, Key TEXT, Details TEXT);
            INSERT INTO Channel VALUES (10,'1','example',1,1,0),(20,'2','empty',2,1,0);
            INSERT INTO Playout VALUES (1,10,'Block'),(2,20,2),(3,10,1);
            INSERT INTO PlayoutItem VALUES (1,1,'a','b',0),(2,1,'b','c',99),(3,1,'c','d','GuideMode'),(4,1,'d','e',1);
            INSERT INTO PlayoutHistory VALUES (1,1,'a','b','{"BlockId":1}','first'),
                (2,1,'a','b','{"BlockId":2}','second'),(3,1,'a','b','{}','wrong type'),
                (4,1,'b','d','{"BlockId":1}','wrong end'),(5,3,'b','c','{"BlockId":1}','wrong playout'),
                (6,1,'c','d','{"BlockId":1}',NULL);
            WITH RECURSIVE n(i) AS (SELECT 7 UNION ALL SELECT i+1 FROM n WHERE i < 507)
            INSERT INTO PlayoutHistory SELECT i,1,'c','d','{"BlockId":3}','extra' FROM n;
        "#).await.unwrap();
        let (rows, details) = read_checkpoints(&pool).await.unwrap();
        assert_eq!(rows.len(), 506);
        assert_eq!(details.len(), 504);
        assert_eq!(details[&1].as_deref(), Some("first"));
        assert_eq!(details[&2].as_deref(), Some("second"));
        assert_eq!(details[&6], None);
        assert_eq!(details[&507].as_deref(), Some("extra"));
        assert_eq!(rows[2].get::<String, _>("Start"), "b");
        assert_eq!(rows[2].get::<Option<i64>, _>("HistoryId"), None);
        assert_eq!(rows[505].get::<i64, _>("Id"), 2);
        assert_eq!(rows[505].get::<Option<String>, _>("Start"), None);
    }
}
