//! Redacted projection of one attempt. Take one SQLite snapshot for
//! the revision, totals and page. Never select source URLs or provider JSON.
use super::{identity::ImportError, lifecycle::retryable_issue};
use crate::db::DbPool;
use ersatzrs_core::channel_packages::{Availability, Problem, Programme, Report, State};
use sqlx::{Row as _, SqliteConnection};

const PAGE_SIZE: i64 = 25;

// An absent or failed provider is not evidence that a source is unavailable.
macro_rules! classified {
    ($query:literal) => {
        concat!(
            r#"WITH "Items" AS (
            SELECT "Position","ItemId","Title","Issue","Resolved",
              CASE WHEN "Issue"='unavailable' THEN 1
                WHEN "Resolved"=1 AND "Issue" IS NULL THEN 0 ELSE 2 END AS "Availability"
            FROM "ChannelPackageProgramme" WHERE "ChannelId"=? AND ?=0
            UNION ALL
            SELECT i."Position",i."ItemId",i."Title",i."Issue",1,
              CASE WHEN i."Issue"='unavailable' THEN 1
                WHEN i."Issue" IS NULL THEN 0 ELSE 2 END
            FROM "ChannelPackageRetainedProgramme" i JOIN "ChannelPackage" p
              ON p."ChannelId"=i."ChannelId" AND p."Sha256"=i."Sha256"
            WHERE i."ChannelId"=? AND ?=1
        ) "#,
            $query
        )
    };
}

fn problem(code: &str) -> Problem {
    match code.strip_prefix("replacement_").unwrap_or(code) {
        "no-provider" => Problem::NoProvider,
        "ambiguous" => Problem::Ambiguous,
        "unsupported" | "oversized_metadata" => Problem::Unsupported,
        "provider-failed" => Problem::ProviderFailed,
        "not-single" => Problem::NotSingle,
        "unavailable" => Problem::Unavailable,
        "publication" => Problem::Publication,
        "archive" | "feed_destination" | "feed_unavailable" | "feed_invalid" => Problem::Feed,
        "interrupted" | "storage" => Problem::Interrupted,
        _ => Problem::Unknown,
    }
}

/// Read a page of the last operation or the retained bundle after a failure.
///
/// # Errors
/// Returns a redacted error for a missing attachment or failed read.
pub async fn read(
    pool: &DbPool,
    channel_id: i64,
    filter: Option<Availability>,
    page: i64,
    retained: bool,
) -> Result<Report, ImportError> {
    // Read-only transaction keeps the revision, counts and rows consistent.
    let mut tx = pool.begin().await?;
    let header = sqlx::query(
        r#"SELECT c."Name", p."PackageId", p."Revision", j."Phase", j."Issue",
            COALESCE(a."Activated",0) AS "HasLineup",
            (p."PendingArchive" IS NULL AND p."Sha256"=j."Sha256" AND
             j."Phase"='failed' AND a."Activated"=1 AND p."IsRemote"=0 AND
             EXISTS (SELECT 1 FROM "ChannelPackageRetainedProgramme" i
                     WHERE i."ChannelId"=p."ChannelId" AND i."Sha256"=p."Sha256")) AS "HasRetained",
            (p."PendingArchive" IS NULL AND p."Sha256"=j."Sha256" AND
              (j."Phase"='ready' OR (j."Phase"='failed' AND j."Issue"='no_playable_items'
               AND p."IsRemote"=0 AND COALESCE(a."Activated",0)=0))) AS "Retryable"
           FROM "ChannelPackage" p JOIN "Channel" c ON c."Id"=p."ChannelId"
           LEFT JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId"
           LEFT JOIN "ChannelPackagePlayout" a ON a."ChannelId"=p."ChannelId"
           WHERE p."ChannelId"=?"#,
    )
    .bind(channel_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(ImportError::Stale)?;

    let has_retained = header
        .try_get::<Option<bool>, _>("HasRetained")?
        .unwrap_or_default();
    if retained && !has_retained {
        return Err(ImportError::Stale);
    }
    let state = match header.try_get::<Option<&str>, _>("Phase")? {
        None => State::Imported,
        Some("ready") => State::Ready,
        Some("failed") => State::Failed,
        Some(_) => State::Pending,
    };
    let totals: Vec<(i64, i64)> = sqlx::query_as(classified!(
        r#"SELECT "Availability", COUNT(*) FROM "Items" GROUP BY "Availability""#
    ))
    .bind(channel_id)
    .bind(retained)
    .bind(channel_id)
    .bind(retained)
    .fetch_all(&mut *tx)
    .await?;
    let mut counts = [0; 3];
    for (group, count) in totals {
        counts[usize::try_from(group).map_err(|_| ImportError::Storage)?] = count;
    }
    let group = filter.map(|availability| match availability {
        Availability::Available => 0,
        Availability::Unavailable => 1,
        Availability::Unknown => 2,
    });
    let count = group.map_or_else(|| counts.iter().sum(), |index| counts[index]);
    let pages = ((count + PAGE_SIZE - 1) / PAGE_SIZE).max(1);
    let page = page.clamp(1, pages);
    let items = programmes(
        &mut tx,
        channel_id,
        group.and_then(|g| i64::try_from(g).ok()),
        page,
        retained,
        retained
            || header
                .try_get::<Option<bool>, _>("Retryable")?
                .unwrap_or_default(),
    )
    .await?;
    tx.commit().await?;
    Ok(Report {
        channel_id,
        name: header.try_get("Name")?,
        package_id: header.try_get("PackageId")?,
        revision: header.try_get("Revision")?,
        has_retained,
        retained,
        has_lineup: header.try_get("HasLineup")?,
        state,
        failure: header.try_get::<Option<&str>, _>("Issue")?.map(problem),
        available: counts[0],
        unavailable: counts[1],
        unknown: counts[2],
        filter,
        page,
        pages,
        items,
    })
}

async fn programmes(
    conn: &mut SqliteConnection,
    channel: i64,
    group: Option<i64>,
    page: i64,
    retained: bool,
    retryable: bool,
) -> Result<Vec<Programme>, ImportError> {
    let rows = sqlx::query(classified!(
        r#"SELECT * FROM "Items" WHERE (? IS NULL OR "Availability"=?)
           ORDER BY "Position" LIMIT ? OFFSET ?"#
    ))
    .bind(channel)
    .bind(retained)
    .bind(channel)
    .bind(retained)
    .bind(group)
    .bind(group)
    .bind(PAGE_SIZE)
    .bind((page - 1) * PAGE_SIZE)
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|row| {
            let issue: Option<&str> = row.try_get("Issue")?;
            Ok(Programme {
                position: row.try_get("Position")?,
                item_id: row.try_get("ItemId")?,
                title: row.try_get("Title")?,
                problem: issue.map(problem),
                availability: match row.try_get::<i64, _>("Availability")? {
                    0 => Availability::Available,
                    1 => Availability::Unavailable,
                    _ => Availability::Unknown,
                },
                retryable: retryable
                    && row.try_get("Resolved")?
                    && issue.is_some_and(retryable_issue),
            })
        })
        .collect()
}
