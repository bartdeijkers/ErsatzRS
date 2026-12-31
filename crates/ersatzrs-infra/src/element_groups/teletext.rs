//! Project group membership onto actual Atlas instances in the caller's transaction.
//! Only the explicit Atlas publication path can change an accepted generation.

use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::{
    parse_teletext_element_page_number, TeletextPageNumber, TeletextProfileSetting,
    TeletextProfileValue,
};
use serde::{Deserialize, Serialize};
use sqlx::{Row as _, SqliteConnection};

use crate::repositories::{SqliteTeletextProfileRepository, SqlxResultExt as _};

type Pages = BTreeSet<(i64, u16)>;

#[derive(Debug, Serialize)]
pub(super) struct Slot {
    id: i64,
    pub(super) element_id: i64,
    pub(super) page: u16,
    element_revision: i64,
    pub(super) ours: bool,
    pub(super) shared: bool,
}

#[derive(Debug, Serialize)]
pub(super) struct ChannelState {
    pub(super) slots: Vec<Slot>,
    pub(super) reserved: Vec<u16>,
    pub(super) pending: bool,
    // Settings, template edits and manual Atlas saves advance this even when
    // all visible numbers stay the same. Include it in the reviewed token.
    revision: i64,
    accepted_generation: Option<i64>,
    before: Option<Pages>,
    source_changed: bool,
}

fn invalid(value: &str) -> RepositoryError {
    RepositoryError::Decode {
        kind: "element group teletext",
        value: value.to_owned(),
    }
}

fn conflict() -> RepositoryError {
    RepositoryError::Conflict("teletext page changed".into())
}

pub(super) async fn pending_channels(conn: &mut SqliteConnection) -> Result<Vec<i64>> {
    sqlx::query_scalar(
        r#"SELECT "ChannelId" FROM "ElementGroupTeletextPending" ORDER BY "ChannelId""#,
    )
    .fetch_all(conn)
    .await
    .repository()
}

pub(super) async fn channel_state(
    conn: &mut SqliteConnection,
    channel: i64,
    group: i64,
) -> Result<ChannelState> {
    // A detached template may have changed without advancing this channel's
    // Atlas revision. Re-linking its original number is then a new edition.
    let atlas = sqlx::query(
        r#"SELECT COALESCE(a."Revision", 0) AS "Revision", COALESCE(a."GuidePages", '') AS "Layout",
                  p."BeforePages", g."GenerationId",
                  EXISTS (SELECT 1 FROM json_each(p."BeforePages") b
                          LEFT JOIN "TeletextElement" e ON e."Id" = json_extract(b.value, '$[0]')
                          WHERE e."Revision" IS NOT json_extract(b.value, '$[2]')) AS "SourceChanged"
           FROM "Channel" c
           LEFT JOIN "TeletextAcceptedGenerationCurrent" g ON g."ChannelId" = c."Id"
           LEFT JOIN "ChannelTeletextAtlas" a ON a."ChannelId" = c."Id"
           LEFT JOIN "ElementGroupTeletextPending" p ON p."ChannelId" = c."Id"
           WHERE c."Id" = ?"#,
    )
    .bind(channel)
    .fetch_one(&mut *conn)
    .await
    .repository()?;
    let layout: String = atlas.try_get("Layout").repository()?;
    let before = atlas
        .try_get::<Option<String>, _>("BeforePages")
        .repository()?
        .as_deref()
        .map(serde_json::from_str::<Vec<(i64, u16, i64)>>)
        .transpose()
        .map_err(|_| invalid("pending pages"))?
        .map(|pages| pages.into_iter().map(|(id, page, _)| (id, page)).collect());
    let rows = sqlx::query(
        r#"SELECT l."Id", l."TeletextElementId", e."Revision", COALESCE(l."PageNumber", e."PageNumber") AS "Page",
                  EXISTS (SELECT 1 FROM "ElementGroupTeletextLink" g
                          WHERE g."ChannelTeletextElementId" = l."Id" AND g."ElementGroupId" = ?1) AS "Ours",
                  l."IsGroupOwned" = 0 OR EXISTS (SELECT 1 FROM "ElementGroupTeletextLink" g
                          WHERE g."ChannelTeletextElementId" = l."Id" AND g."ElementGroupId" <> ?1) AS "Shared"
           FROM "ChannelTeletextElement" l
           JOIN "TeletextElement" e ON e."Id" = l."TeletextElementId"
           WHERE l."ChannelId" = ?2 AND l."IsEnabled" = 1
           ORDER BY "Page", l."Id""#,
    )
    .bind(group)
    .bind(channel)
    .fetch_all(&mut *conn)
    .await
    .repository()?;
    let slots = rows
        .iter()
        .map(|row| {
            Ok(Slot {
                id: row.try_get("Id").repository()?,
                element_id: row.try_get("TeletextElementId").repository()?,
                page: row.try_get("Page").repository()?,
                element_revision: row.try_get("Revision").repository()?,
                ours: row.try_get("Ours").repository()?,
                shared: row.try_get("Shared").repository()?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(ChannelState {
        slots,
        reserved: reservations(conn, channel, &layout).await?,
        pending: before.is_some(),
        revision: atlas.try_get("Revision").repository()?,
        accepted_generation: atlas.try_get("GenerationId").repository()?,
        before,
        source_changed: atlas.try_get("SourceChanged").repository()?,
    })
}

fn setting(settings: &[TeletextProfileSetting], key: &str) -> Option<u16> {
    settings.iter().find_map(|s| match &s.value {
        TeletextProfileValue::Literal(value) if s.key == key => value.trim().parse().ok(),
        _ => None,
    })
}

/// The Atlas editor prefills one index and one page per selected guide source.
/// Explicit layouts reserve their numbers even when the guide is switched off.
async fn reservations(conn: &mut SqliteConnection, channel: i64, layout: &str) -> Result<Vec<u16>> {
    #[derive(Deserialize)]
    struct GuidePage {
        page: TeletextPageNumber,
    }
    let mut numbers = BTreeSet::new();
    if !layout.is_empty() {
        let pages: Vec<GuidePage> =
            serde_json::from_str(layout).map_err(|_| invalid("guide pages"))?;
        numbers.extend(pages.into_iter().map(|p| p.page.get()));
    }
    let profiles =
        SqliteTeletextProfileRepository::group_page_settings(conn, channel, layout.is_empty())
            .await?;
    for (addon, settings) in profiles {
        let Some(first) = setting(&settings, "PAGE_START") else {
            continue;
        };
        let last = setting(&settings, "PAGE_END")
            .unwrap_or(first)
            .max(first)
            .min(899);
        if addon == "org.ersatzrs.addon.tvguide-teletext" {
            if layout.is_empty() {
                let index = setting(&settings, "INDEX_PAGE").unwrap_or(first);
                numbers.insert(index);
                let count = guide_source_count(conn, channel).await?;
                numbers.extend((first..=last).filter(|n| *n != index).take(count));
            }
        } else if addon == "org.ersatzrs.addon.jukebox-teletext" {
            // The producer has no PAGE_END. Its public repertoire takes 20
            // entries per page and an empty collection still shows one page.
            let count = crate::jukebox_viewer::teletext_entry_count(conn, channel)
                .await
                .repository()?;
            numbers.extend((first..=899).take(usize::from(count.div_ceil(20).max(1))));
        } else {
            numbers.extend(first..=last);
        }
    }
    Ok(numbers
        .into_iter()
        .filter_map(|n| parse_teletext_element_page_number(&n.to_string()))
        .collect())
}

async fn guide_source_count(conn: &mut SqliteConnection, channel: i64) -> Result<usize> {
    let raw: Option<String> = sqlx::query_scalar(
        r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = 'teletext.guide_selection'"#,
    )
    .fetch_optional(conn)
    .await
    .repository()?;
    Ok(raw
        .and_then(|raw| serde_json::from_str::<BTreeMap<String, Vec<i64>>>(&raw).ok())
        .and_then(|mut sources| sources.remove(&channel.to_string()))
        .map_or(1, |ids| ids.into_iter().filter(|id| *id > 0).count().max(1)))
}

fn current_pages(state: &ChannelState) -> Pages {
    state
        .slots
        .iter()
        .map(|slot| (slot.element_id, slot.page))
        .collect()
}

pub(super) fn needs_publication(state: &ChannelState, pages: &[(i64, u16)]) -> bool {
    let after: Pages = state
        .slots
        .iter()
        .filter(|s| !s.ours || s.shared)
        .map(|s| (s.element_id, s.page))
        .chain(pages.iter().copied())
        .collect();
    match &state.before {
        // The pre-edit channel draft can already differ from what is on air.
        // Only a successful Atlas publication or explicit Off can clear work
        // for an active edition. An unpublished draft can still be undone.
        Some(before) => {
            state.accepted_generation.is_some() || state.source_changed || *before != after
        }
        None => current_pages(state) != after,
    }
}

/// Apply only differences. An ownership-only change must leave Atlas's revision,
/// publication key, instance settings and working guide completely untouched.
pub(super) async fn apply(
    conn: &mut SqliteConnection,
    channel: i64,
    group: i64,
    pages: &[(i64, u16)],
) -> Result<()> {
    let state = channel_state(conn, channel, group).await?;
    let desired: Pages = pages.iter().copied().collect();
    let mut used: BTreeSet<_> = state.reserved.iter().copied().collect();
    for s in &state.slots {
        if !s.ours || desired.contains(&(s.element_id, s.page)) {
            used.insert(s.page);
        } else if s.shared {
            release(conn, group, s.id).await?;
            used.insert(s.page);
        } else {
            // Even the last owner must release its reference before removing
            // the instance. The other channels and library template survive.
            remove_instance(conn, group, s).await?;
        }
    }
    let mut templates = BTreeSet::new();
    for &(element, page) in pages {
        if !templates.insert(element) {
            return Err(conflict());
        }
        let existing = state
            .slots
            .iter()
            .find(|s| s.element_id == element && s.page == page);
        if existing.is_some_and(|s| s.ours) {
            continue;
        }
        let link = if let Some(existing) = existing {
            if state.reserved.contains(&page)
                || state
                    .slots
                    .iter()
                    .any(|s| s.id != existing.id && s.page == page)
            {
                return Err(conflict());
            }
            existing.id
        } else {
            if !used.insert(page)
                || parse_teletext_element_page_number(&format!("{page:X}")) != Some(page)
            {
                return Err(conflict());
            }
            insert_instance(conn, channel, element, page).await?
        };
        sqlx::query(
            r#"INSERT INTO "ElementGroupTeletextLink"
                   ("ElementGroupId", "ChannelId", "TeletextElementId", "ChannelTeletextElementId")
               VALUES (?, ?, ?, ?)"#,
        )
        .bind(group)
        .bind(channel)
        .bind(element)
        .bind(link)
        .execute(&mut *conn)
        .await
        .repository()?;
    }
    let pending = needs_publication(&state, pages);
    if pending && !state.pending {
        let versions: Vec<_> = state
            .slots
            .iter()
            .map(|s| (s.element_id, s.page, s.element_revision))
            .collect();
        let before = serde_json::to_string(&versions).map_err(|_| invalid("pending pages"))?;
        sqlx::query(r#"INSERT INTO "ElementGroupTeletextPending" ("ChannelId", "BeforePages") VALUES (?, ?)"#)
            .bind(channel).bind(before).execute(conn).await.repository()?;
    } else if !pending && state.pending {
        sqlx::query(r#"DELETE FROM "ElementGroupTeletextPending" WHERE "ChannelId" = ?"#)
            .bind(channel)
            .execute(conn)
            .await
            .repository()?;
    }
    Ok(())
}

async fn insert_instance(
    conn: &mut SqliteConnection,
    channel: i64,
    element: i64,
    page: u16,
) -> Result<i64> {
    // All slots participate, including disabled ones. Never upsert over a
    // pre-existing instance. The explicit local number survives template edits.
    sqlx::query_scalar(
        r#"INSERT INTO "ChannelTeletextElement"
               ("ChannelId", "TeletextElementId", "PageNumber", "InstanceSlot", "IsGroupOwned")
           SELECT ?1, ?2, ?3, COALESCE(MAX("InstanceSlot") + 1, 0), 1
           FROM "ChannelTeletextElement" WHERE "ChannelId" = ?1 AND "TeletextElementId" = ?2
           RETURNING "Id""#,
    )
    .bind(channel)
    .bind(element)
    .bind(page)
    .fetch_one(conn)
    .await
    .repository()
}

async fn release(conn: &mut SqliteConnection, group: i64, link: i64) -> Result<()> {
    sqlx::query(r#"DELETE FROM "ElementGroupTeletextLink" WHERE "ElementGroupId" = ? AND "ChannelTeletextElementId" = ?"#)
        .bind(group).bind(link).execute(conn).await.repository()?;
    Ok(())
}

async fn remove_instance(conn: &mut SqliteConnection, group: i64, slot: &Slot) -> Result<()> {
    release(conn, group, slot.id).await?;
    let deleted = sqlx::query(
        r#"DELETE FROM "ChannelTeletextElement" WHERE "Id" = ?1 AND "IsGroupOwned" = 1
           AND NOT EXISTS (SELECT 1 FROM "ElementGroupTeletextLink" WHERE "ChannelTeletextElementId" = ?1)"#,
    )
    .bind(slot.id).execute(conn).await.repository()?;
    if deleted.rows_affected() != 1 {
        return Err(conflict());
    }
    Ok(())
}
