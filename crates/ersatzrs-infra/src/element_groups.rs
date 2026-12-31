//! Element groups are an opt-in layer on top of existing channel bindings.
//! Preview and apply use the same planner, and apply repeats it under a write lock.

mod archive;
mod catalog;
pub(crate) mod graphics;
mod plan;
mod teletext;
#[cfg(test)]
mod tests;

use std::fmt::Write as _;

use async_trait::async_trait;
use ersatzrs_core::repositories::{ElementGroupRepository, GroupArchive, RepositoryError, Result};
use ersatzrs_domain::element_groups::{GroupCatalog, GroupDraft, GroupReview};
use serde::Serialize;
use sha2::{Digest, Sha256};
use sqlx::SqliteConnection;
use unicode_normalization::UnicodeNormalization;

use crate::db::{begin_write, DbPool};
use crate::repositories::SqlxResultExt as _;

#[derive(Clone)]
pub struct SqliteElementGroupRepository(pub DbPool);

fn invalid(message: &str) -> RepositoryError {
    RepositoryError::Validation {
        field: "element group",
        message: message.to_owned(),
    }
}

fn stale() -> RepositoryError {
    RepositoryError::Conflict("element-group-stale".into())
}

fn key(name: &str) -> String {
    name.nfkc()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn digest(value: &impl Serialize) -> Result<String> {
    let bytes = serde_json::to_vec(value).map_err(|_| invalid("invalid-definition"))?;
    let mut token = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        let _ = write!(token, "{byte:02x}");
    }
    Ok(token)
}

#[async_trait]
impl ElementGroupRepository for SqliteElementGroupRepository {
    async fn catalog(&self) -> Result<GroupCatalog> {
        // read-only transaction: present membership and definitions from the same snapshot.
        let mut tx = self.0.begin().await.repository()?;
        let data = catalog::load(&mut tx).await?;
        tx.commit().await.repository()?;
        Ok(catalog::describe(data).await)
    }

    async fn review(&self, draft: &GroupDraft) -> Result<GroupReview> {
        let resources = catalog::preflight(&self.0, draft).await?;
        // read-only transaction: preview performs no writes. Save recomputes under begin_write.
        let mut tx = self.0.begin().await.repository()?;
        let preview = plan::review(&mut tx, draft, &resources).await?;
        tx.commit().await.repository()?;
        Ok(preview)
    }

    async fn save(&self, draft: &GroupDraft, token: &str) -> Result<i64> {
        let resources = catalog::preflight(&self.0, draft).await?;
        let mut tx = begin_write(&self.0).await.repository()?;
        let preview = plan::review(&mut tx, draft, &resources).await?;
        if !preview.ready || preview.token != token {
            return Err(stale());
        }
        let id = store_group(&mut tx, draft).await?;
        for channel in &preview.impacts {
            if channel.skipped {
                continue;
            }
            if channel.added {
                sqlx::query(
                    "INSERT INTO ElementGroupChannel (ElementGroupId, ChannelId) VALUES (?, ?)",
                )
                .bind(id)
                .bind(channel.channel_id)
                .execute(&mut *tx)
                .await
                .repository()?;
            }
            let pages = channel
                .pages
                .iter()
                .map(|p| p.page.map(|page| (p.element_id, page)).ok_or_else(stale))
                .collect::<Result<Vec<_>>>()?;
            teletext::apply(&mut tx, channel.channel_id, id, &pages).await?;
            if channel.removed {
                sqlx::query(
                    "DELETE FROM ElementGroupChannel WHERE ElementGroupId = ? AND ChannelId = ?",
                )
                .bind(id)
                .bind(channel.channel_id)
                .execute(&mut *tx)
                .await
                .repository()?;
            }
        }
        remove_obsolete(&mut tx, id, draft).await?;
        tx.commit().await.repository()?;
        Ok(id)
    }

    async fn delete_unlinked(&self, id: i64, revision: i64) -> Result<()> {
        // Only the group and its membership rows disappear. Guard the
        // confirmation against another tab linking or editing the group.
        let result = sqlx::query("DELETE FROM ElementGroup WHERE Id=? AND Revision=?
            AND NOT EXISTS (SELECT 1 FROM ElementGroupChannel WHERE ElementGroupId=ElementGroup.Id)")
            .bind(id).bind(revision).execute(&self.0).await.repository()?;
        if result.rows_affected() != 1 {
            return Err(stale());
        }
        Ok(())
    }

    async fn prepare_export(&self, id: i64, snapshot: &str) -> Result<String> {
        archive::prepare(&self.0, id, Some(snapshot))
            .await
            .map(|p| p.token)
    }

    async fn export(&self, id: i64, token: &str) -> Result<GroupArchive> {
        archive::export(&self.0, id, token).await
    }
}

async fn store_group(conn: &mut SqliteConnection, draft: &GroupDraft) -> Result<i64> {
    let name = draft.name.trim();
    let id = if draft.id == 0 {
        sqlx::query_scalar("INSERT INTO ElementGroup (Name, NameKey) VALUES (?, ?) RETURNING Id")
            .bind(name)
            .bind(key(name))
            .fetch_one(&mut *conn)
            .await
            .repository()?
    } else {
        let changed=sqlx::query("UPDATE ElementGroup SET Name=?, NameKey=?, Revision=Revision+1 WHERE Id=? AND Revision=?")
            .bind(name).bind(key(name)).bind(draft.id).bind(draft.revision)
            .execute(&mut *conn).await.repository()?;
        if changed.rows_affected() != 1 {
            return Err(stale());
        }
        draft.id
    };
    for &element in &draft.teletext {
        sqlx::query("INSERT INTO ElementGroupTeletext (ElementGroupId, TeletextElementId) VALUES (?, ?) ON CONFLICT DO NOTHING")
            .bind(id).bind(element).execute(&mut *conn).await.repository()?;
    }
    for &element in &draft.graphics {
        sqlx::query("INSERT INTO ElementGroupGraphics (ElementGroupId, GraphicsElementId) VALUES (?, ?) ON CONFLICT DO NOTHING")
            .bind(id).bind(element).execute(&mut *conn).await.repository()?;
    }
    Ok(id)
}

async fn remove_obsolete(conn: &mut SqliteConnection, id: i64, draft: &GroupDraft) -> Result<()> {
    for (sql,items) in [
        ("DELETE FROM ElementGroupTeletext WHERE ElementGroupId=? AND TeletextElementId NOT IN (SELECT value FROM json_each(?))",&draft.teletext),
        ("DELETE FROM ElementGroupGraphics WHERE ElementGroupId=? AND GraphicsElementId NOT IN (SELECT value FROM json_each(?))",&draft.graphics),
    ] {
        let selected=serde_json::to_string(items).map_err(|_|invalid("invalid-id"))?;
        sqlx::query(sql).bind(id).bind(selected).execute(&mut *conn).await.repository()?;
    }
    Ok(())
}
