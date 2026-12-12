//! SQL-backed XMLTV guide projection.

use ersatzrs_core::programme::{project_occurrences, ProgrammeGuideItem, ProgrammeOccurrence};
use ersatzrs_core::xmltv::{
    XmltvBlockBehavior, XmltvGuideItem, XmltvProgramme, XmltvProgrammeContent,
};
use ersatzrs_domain::{FillerKind, CONFIG_KEY_XMLTV_BLOCK_BEHAVIOR};
use ersatzrs_time::{DateTime, Duration, Utc};
use sqlx::{Pool, Row};

use crate::db::Db;
use crate::repositories::common::{
    decode_enum_column, decode_optional_datetime, try_decode_signed_duration_text,
};
use crate::xmltv_metadata::load_content_cache;

pub use crate::xmltv_read::{
    GuideExpansionLimits, GuideExpansionUsage, GuideReadBudget, GuideReadLimits, GuideReadUsage,
};
pub use crate::xmltv_snapshot::{
    capture_guide_snapshot, CapturedGuideChannel, GuideSnapshot, GuideSnapshotComparison,
    GuideSnapshotDigestError, GuideSnapshotDigestLimits, GuideSnapshotError, GuideSnapshotFailure,
    GuideSnapshotPathAssociation, GuideSnapshotSource, GUIDE_SNAPSHOT_DIGEST_VERSION,
};

/// Metadata cache under the existing XMLTV hydration semantics.
pub type ProgrammeContentCache =
    std::collections::HashMap<i64, (Option<String>, XmltvProgrammeContent)>;

/// Read metadata through the caller's exact transaction and aggregate source budget.
///
/// This additive boundary preserves legacy metadata selection and hydration.
/// Source bounds apply before row retrieval and cache allocation. An expansion
/// policy additionally checks decoded lists and copies before allocation;
/// source and expansion usage remain separate from complete guide projection.
/// The transaction token pins preflight and retrieval to the same database
/// snapshot; an autocommit connection cannot call this boundary. The caller owns
/// the encompassing transaction and complete guide context.
///
/// # Errors
/// Returns database/decode, checked arithmetic or source-budget failures without
/// returning a partial cache. Successful earlier reads remain charged to budget.
pub async fn load_programme_content_in_transaction(
    transaction: &mut sqlx::Transaction<'_, Db>,
    media_item_ids: &[i64],
    budget: &mut GuideReadBudget,
) -> Result<ProgrammeContentCache, sqlx::Error> {
    let mut read = crate::xmltv_read::Read::snapshot(transaction, budget);
    crate::xmltv_metadata::load_content_cache_with_reader(&mut read, media_item_ids).await
}

const UNKNOWN_TITLE: &str = "Unknown";

/// Load XMLTV programme rows and apply the persisted XMLTV block behavior.
///
/// # Errors
///
/// Returns an error when a database row cannot be loaded or decoded.
pub async fn load_xmltv_programmes(
    pool: &Pool<Db>,
    start: DateTime<Utc>,
    finish: DateTime<Utc>,
) -> Result<Vec<XmltvProgramme>, sqlx::Error> {
    let behavior = load_xmltv_block_behavior(pool).await?;
    let items = load_guide_items(pool, start, finish, None).await?;
    Ok(project_occurrences(&items, behavior)
        .into_iter()
        .map(|occurrence| occurrence.programme)
        .filter(|programme| programme.start < finish && programme.stop > start)
        .map(|mut programme| {
            if programme.title.trim().is_empty() {
                UNKNOWN_TITLE.clone_into(&mut programme.title);
            }
            programme
        })
        .collect())
}

/// Load one channel's guide occurrences for native graphics or historical preview.
/// Hidden/disabled channels remain inspectable; no timeline or metadata is written.
///
/// # Errors
/// Returns a database/decode error, including when the bounded row limit is exceeded.
pub(crate) async fn load_channel_programmes(
    pool: &Pool<Db>,
    channel_id: i64,
    start: DateTime<Utc>,
    finish: DateTime<Utc>,
) -> Result<Vec<ProgrammeOccurrence>, sqlx::Error> {
    let behavior = load_xmltv_block_behavior(pool).await?;
    let items = load_guide_items(pool, start, finish, Some(channel_id)).await?;
    Ok(project_occurrences(&items, behavior))
}

async fn load_xmltv_block_behavior(pool: &Pool<Db>) -> Result<XmltvBlockBehavior, sqlx::Error> {
    let value =
        sqlx::query_scalar::<_, String>(r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(CONFIG_KEY_XMLTV_BLOCK_BEHAVIOR)
            .fetch_optional(pool)
            .await?;

    Ok(value
        .as_deref()
        .and_then(XmltvBlockBehavior::parse)
        .unwrap_or_default())
}

#[allow(clippy::too_many_lines)]
async fn load_guide_items(
    pool: &Pool<Db>,
    start: DateTime<Utc>,
    finish: DateTime<Utc>,
    channel_id: Option<i64>,
) -> Result<Vec<ProgrammeGuideItem>, sqlx::Error> {
    // Project complete stored occurrences before applying the guide window.
    // An arbitrary time padding can truncate a long, split programme and invent
    // a new programme start. Native reads are scoped and capped at 8192 rows.
    let mut query = sqlx::QueryBuilder::new(if channel_id.is_none() {
        include_str!("viewer_guide_items.sql")
    } else {
        ""
    });
    query.push("SELECT ");
    // Select on the viewing channel, so mirrors and sources can opt in
    // independently. Native graphics and historical preview keep real items.
    if channel_id.is_none() {
        query.push(
            r#"CASE WHEN c."XmltvBlockNames" = 1 AND p."ScheduleKind" IN (2, 'Block')
                      AND pi."GuideStart" IS NOT NULL AND pi."GuideFinish" IS NOT NULL
                      AND pi."BlockTitle" IS NULL
                THEN (SELECT b."Name" FROM "TemplateItem" t
                      JOIN "Block" b ON b."Id" = t."BlockId"
                      WHERE t."Id" = pi."GuideGroup")
               END AS "XmltvBlockTitle", "#,
        );
    }
    query.push(
        r#"c."Number" AS "Number",
               c."PlayoutSource" AS "PlayoutSource",
               c."PlayoutOffset" AS "PlayoutOffset",
               p."Id" AS "PlayoutId",
               p."ScheduleKind" AS "ScheduleKind",
               pi."Id" AS "ItemId",
               pi."MediaItemId" AS "MediaItemId",
               pi."InPoint" AS "InPoint",
               pi."OutPoint" AS "OutPoint",
               pi."Start" AS "Start",
               pi."Finish" AS "Finish",
               pi."GuideStart" AS "GuideStart",
               pi."GuideFinish" AS "GuideFinish",
               pi."GuideGroup" AS "GuideGroup",
               pi."FillerKind" AS "FillerKind",
               pi."CustomTitle" AS "CustomTitle"
           FROM "Channel" c
           JOIN "Playout" p ON p."ChannelId" = CASE
               WHEN c."PlayoutSource" = 1 THEN c."MirrorSourceChannelId"
               ELSE c."Id"
           END
           JOIN "#,
    );
    query.push(if channel_id.is_none() {
        "ViewerGuideItem"
    } else {
        "PlayoutItem"
    });
    query.push(
        r#" pi ON pi."PlayoutId" = p."Id"
           WHERE p."ScheduleKind" NOT IN (20, 'ExternalJson')"#,
    );
    if let Some(id) = channel_id {
        query.push(" AND c.\"Id\" = ").push_bind(id);
    } else {
        query.push(" AND c.\"IsEnabled\" = 1 AND c.\"ShowInEpg\" = 1");
    }
    query.push(" ORDER BY c.\"Number\", p.\"Id\", pi.\"Start\", pi.\"Id\"");
    if channel_id.is_some() {
        query.push(" LIMIT 8193");
    }
    let rows = query.build().fetch_all(pool).await?;
    if channel_id.is_some() && rows.len() > 8192 {
        return Err(sqlx::Error::Decode(
            "programme context exceeds 8192 source rows".into(),
        ));
    }

    let mut media_item_ids = Vec::with_capacity(rows.len());
    for row in &rows {
        if let Some(id) = row.try_get::<Option<i64>, _>("MediaItemId")? {
            media_item_ids.push(id);
        }
    }
    media_item_ids.sort_unstable();
    media_item_ids.dedup();
    let content_cache = load_content_cache(pool, &media_item_ids).await?;

    let mut items = guide_items_from_rows(rows, &content_cache, channel_id.is_none())?;
    items.extend(
        crate::external_json::guide::load_programme_items(pool, channel_id, start, finish).await?,
    );
    Ok(items)
}

fn guide_items_from_rows(
    rows: Vec<crate::db::DbRow>,
    content_cache: &crate::xmltv_metadata::ContentCache,
    public_xmltv: bool,
) -> Result<Vec<ProgrammeGuideItem>, sqlx::Error> {
    let mut items = Vec::with_capacity(rows.len());
    let mut named = std::collections::BTreeSet::new();
    for row in rows {
        let mut item = materialize_guide_row(&row, content_cache)?;
        let guide = &mut item.guide;
        let title = if public_xmltv {
            row.try_get::<Option<String>, _>("XmltvBlockTitle")?
                .filter(|name| !name.trim().is_empty())
        } else {
            None
        };
        if let (Some(title), Some(start), Some(stop)) =
            (title, guide.guide_start, guide.guide_finish)
        {
            // Hidden bumpers cannot open a programme. A repeated template
            // item in a later window is a separate occurrence.
            if guide.filler_kind != FillerKind::None
                || !named.insert((
                    guide.channel_number.clone(),
                    item.playout_id,
                    guide.guide_group,
                    start,
                    stop,
                ))
            {
                continue;
            }
            item.media_item_id = None;
            guide.start = start;
            guide.finish = stop;
            guide.custom_title = None;
            guide.title = title;
            guide.content = XmltvProgrammeContent::default();
        }
        items.push(item);
    }
    Ok(items)
}

pub(crate) fn materialize_guide_row(
    row: &crate::db::DbRow,
    content_cache: &crate::xmltv_metadata::ContentCache,
) -> Result<ProgrammeGuideItem, sqlx::Error> {
    let start_text: String = row.try_get("Start")?;
    let finish_text: String = row.try_get("Finish")?;
    let custom_title = row
        .try_get::<Option<String>, _>("CustomTitle")?
        .filter(|value| !value.trim().is_empty());
    let media_item_id: Option<i64> = row.try_get("MediaItemId")?;

    let source_start = parse_datetime(&start_text).ok_or_else(|| {
        sqlx::Error::Decode(format!("invalid PlayoutItem Start: {start_text}").into())
    })?;
    let source_finish = parse_datetime(&finish_text).ok_or_else(|| {
        sqlx::Error::Decode(format!("invalid PlayoutItem Finish: {finish_text}").into())
    })?;

    let (metadata_title, content) = media_item_id
        .and_then(|id| content_cache.get(&id))
        .cloned()
        .unwrap_or_else(|| (None, XmltvProgrammeContent::default()));
    let title = if media_item_id.is_none() {
        custom_title.clone().unwrap_or_default()
    } else {
        metadata_title
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_default()
    };

    let filler_kind: FillerKind = decode_enum_column("xmltv filler_kind", row, "FillerKind")
        .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?;

    let playout_source: i32 = row.try_get("PlayoutSource")?;
    let offset = if playout_source == 1 {
        row.try_get::<Option<String>, _>("PlayoutOffset")?
            .as_deref()
            .map(try_decode_signed_duration_text)
            .transpose()
            .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?
            .unwrap_or_default()
    } else {
        Duration::zero()
    };
    let start_at = source_start.checked_add_signed(offset).ok_or_else(|| {
        sqlx::Error::Decode("XMLTV mirror start overflows supported range".into())
    })?;
    let finish_at = source_finish.checked_add_signed(offset).ok_or_else(|| {
        sqlx::Error::Decode("XMLTV mirror finish overflows supported range".into())
    })?;
    // Retain the padding rows until grouping is complete. Discarding them
    // here truncates split films and moves their guide start during previews.
    let project_optional = |value: Option<DateTime<Utc>>| {
        value
            .map(|value| {
                value.checked_add_signed(offset).ok_or_else(|| {
                    sqlx::Error::Decode("XMLTV mirror guide time overflows supported range".into())
                })
            })
            .transpose()
    };
    let guide_start = decode_optional_datetime("xmltv guide_start", row.try_get("GuideStart")?)
        .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?;
    let guide_finish = decode_optional_datetime("xmltv guide_finish", row.try_get("GuideFinish")?)
        .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?;

    Ok(ProgrammeGuideItem {
        playout_id: row.try_get("PlayoutId")?,
        item_id: row.try_get("ItemId")?,
        media_item_id,
        schedule_kind: decode_enum_column("programme schedule kind", row, "ScheduleKind")
            .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?,
        in_point: try_decode_signed_duration_text(&row.try_get::<String, _>("InPoint")?)
            .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?,
        out_point: try_decode_signed_duration_text(&row.try_get::<String, _>("OutPoint")?)
            .map_err(|error| sqlx::Error::Decode(error.to_string().into()))?,
        guide: XmltvGuideItem {
            channel_number: row.try_get("Number")?,
            start: start_at,
            finish: finish_at,
            guide_start: project_optional(guide_start)?,
            guide_finish: project_optional(guide_finish)?,
            guide_group: row.try_get("GuideGroup")?,
            filler_kind,
            custom_title,
            title,
            content,
        },
    })
}

pub(crate) fn parse_datetime(text: &str) -> Option<DateTime<Utc>> {
    ersatzrs_time::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S")
        .or_else(|_| ersatzrs_time::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S"))
        .or_else(|_| ersatzrs_time::NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f"))
        .ok()
        .map(|ndt| DateTime::<Utc>::from_naive_utc_and_offset(ndt, Utc))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_missing_or_named_block_behavior() {
        assert_eq!(
            XmltvBlockBehavior::parse("SplitTimeEvenly"),
            Some(XmltvBlockBehavior::SplitTimeEvenly)
        );
        assert_eq!(
            XmltvBlockBehavior::parse("UseActualTimes"),
            Some(XmltvBlockBehavior::UseActualTimes)
        );
    }

    #[test]
    fn parses_sql_datetime_shapes() {
        assert!(parse_datetime("2026-04-17 20:00:00").is_some());
        assert!(parse_datetime("2026-04-17T20:00:00").is_some());
        assert!(parse_datetime("2026-04-17 20:00:00.123").is_some());
    }
}
