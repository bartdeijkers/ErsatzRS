//! Load library metadata in sets. Page documents and binary dependencies are
//! read only for an explicitly requested export.

use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_core::repositories::Result;
use ersatzrs_domain::{
    element_groups::{GroupCatalog, GroupChannel, GroupDraft, GroupPage},
    GraphicsElement,
};
use sqlx::{Row, SqliteConnection};

use super::{digest, graphics, stale, teletext};
use crate::repositories::{graphics::map_element, SqlxResultExt as _};

pub(super) struct Snapshot {
    pub catalog: GroupCatalog,
    pub graphics: BTreeMap<i64, GraphicsElement>,
    revisions: BTreeMap<i64, i64>,
}

impl Snapshot {
    /// Bind an offer to the selected definitions, including graphics that do
    /// not have a revision column. Do not send configuration or paths to the UI.
    pub fn fingerprint(&self, draft: &GroupDraft) -> Result<String> {
        let pages = draft
            .teletext
            .iter()
            .map(|id| self.revisions.get(id).ok_or_else(stale))
            .collect::<Result<Vec<_>>>()?;
        let graphics = draft
            .graphics
            .iter()
            .map(|id| self.graphics.get(id).ok_or_else(stale))
            .collect::<Result<Vec<_>>>()?;
        digest(&(draft, pages, graphics))
    }
}

async fn groups(conn: &mut SqliteConnection) -> Result<Vec<GroupDraft>> {
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT Id,Name,Revision FROM ElementGroup ORDER BY NameKey,Id",
    )
    .fetch_all(&mut *conn)
    .await
    .repository()?;
    let mut groups = Vec::with_capacity(rows.len());
    let mut indices = BTreeMap::new();
    for (id, name, revision) in rows {
        indices.insert(id, groups.len());
        groups.push(GroupDraft {
            id,
            name,
            revision,
            ..Default::default()
        });
    }
    let links = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT ElementGroupId, 0, ChannelId FROM ElementGroupChannel
         UNION ALL SELECT ElementGroupId, 1, TeletextElementId FROM ElementGroupTeletext
         UNION ALL SELECT ElementGroupId, 2, GraphicsElementId FROM ElementGroupGraphics
         ORDER BY 1,2,3",
    )
    .fetch_all(&mut *conn)
    .await
    .repository()?;
    for (group, kind, id) in links {
        let draft = &mut groups[*indices.get(&group).ok_or_else(stale)?];
        match kind {
            0 => draft.channels.push(id),
            1 => draft.teletext.push(id),
            _ => draft.graphics.push(id),
        }
    }
    Ok(groups)
}

pub(super) async fn load(conn: &mut SqliteConnection) -> Result<Snapshot> {
    let mut catalog = GroupCatalog::default();
    let mut revisions = BTreeMap::new();
    for row in sqlx::query(
        "SELECT Id,Name,PageNumber,Revision FROM TeletextElement ORDER BY Name COLLATE NOCASE,Id",
    )
    .fetch_all(&mut *conn)
    .await
    .repository()?
    {
        let id = row.try_get("Id").repository()?;
        revisions.insert(id, row.try_get("Revision").repository()?);
        let page: i64 = row.try_get("PageNumber").repository()?;
        catalog.teletext.push(GroupPage {
            id,
            name: row.try_get("Name").repository()?,
            page: u16::try_from(page).map_err(|_| stale())?,
        });
    }
    let mut graphics = BTreeMap::new();
    for row in sqlx::query("SELECT * FROM GraphicsElement ORDER BY Name COLLATE NOCASE,Id")
        .fetch_all(&mut *conn)
        .await
        .repository()?
    {
        let element = map_element(&row)?;
        graphics.insert(element.id, element);
    }
    let pending = teletext::pending_channels(conn)
        .await?
        .into_iter()
        .collect::<BTreeSet<_>>();
    for (id, name, number, teletext_enabled) in sqlx::query_as::<_, (i64, String, String, bool)>(
        "SELECT Id,Name,Number,TeletextEnabled FROM Channel ORDER BY SortNumber,Number,Id",
    )
    .fetch_all(&mut *conn)
    .await
    .repository()?
    {
        catalog.channels.push(GroupChannel {
            id,
            name,
            number,
            teletext_enabled,
            pending: pending.contains(&id),
        });
    }

    catalog.groups = groups(conn).await?;
    catalog.snapshot = digest(&(&catalog, &revisions, &graphics))?;
    Ok(Snapshot {
        catalog,
        graphics,
        revisions,
    })
}

/// Read resource metadata only after the read transaction has ended. The
/// preview and commit paths check only the definitions that were selected.
pub(super) async fn describe(mut data: Snapshot) -> GroupCatalog {
    let mut unavailable = BTreeSet::new();
    for element in data.graphics.values() {
        let info = graphics::describe(element).await;
        if !info.portable || info.missing {
            unavailable.insert(info.id);
        }
        data.catalog.graphics.push(info);
    }
    data.catalog
        .graphics
        .sort_by_cached_key(|g| g.name.to_lowercase());
    for group in &mut data.catalog.groups {
        group.rename_for_export = !graphics::portable_text(&group.name);
        group.exportable = (!group.graphics.is_empty() || !group.teletext.is_empty())
            && !group.graphics.iter().any(|id| unavailable.contains(id))
            && !group.rename_for_export;
    }
    data.catalog
}

pub(super) struct Preflight {
    definitions: String,
    missing: BTreeSet<i64>,
}

impl Preflight {
    pub fn check(&self, data: &Snapshot, draft: &GroupDraft) -> Result<&BTreeSet<i64>> {
        let selected = draft
            .graphics
            .iter()
            .map(|id| Ok((*id, data.graphics.get(id).ok_or_else(stale)?)))
            .collect::<Result<BTreeMap<_, _>>>()?;
        if self.definitions != digest(&selected)? {
            return Err(stale());
        }
        Ok(&self.missing)
    }
}

/// Do not wait on filesystem I/O under the SQLite writer lock. The transaction
/// rechecks that these same definitions still apply before using the result.
pub(super) async fn preflight(pool: &crate::db::DbPool, draft: &GroupDraft) -> Result<Preflight> {
    let mut graphics = BTreeMap::new();
    if !draft.graphics.is_empty() {
        let ids = serde_json::to_string(&draft.graphics).map_err(|_| stale())?;
        for row in sqlx::query(
            "SELECT * FROM GraphicsElement WHERE Id IN (SELECT value FROM json_each(?))",
        )
        .bind(ids)
        .fetch_all(pool)
        .await
        .repository()?
        {
            let item = map_element(&row)?;
            graphics.insert(item.id, item);
        }
    }
    let definitions = digest(&graphics)?;
    let mut missing = BTreeSet::new();
    for item in graphics.values() {
        if graphics::missing_resource(item).await {
            missing.insert(item.id);
        }
    }
    Ok(Preflight {
        definitions,
        missing,
    })
}
