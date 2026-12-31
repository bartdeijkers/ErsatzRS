//! `SQLite` storage for the teletext element library and channel links.

use async_trait::async_trait;
use ersatzrs_core::repositories::{RepositoryError, Result, TeletextElementRepository};
use ersatzrs_domain::{
    ChannelTeletextElement, EntityId, TeletextElement, TeletextElementBinding,
    TeletextElementBindingSource, TeletextElementSourceFormat, TeletextElementSummary,
    TeletextElementUsage,
};
use sqlx::{Pool, Row};

use crate::db::{Db, DbRow};
use crate::repositories::SqlxResultExt as _;

fn group_conflict() -> RepositoryError {
    RepositoryError::Conflict("teletext element group".into())
}

/// Check a direct edit under the same writer reservation as the mutation.
/// Disabled instances cannot act as group members. A manually saved instance
/// gains independent ownership and must survive the last group detachment.
async fn guard_direct_edit(
    conn: &mut sqlx::SqliteConnection,
    channel: i64,
    element: i64,
    link: Option<i64>,
    page: Option<u16>,
    enabled: bool,
) -> Result<()> {
    let grouped: bool = sqlx::query_scalar(
        r#"SELECT EXISTS (
               SELECT 1 FROM "ChannelTeletextElement" l
               JOIN "TeletextElement" e ON e."Id" = l."TeletextElementId"
               JOIN "ElementGroupTeletextLink" g ON g."ChannelTeletextElementId" = l."Id"
               WHERE l."ChannelId" = ?1 AND
                  CASE WHEN l."TeletextElementId" = ?2 AND
                            ((?3 IS NULL AND l."InstanceSlot" = 0) OR l."Id" = ?3)
                       THEN NOT ?4
                       ELSE ?4 AND COALESCE(l."PageNumber", e."PageNumber") =
                            COALESCE(?5, (SELECT "PageNumber" FROM "TeletextElement" WHERE "Id" = ?2))
                  END)"#,
    )
    .bind(channel).bind(element).bind(link).bind(enabled).bind(page)
    .fetch_one(conn).await.repository()?;
    if grouped {
        return Err(group_conflict());
    }
    Ok(())
}

/// A group needs unique *default* numbers even where a channel override
/// masks a collision. Inherited links must also keep their effective slot
/// clear of other grouped instances on the same channel.
async fn guard_group_numbers(
    conn: &mut sqlx::SqliteConnection,
    element: EntityId,
    number: u16,
) -> Result<()> {
    let conflict: bool = sqlx::query_scalar(
        r#"SELECT EXISTS (
               SELECT 1 FROM "ElementGroupTeletext" a
               JOIN "ElementGroupTeletext" b ON b."ElementGroupId" = a."ElementGroupId"
               JOIN "TeletextElement" e ON e."Id" = b."TeletextElementId"
               WHERE a."TeletextElementId" = ?1 AND e."Id" <> ?1 AND e."PageNumber" = ?2
               UNION ALL
               SELECT 1 FROM "ChannelTeletextElement" a
               JOIN "ChannelTeletextElement" b ON b."ChannelId" = a."ChannelId" AND a."Id" <> b."Id"
               JOIN "TeletextElement" e ON e."Id" = b."TeletextElementId"
               WHERE a."TeletextElementId" = ?1 AND a."PageNumber" IS NULL
                 AND a."IsEnabled" = 1 AND b."IsEnabled" = 1
                 AND COALESCE(b."PageNumber", e."PageNumber") = ?2
                 AND EXISTS (SELECT 1 FROM "ElementGroupTeletextLink" g
                             WHERE g."ChannelTeletextElementId" IN (a."Id", b."Id")))"#,
    )
    .bind(element)
    .bind(number)
    .fetch_one(conn)
    .await
    .repository()?;
    if conflict {
        return Err(group_conflict());
    }
    Ok(())
}

#[derive(Clone)]
pub struct SqliteTeletextElementRepository(pub Pool<Db>);

fn decode_error(value: &str) -> RepositoryError {
    RepositoryError::Decode {
        kind: "teletext element",
        value: value.to_owned(),
    }
}

fn page_number(value: i64) -> Result<u16> {
    u16::try_from(value).map_err(|_| decode_error("page number"))
}

fn bindings_from_json(value: &str) -> Result<Vec<TeletextElementBinding>> {
    serde_json::from_str(value).map_err(|_| decode_error("bindings"))
}

fn bindings_to_json(bindings: &[TeletextElementBinding]) -> Result<String> {
    serde_json::to_string(bindings).map_err(|_| decode_error("bindings"))
}

fn map_element(row: &DbRow) -> Result<TeletextElement> {
    let format: i32 = row.try_get("SourceFormat").repository()?;
    Ok(TeletextElement {
        id: row.try_get("Id").repository()?,
        name: row.try_get("Name").repository()?,
        source_format: TeletextElementSourceFormat::from_i32(format)
            .ok_or_else(|| decode_error("source format"))?,
        source_file_name: row.try_get("SourceFileName").repository()?,
        document: row.try_get("Document").repository()?,
        page_number: page_number(row.try_get("PageNumber").repository()?)?,
        subpage_count: u16::try_from(row.try_get::<i64, _>("SubpageCount").repository()?)
            .map_err(|_| decode_error("subpage count"))?,
        cycle_seconds: u16::try_from(row.try_get::<i64, _>("CycleSeconds").repository()?)
            .map_err(|_| decode_error("cycle seconds"))?,
        bindings: bindings_from_json(&row.try_get::<String, _>("Bindings").repository()?)?,
        revision: row.try_get("Revision").repository()?,
        updated_at: row.try_get("UpdatedAt").repository()?,
    })
}

async fn name_taken(pool: &Pool<Db>, name: &str, id: EntityId) -> Result<bool> {
    let count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "TeletextElement" WHERE "Name" = ? AND "Id" <> ?"#,
    )
    .bind(name)
    .bind(id)
    .fetch_one(pool)
    .await
    .repository()?;
    Ok(count > 0)
}

fn now() -> String {
    ersatzrs_time::Utc::now().to_rfc3339_opts(ersatzrs_time::SecondsFormat::Secs, true)
}

#[async_trait]
impl TeletextElementRepository for SqliteTeletextElementRepository {
    async fn list_summaries(&self) -> Result<Vec<TeletextElementSummary>> {
        let rows = sqlx::query(
            r#"SELECT e."Id", e."Name", e."SourceFormat", e."PageNumber", e."SubpageCount", e."CycleSeconds",
                      e."Bindings", e."Revision",
                      (SELECT COUNT(DISTINCT c."ChannelId") FROM "ChannelTeletextElement" c
                        WHERE c."TeletextElementId" = e."Id") AS "ChannelCount"
               FROM "TeletextElement" e
               ORDER BY e."Name" COLLATE NOCASE, e."Id""#,
        )
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                let format: i32 = row.try_get("SourceFormat").repository()?;
                let bindings =
                    bindings_from_json(&row.try_get::<String, _>("Bindings").repository()?)?;
                let unset = bindings
                    .iter()
                    .filter(|binding| binding.source == TeletextElementBindingSource::Unset)
                    .count();
                Ok(TeletextElementSummary {
                    cycle_seconds: u16::try_from(
                        row.try_get::<i64, _>("CycleSeconds").repository()?,
                    )
                    .map_err(|_| decode_error("cycle"))?,
                    id: row.try_get("Id").repository()?,
                    name: row.try_get("Name").repository()?,
                    source_format: TeletextElementSourceFormat::from_i32(format)
                        .ok_or_else(|| decode_error("source format"))?,
                    page_number: page_number(row.try_get("PageNumber").repository()?)?,
                    subpage_count: u16::try_from(
                        row.try_get::<i64, _>("SubpageCount").repository()?,
                    )
                    .map_err(|_| decode_error("subpage count"))?,
                    revision: row.try_get("Revision").repository()?,
                    fields: bindings
                        .iter()
                        .map(|b| b.field.clone())
                        .collect::<std::collections::BTreeSet<_>>()
                        .into_iter()
                        .collect(),
                    binding_count: u16::try_from(bindings.len()).unwrap_or(u16::MAX),
                    unset_binding_count: u16::try_from(unset).unwrap_or(u16::MAX),
                    channel_count: u16::try_from(
                        row.try_get::<i64, _>("ChannelCount").repository()?,
                    )
                    .unwrap_or(u16::MAX),
                })
            })
            .collect()
    }

    async fn get(&self, id: EntityId) -> Result<Option<TeletextElement>> {
        sqlx::query(r#"SELECT * FROM "TeletextElement" WHERE "Id" = ?"#)
            .bind(id)
            .fetch_optional(&self.0)
            .await
            .repository()?
            .as_ref()
            .map(map_element)
            .transpose()
    }

    async fn create(&self, element: &TeletextElement) -> Result<EntityId> {
        if name_taken(&self.0, &element.name, 0).await? {
            return Err(RepositoryError::Conflict(
                "teletext element name".to_owned(),
            ));
        }
        let result = sqlx::query(
            r#"INSERT INTO "TeletextElement" (
                   "Name", "SourceFormat", "SourceFileName", "Document", "PageNumber",
                   "SubpageCount", "CycleSeconds", "Bindings", "Revision", "UpdatedAt"
               ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, ?)"#,
        )
        .bind(&element.name)
        .bind(element.source_format.as_i32())
        .bind(&element.source_file_name)
        .bind(&element.document)
        .bind(i64::from(element.page_number))
        .bind(i64::from(element.subpage_count))
        .bind(i64::from(element.cycle_seconds))
        .bind(bindings_to_json(&element.bindings)?)
        .bind(now())
        .execute(&self.0)
        .await
        .repository()?;
        Ok(crate::db::last_insert_id(result))
    }

    async fn update(&self, element: &TeletextElement, expected_revision: i64) -> Result<i64> {
        if name_taken(&self.0, &element.name, element.id).await? {
            return Err(RepositoryError::Conflict(
                "teletext element name".to_owned(),
            ));
        }
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let result = sqlx::query(
            r#"UPDATE "TeletextElement" SET
                   "Name" = ?, "SourceFormat" = ?, "SourceFileName" = ?, "Document" = ?,
                   "PageNumber" = ?, "SubpageCount" = ?, "CycleSeconds" = ?, "Bindings" = ?,
                   "Revision" = "Revision" + 1, "UpdatedAt" = ?
               WHERE "Id" = ? AND "Revision" = ?"#,
        )
        .bind(&element.name)
        .bind(element.source_format.as_i32())
        .bind(&element.source_file_name)
        .bind(&element.document)
        .bind(i64::from(element.page_number))
        .bind(i64::from(element.subpage_count))
        .bind(i64::from(element.cycle_seconds))
        .bind(bindings_to_json(&element.bindings)?)
        .bind(now())
        .bind(element.id)
        .bind(expected_revision)
        .execute(&mut *tx)
        .await
        .repository()?;
        if result.rows_affected() == 1 {
            guard_group_numbers(&mut tx, element.id, element.page_number).await?;
            tx.commit().await.repository()?;
            return Ok(expected_revision + 1);
        }
        tx.rollback().await.repository()?;
        if self.get(element.id).await?.is_none() {
            return Err(RepositoryError::NotFound {
                kind: "teletext element",
                id: element.id,
            });
        }
        Err(RepositoryError::Conflict(
            "teletext element revision".to_owned(),
        ))
    }

    async fn delete(&self, id: EntityId) -> Result<bool> {
        let mut transaction = crate::db::begin_write(&self.0).await.repository()?;
        if sqlx::query_scalar::<_, bool>(
            r#"SELECT EXISTS (SELECT 1 FROM "ElementGroupTeletext" WHERE "TeletextElementId" = ?)"#,
        )
        .bind(id)
        .fetch_one(&mut *transaction)
        .await
        .repository()?
        {
            return Err(group_conflict());
        }
        sqlx::query(r#"DELETE FROM "ChannelTeletextElement" WHERE "TeletextElementId" = ?"#)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .repository()?;
        let result = sqlx::query(r#"DELETE FROM "TeletextElement" WHERE "Id" = ?"#)
            .bind(id)
            .execute(&mut *transaction)
            .await
            .repository()?;
        transaction.commit().await.repository()?;
        Ok(result.rows_affected() == 1)
    }

    async fn usage(&self, element_id: EntityId) -> Result<Vec<TeletextElementUsage>> {
        let rows = sqlx::query(
            r#"SELECT c."Id" AS "ChannelId", c."Number", c."Name",
                      COALESCE(l."PageNumber", e."PageNumber") AS "EffectivePage",
                      l."IsEnabled"
               FROM "ChannelTeletextElement" l
               JOIN "Channel" c ON c."Id" = l."ChannelId"
               JOIN "TeletextElement" e ON e."Id" = l."TeletextElementId"
               WHERE l."TeletextElementId" = ?
               ORDER BY CAST(c."Number" AS REAL), c."Number""#,
        )
        .bind(element_id)
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                Ok(TeletextElementUsage {
                    channel_id: row.try_get("ChannelId").repository()?,
                    channel_number: row.try_get("Number").repository()?,
                    channel_name: row.try_get("Name").repository()?,
                    page_number: page_number(row.try_get("EffectivePage").repository()?)?,
                    enabled: row.try_get::<i64, _>("IsEnabled").repository()? != 0,
                })
            })
            .collect()
    }

    async fn list_channel_elements(
        &self,
        channel_id: EntityId,
    ) -> Result<Vec<ChannelTeletextElement>> {
        let rows = sqlx::query(
            r#"SELECT l."Id", l."ChannelId", l."TeletextElementId", l."PageNumber",
                      l."IsEnabled", l."InstanceSettings", e."Name",
                      COALESCE(l."PageNumber", e."PageNumber") AS "EffectivePage"
               FROM "ChannelTeletextElement" l
               JOIN "TeletextElement" e ON e."Id" = l."TeletextElementId"
               WHERE l."ChannelId" = ?
               ORDER BY "EffectivePage", l."Id""#,
        )
        .bind(channel_id)
        .fetch_all(&self.0)
        .await
        .repository()?;
        rows.iter()
            .map(|row| {
                Ok(ChannelTeletextElement {
                    instance: row
                        .try_get::<Option<String>, _>("InstanceSettings")
                        .repository()?
                        .map(|s| serde_json::from_str(&s))
                        .transpose()
                        .map_err(|_| decode_error("instance settings"))?,
                    id: row.try_get("Id").repository()?,
                    channel_id: row.try_get("ChannelId").repository()?,
                    element_id: row.try_get("TeletextElementId").repository()?,
                    element_name: row.try_get("Name").repository()?,
                    page_number: row
                        .try_get::<Option<i64>, _>("PageNumber")
                        .repository()?
                        .map(page_number)
                        .transpose()?,
                    effective_page_number: page_number(row.try_get("EffectivePage").repository()?)?,
                    enabled: row.try_get::<i64, _>("IsEnabled").repository()? != 0,
                })
            })
            .collect()
    }

    async fn save_channel_element(
        &self,
        channel_id: EntityId,
        element_id: EntityId,
        page_number: Option<u16>,
        enabled: bool,
    ) -> Result<EntityId> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        guard_direct_edit(&mut tx, channel_id, element_id, None, page_number, enabled).await?;
        let id = sqlx::query_scalar(
            r#"INSERT INTO "ChannelTeletextElement"
                   ("ChannelId", "TeletextElementId", "PageNumber", "IsEnabled")
               VALUES (?, ?, ?, ?)
               ON CONFLICT ("ChannelId", "TeletextElementId", "InstanceSlot")
               DO UPDATE SET "PageNumber" = excluded."PageNumber",
                             "IsEnabled" = excluded."IsEnabled", "IsGroupOwned" = 0
               RETURNING "Id""#,
        )
        .bind(channel_id)
        .bind(element_id)
        .bind(page_number.map(i64::from))
        .bind(i64::from(enabled))
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()?;
        Ok(id)
    }

    async fn update_channel_instance(
        &self,
        channel: EntityId,
        link: EntityId,
        element: EntityId,
        page: Option<u16>,
        enabled: bool,
    ) -> Result<bool> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        guard_direct_edit(&mut tx, channel, element, Some(link), page, enabled).await?;
        let result = sqlx::query(
            r#"UPDATE "ChannelTeletextElement" SET "PageNumber" = ?, "IsEnabled" = ?, "IsGroupOwned" = 0
            WHERE "Id" = ? AND "ChannelId" = ? AND "TeletextElementId" = ?"#,
        )
        .bind(page.map(i64::from))
        .bind(enabled)
        .bind(link)
        .bind(channel)
        .bind(element)
        .execute(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()?;
        Ok(result.rows_affected() == 1)
    }

    async fn atlas_state(
        &self,
        channel: EntityId,
    ) -> Result<Option<ersatzrs_domain::TeletextAtlasState>> {
        let row=sqlx::query(r#"SELECT a.*,d."Enabled" AS "StagedGuide" FROM "ChannelTeletextAtlas" a
            LEFT JOIN "TeletextAtlasBindingDraft" d ON d."ChannelId"=a."ChannelId" WHERE a."ChannelId"=?"#)
            .bind(channel).fetch_optional(&self.0).await.repository()?;
        row.map(|r| {
            Ok(ersatzrs_domain::TeletextAtlasState {
                revision: r.try_get("Revision").repository()?,
                guide_pages: r.try_get("GuidePages").repository()?,
                publication_key: r.try_get("PublicationKey").repository()?,
                generation: r.try_get("Generation").repository()?,
                staged_guide: r.try_get("StagedGuide").repository()?,
            })
        })
        .transpose()
    }

    async fn register_atlas_candidate(
        &self,
        channel: EntityId,
        revision: i64,
        key: &str,
        design: i64,
        design_revision: i64,
    ) -> Result<bool> {
        let result = sqlx::query(r#"INSERT INTO "TeletextAtlasCandidate"
            ("ChannelId","AtlasRevision","PublicationKey","DesignId","DesignRevision")
            SELECT "ChannelId","Revision",?,?,? FROM "ChannelTeletextAtlas" WHERE "ChannelId"=? AND "Revision"=?"#)
            .bind(key).bind(design).bind(design_revision).bind(channel).bind(revision)
            .execute(&self.0).await.repository()?;
        Ok(result.rows_affected() == 1)
    }

    async fn save_atlas(
        &self,
        channel: EntityId,
        expected: i64,
        guide_pages: &str,
        pages: &[ersatzrs_domain::TeletextAtlasElement],
        binding: Option<&ersatzrs_core::repositories::ChannelTeletextBindingSave>,
    ) -> Result<i64> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let revision = expected
            .checked_add(1)
            .ok_or_else(|| decode_error("revision"))?;
        let changed = if expected == 0 {
            sqlx::query(r#"INSERT INTO "ChannelTeletextAtlas" ("ChannelId","Revision","GuidePages") VALUES (?,1,?) ON CONFLICT DO NOTHING"#)
            .bind(channel).bind(guide_pages).execute(&mut *tx).await.repository()?
        } else {
            sqlx::query(r#"UPDATE "ChannelTeletextAtlas" SET "Revision"=?,"GuidePages"=?,"PublicationKey"=NULL WHERE "ChannelId"=? AND "Revision"=?"#)
            .bind(revision).bind(guide_pages).bind(channel).bind(expected).execute(&mut *tx).await.repository()?
        };
        if changed.rows_affected() != 1 {
            return Err(RepositoryError::Conflict("stale teletext edition".into()));
        }
        sqlx::query(r#"DELETE FROM "TeletextAtlasBindingDraft" WHERE "ChannelId"=?"#)
            .bind(channel)
            .execute(&mut *tx)
            .await
            .repository()?;
        if let Some(save) = binding {
            use ersatzrs_core::repositories::TeletextProfileMutation;
            if save.channel_id != channel {
                return Err(decode_error("foreign channel binding"));
            }
            // Validate using a nested savepoint on the already reserved writer.
            let mut trial = sqlx::Acquire::begin(&mut tx).await.repository()?;
            let next =
                super::teletext_profiles::save_binding_in_transaction(&mut trial, save).await?;
            trial.rollback().await.repository()?;
            let TeletextProfileMutation::Saved(next) = next else {
                return Err(RepositoryError::Conflict("teletext binding changed".into()));
            };
            sqlx::query(r#"INSERT INTO "TeletextAtlasBindingDraft" ("ChannelId","AddonId","ProfileId","Enabled","Revision","ExpectedRevision")
                VALUES (?,?,?,?,?,?)"#).bind(channel).bind(&save.addon_id).bind(next.profile_id)
                .bind(next.enabled).bind(next.revision).bind(save.expected_binding_revision.unwrap_or(0))
                .execute(&mut *tx).await.repository()?;
        }
        let slots = atlas_slots(&mut tx, channel, pages).await?;
        let targets = atlas_navigation_targets(guide_pages, pages)?;
        let mut keep = std::collections::BTreeSet::new();
        for (page, slot) in pages.iter().zip(slots) {
            let options = serde_json::to_string(&page.instance)
                .map_err(|_| decode_error("instance settings"))?;
            let id:i64=sqlx::query_scalar(r#"INSERT INTO "ChannelTeletextElement" ("ChannelId","TeletextElementId","PageNumber","IsEnabled","InstanceSlot","InstanceSettings")
                VALUES (?,?,?,1,?,?) ON CONFLICT ("ChannelId","TeletextElementId","InstanceSlot") DO UPDATE SET
                "PageNumber"=excluded."PageNumber","IsEnabled"=1,"InstanceSettings"=excluded."InstanceSettings",
                "IsGroupOwned"="IsGroupOwned" AND "PageNumber" IS excluded."PageNumber" AND ?
                RETURNING "Id""#)
                .bind(channel).bind(page.element_id).bind(i64::from(page.page)).bind(slot).bind(options)
                .bind(page.instance == ersatzrs_domain::TeletextElementInstance::default()
                    && !targets.contains(&page.page))
                .fetch_one(&mut *tx).await.repository()?;
            keep.insert(id);
        }
        let ids: Vec<i64> = sqlx::query_scalar(
            r#"SELECT "Id" FROM "ChannelTeletextElement" WHERE "ChannelId"=? AND "IsEnabled"=1"#,
        )
        .bind(channel)
        .fetch_all(&mut *tx)
        .await
        .repository()?;
        for id in ids.into_iter().filter(|id| !keep.contains(id)) {
            sqlx::query(r#"DELETE FROM "ChannelTeletextElement" WHERE "ChannelId"=? AND "Id"=?"#)
                .bind(channel)
                .bind(id)
                .execute(&mut *tx)
                .await
                .repository()?;
        }
        let actual = sqlx::query_scalar(
            r#"SELECT "Revision" FROM "ChannelTeletextAtlas" WHERE "ChannelId"=?"#,
        )
        .bind(channel)
        .fetch_one(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()?;
        Ok(actual)
    }

    async fn finish_atlas_off(
        &self,
        channel: EntityId,
        revision: i64,
        generation: Option<i64>,
        pending: Option<i64>,
    ) -> Result<bool> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        let matches: bool = sqlx::query_scalar(r#"SELECT EXISTS(SELECT 1 FROM "ChannelTeletextAtlas" WHERE "ChannelId"=?1 AND "Revision"=?2)
            AND (SELECT "GenerationId" FROM "TeletextAcceptedGenerationCurrent" WHERE "ChannelId"=?1) IS ?3
            AND (SELECT "RequestId" FROM "TeletextPublicationRequestCurrent" WHERE "ChannelId"=?1) IS ?4"#)
            .bind(channel).bind(revision).bind(generation).bind(pending).fetch_one(&mut *tx).await.repository()?;
        if !matches {
            return Ok(false);
        }
        let selection =
            super::teletext_profiles::channel_snapshot_in_transaction(&mut tx, channel).await?;
        if !matches!(selection,ersatzrs_core::repositories::TeletextProfileMutation::Saved(s) if s.bindings.is_empty())
            || !apply_atlas_binding(&mut tx, channel).await?
        {
            return Ok(false);
        }
        sqlx::query(r#"DELETE FROM "TeletextAcceptedGenerationCurrent" WHERE "ChannelId"=?"#)
            .bind(channel)
            .execute(&mut *tx)
            .await
            .repository()?;
        sqlx::query(r#"DELETE FROM "TeletextPublicationRequestCurrent" WHERE "ChannelId"=?"#)
            .bind(channel)
            .execute(&mut *tx)
            .await
            .repository()?;
        clear_group_publication(&mut tx, channel).await?;
        tx.commit().await.repository()?;
        Ok(true)
    }

    async fn remove_channel_element(
        &self,
        channel_id: EntityId,
        link_id: EntityId,
    ) -> Result<bool> {
        let mut tx = crate::db::begin_write(&self.0).await.repository()?;
        if sqlx::query_scalar::<_, bool>(
            r#"SELECT EXISTS (SELECT 1 FROM "ElementGroupTeletextLink"
                WHERE "ChannelTeletextElementId" = ? AND "ChannelId" = ?)"#,
        )
        .bind(link_id)
        .bind(channel_id)
        .fetch_one(&mut *tx)
        .await
        .repository()?
        {
            return Err(group_conflict());
        }
        let result = sqlx::query(
            r#"DELETE FROM "ChannelTeletextElement" WHERE "Id" = ? AND "ChannelId" = ?"#,
        )
        .bind(link_id)
        .bind(channel_id)
        .execute(&mut *tx)
        .await
        .repository()?;
        tx.commit().await.repository()?;
        Ok(result.rows_affected() == 1)
    }
}

/// Explicit navigation is a channel-owned use of the destination too.
/// Record this when the operator saves the layout so unlinking a group
/// keeps the destination without invalidating the published edition.
fn atlas_navigation_targets(
    guide_pages: &str,
    pages: &[ersatzrs_domain::TeletextAtlasElement],
) -> Result<std::collections::BTreeSet<u16>> {
    #[derive(serde::Deserialize)]
    struct GuidePage {
        #[serde(default)]
        links: std::collections::BTreeMap<String, Option<ersatzrs_domain::TeletextPageNumber>>,
    }

    let guides: Vec<GuidePage> = if guide_pages.is_empty() {
        Vec::new()
    } else {
        serde_json::from_str(guide_pages).map_err(|_| decode_error("guide navigation"))?
    };
    Ok(guides
        .iter()
        .flat_map(|p| p.links.values())
        .chain(pages.iter().flat_map(|p| p.instance.links.values()))
        .flatten()
        .filter_map(|p| ersatzrs_domain::parse_teletext_element_page_number(&p.get().to_string()))
        .collect())
}

/// Match by template and address first. Position alone can swap a loose
/// instance and a grouped one when Atlas sorts a newly inserted lower page.
async fn atlas_slots(
    conn: &mut sqlx::SqliteConnection,
    channel: i64,
    pages: &[ersatzrs_domain::TeletextAtlasElement],
) -> Result<Vec<i64>> {
    use std::collections::{BTreeMap, BTreeSet};

    let rows = sqlx::query(
        r#"SELECT l."TeletextElementId", l."InstanceSlot", l."IsEnabled",
                  COALESCE(l."PageNumber", e."PageNumber") AS "Page",
                  EXISTS (SELECT 1 FROM "ElementGroupTeletextLink"
                          WHERE "ChannelTeletextElementId" = l."Id") AS "Grouped"
           FROM "ChannelTeletextElement" l JOIN "TeletextElement" e ON e."Id" = l."TeletextElementId"
           WHERE l."ChannelId" = ? ORDER BY l."Id""#,
    )
    .bind(channel).fetch_all(conn).await.repository()?;
    let mut reserved = BTreeSet::new();
    let mut exact = BTreeMap::new();
    let mut unmatched = Vec::new();
    let mut enabled = BTreeMap::<i64, usize>::new();
    let requested: BTreeSet<_> = pages.iter().map(|p| (p.element_id, p.page)).collect();
    for row in rows {
        let element: i64 = row.try_get("TeletextElementId").repository()?;
        let page: u16 = row.try_get("Page").repository()?;
        let slot: i64 = row.try_get("InstanceSlot").repository()?;
        if !row.try_get::<bool, _>("IsEnabled").repository()? {
            reserved.insert((element, slot));
            continue;
        }
        *enabled.entry(element).or_default() += 1;
        if requested.contains(&(element, page)) {
            if exact.insert((element, page), slot).is_some() {
                return Err(RepositoryError::Conflict("duplicate Atlas page".into()));
            }
            reserved.insert((element, slot));
        } else if row.try_get::<bool, _>("Grouped").repository()? {
            unmatched.push((element, slot));
        }
    }
    // A single unambiguous renumbering is a channel edit. Do not silently
    // detach a group, or guess which of several instances was replaced.
    for (element, slot) in unmatched {
        let mut candidates = pages.iter().filter(|p| p.element_id == element);
        let Some(page) = candidates.next() else {
            return Err(group_conflict());
        };
        if enabled.get(&element) != Some(&1) || candidates.next().is_some() {
            return Err(group_conflict());
        }
        exact.insert((element, page.page), slot);
        reserved.insert((element, slot));
    }
    let mut next = BTreeMap::<i64, i64>::new();
    Ok(pages
        .iter()
        .map(|page| {
            if let Some(slot) = exact.get(&(page.element_id, page.page)) {
                return *slot;
            }
            let slot = next.entry(page.element_id).or_default();
            while reserved.contains(&(page.element_id, *slot)) {
                *slot += 1;
            }
            *slot += 1;
            *slot - 1
        })
        .collect())
}

/// Only reached inside the revision-fenced Atlas selection or explicit Off
/// transaction. Preview, failed publication and background refresh retain work.
pub(super) async fn clear_group_publication(
    conn: &mut sqlx::SqliteConnection,
    channel: i64,
) -> Result<()> {
    sqlx::query(r#"DELETE FROM "ElementGroupTeletextPending" WHERE "ChannelId" = ?"#)
        .bind(channel)
        .execute(conn)
        .await
        .repository()?;
    Ok(())
}

/// Apply the exact staged binding after the native selection and its generation
/// fences have passed, in the same `SQLite` write transaction as the pointer.
pub(super) async fn apply_atlas_binding(
    tx: &mut sqlx::Transaction<'_, crate::db::Db>,
    channel: i64,
) -> Result<bool> {
    let draft: Option<(String, i64, bool, i64, i64)> = sqlx::query_as(
        r#"SELECT "AddonId","ProfileId","Enabled","Revision","ExpectedRevision"
        FROM "TeletextAtlasBindingDraft" WHERE "ChannelId"=?"#,
    )
    .bind(channel)
    .fetch_optional(&mut **tx)
    .await
    .repository()?;
    let Some((addon, profile, enabled, revision, expected)) = draft else {
        return Ok(true);
    };
    let observed: Option<i64> = sqlx::query_scalar(
        r#"SELECT "Revision" FROM "ChannelTeletextBinding" WHERE "ChannelId"=? AND "AddonId"=?"#,
    )
    .bind(channel)
    .bind(&addon)
    .fetch_optional(&mut **tx)
    .await
    .repository()?;
    if observed.unwrap_or(0) != expected {
        return Ok(false);
    }
    sqlx::query(r#"INSERT INTO "ChannelTeletextBinding" ("ChannelId","AddonId","ProfileId","Enabled","Revision") VALUES (?,?,?,?,?)
        ON CONFLICT("ChannelId","AddonId") DO UPDATE SET "ProfileId"=excluded."ProfileId","Enabled"=excluded."Enabled","Revision"=excluded."Revision""#)
        .bind(channel).bind(addon).bind(profile).bind(enabled).bind(revision).execute(&mut **tx).await.repository()?;
    sqlx::query(r#"DELETE FROM "TeletextAtlasBindingDraft" WHERE "ChannelId"=?"#)
        .bind(channel)
        .execute(&mut **tx)
        .await
        .repository()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element_groups::SqliteElementGroupRepository;
    use ersatzrs_core::repositories::ElementGroupRepository as _;
    use ersatzrs_domain::{
        element_groups::{GroupChoice, GroupDraft},
        TeletextAtlasElement, TeletextElementInstance, TeletextInstanceSheet,
    };

    async fn test_pool() -> Pool<Db> {
        crate::db::init("sqlite::memory:")
            .await
            .expect("initialize database")
    }

    fn element(name: &str) -> TeletextElement {
        TeletextElement {
            id: 0,
            name: name.to_owned(),
            source_format: TeletextElementSourceFormat::Tti,
            source_file_name: "welcome.tti".to_owned(),
            document: b"PN,10000\r\nOL,1,HELLO\r\n".to_vec(),
            page_number: 0x100,
            subpage_count: 1,
            cycle_seconds: 10,
            bindings: vec![TeletextElementBinding {
                field: "NOW".to_owned(),
                subpage: 0,
                row: 4,
                column: 2,
                length: 10,
                source: TeletextElementBindingSource::Unset,
                static_text: String::new(),
            }],
            revision: 0,
            updated_at: String::new(),
        }
    }

    async fn seed_channel(pool: &Pool<Db>) -> EntityId {
        sqlx::query(
            r#"INSERT INTO "Resolution" ("Id", "Name", "Width", "Height")
               VALUES (1, '1920x1080', 1920, 1080)"#,
        )
        .execute(pool)
        .await
        .expect("resolution");
        sqlx::query(
            r#"INSERT INTO "FFmpegProfile" (
                   "Id", "AudioBitrate", "AudioBufferSize", "AudioChannels",
                   "AudioFormat", "AudioSampleRate", "BitDepth", "HardwareAcceleration",
                   "Name", "NormalizeLoudnessMode", "ResolutionId", "ScalingBehavior",
                   "ThreadCount", "VaapiDriver", "VideoBitrate", "VideoBufferSize",
                   "VideoFormat"
               ) VALUES (1, 192, 0, 2, 0, 48000, 8, 0, 'default', 0, 1, 0, 0, 0,
                         4000, 0, 0)"#,
        )
        .execute(pool)
        .await
        .expect("profile");
        sqlx::query_scalar(
            r#"INSERT INTO "Channel" (
                   "UniqueId", "Number", "SortNumber", "Name", "Group",
                   "FFmpegProfileId", "StreamingMode", "StreamSelectorMode", "SubtitleMode",
                   "MusicVideoCreditsMode", "SongVideoMode", "PlayoutSource", "PlayoutMode",
                   "TranscodeMode", "IdleBehavior", "IsEnabled", "ShowInEpg"
               ) VALUES ('00000000-0000-0000-0000-000000000001', '1', 1.0,
                         'Mijn Kanaal', 'ErsatzRS', 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1)
               RETURNING "Id""#,
        )
        .fetch_one(pool)
        .await
        .expect("channel")
    }

    #[tokio::test]
    async fn elements_round_trip_with_revision_and_unique_names() {
        let repository = SqliteTeletextElementRepository(test_pool().await);
        let id = repository.create(&element("Welkom")).await.expect("create");
        assert!(matches!(
            repository.create(&element("Welkom")).await,
            Err(RepositoryError::Conflict(_))
        ));
        let mut stored = repository.get(id).await.expect("get").expect("exists");
        assert_eq!(stored.revision, 1);
        assert_eq!(stored.bindings.len(), 1);
        stored.name = "Welkom 2".to_owned();
        assert_eq!(repository.update(&stored, 1).await.expect("update"), 2);
        assert!(matches!(
            repository.update(&stored, 1).await,
            Err(RepositoryError::Conflict(_))
        ));
        let summaries = repository.list_summaries().await.expect("list");
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].unset_binding_count, 1);
        assert!(repository.delete(id).await.expect("delete"));
        assert!(repository.get(id).await.expect("get").is_none());
    }

    #[tokio::test]
    async fn atlas_reuses_a_template_and_rejects_stale_edits_without_touching_disabled_links() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool);
        let element_id = repo.create(&element("Guide card")).await.unwrap();
        let disabled = repo
            .save_channel_element(channel, element_id, Some(0x150), false)
            .await
            .unwrap();
        let baseline = repo.atlas_state(channel).await.unwrap().unwrap().revision;
        let pages = [0x310, 0x420].map(|page| TeletextAtlasElement {
            page,
            element_id,
            instance: TeletextElementInstance {
                title: Some(format!("Card {page:X}")),
                ..Default::default()
            },
        });
        let updated = repo
            .save_atlas(channel, baseline, "[]", &pages, None)
            .await
            .unwrap();
        assert!(matches!(
            repo.save_atlas(channel, baseline, "[]", &[], None).await,
            Err(RepositoryError::Conflict(_))
        ));
        let links = repo.list_channel_elements(channel).await.unwrap();
        assert_eq!(links.len(), 3);
        assert_eq!(links[0].id, disabled);
        assert!(!links[0].enabled);
        assert_eq!(
            links[2].instance.as_ref().unwrap().title.as_deref(),
            Some("Card 420")
        );
        assert!(updated > baseline);
        assert!(repo
            .update_channel_instance(channel, links[2].id, element_id, Some(0x411), true)
            .await
            .unwrap());
        assert!(!repo
            .register_atlas_candidate(channel, updated, "old", 4, 1)
            .await
            .unwrap());
        let links = repo.list_channel_elements(channel).await.unwrap();
        assert_eq!(links[1].effective_page_number, 0x310);
        assert_eq!(links[2].effective_page_number, 0x411);
    }

    fn group_draft(name: &str, channel: i64, element: i64) -> GroupDraft {
        GroupDraft {
            name: name.into(),
            teletext: vec![element],
            channels: vec![channel],
            ..Default::default()
        }
    }

    async fn save_group(groups: &SqliteElementGroupRepository, draft: &GroupDraft) {
        let review = groups.review(draft).await.unwrap();
        assert!(review.ready);
        groups.save(draft, &review.token).await.unwrap();
    }

    async fn detach(groups: &SqliteElementGroupRepository, name: &str) {
        let mut group = groups
            .catalog()
            .await
            .unwrap()
            .groups
            .into_iter()
            .find(|group| group.name == name)
            .unwrap();
        group.channels.clear();
        save_group(groups, &group).await;
    }

    #[tokio::test]
    async fn element_groups_share_remapped_pages_and_revert_without_touching_disabled_slots() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool);
        let page = repo.create(&element("Index")).await.unwrap();
        repo.save_channel_element(channel, page, Some(0x150), false)
            .await
            .unwrap();
        let disabled = repo.list_channel_elements(channel).await.unwrap();
        let layout = r#"[{"page":100,"source":"1"}]"#;
        let revision = repo.atlas_state(channel).await.unwrap().unwrap().revision;
        repo.save_atlas(channel, revision, layout, &[], None)
            .await
            .unwrap();
        let mut first = group_draft("First", channel, page);
        let review = groups.review(&first).await.unwrap();
        assert!(!review.ready);
        assert_eq!(review.conflicts[0].page, 0x100);
        let number = review.conflicts[0].proposal;
        assert_ne!(number, 0x100);
        first.choices.push(GroupChoice {
            channel_id: channel,
            element_id: page,
            page: Some(number),
        });
        save_group(&groups, &first).await;
        let atlas = repo.atlas_state(channel).await.unwrap().unwrap();
        assert_eq!(atlas.guide_pages, layout);
        assert!(atlas.generation.is_none());
        let mut second = group_draft("Second", channel, page);
        let review = groups.review(&second).await.unwrap();
        assert!(!review.ready);
        assert!(review.conflicts[0].reuse);
        assert_eq!(review.conflicts[0].proposal, number);
        second.choices = first.choices;
        save_group(&groups, &second).await;
        detach(&groups, "First").await;
        assert_eq!(repo.atlas_state(channel).await.unwrap(), Some(atlas));
        assert_eq!(repo.list_channel_elements(channel).await.unwrap().len(), 2);
        assert!(groups.catalog().await.unwrap().channels[0].pending);
        detach(&groups, "Second").await;
        assert_eq!(repo.list_channel_elements(channel).await.unwrap(), disabled);
        assert!(!groups.catalog().await.unwrap().channels[0].pending);
    }

    #[tokio::test]
    async fn element_groups_keep_slot_identity_on_atlas_sort_and_retain_manual_settings() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool);
        let mut template = element("Rotation");
        template.subpage_count = 2;
        template.page_number = 0x220;
        let id = repo.create(&template).await.unwrap();
        save_group(&groups, &group_draft("Station", channel, id)).await;
        let link = repo.list_channel_elements(channel).await.unwrap()[0].id;
        let atlas = repo.atlas_state(channel).await.unwrap().unwrap();
        assert!(repo.delete(id).await.is_err());
        assert!(repo.remove_channel_element(channel, link).await.is_err());
        assert!(repo
            .update_channel_instance(channel, link, id, None, false)
            .await
            .is_err());
        assert!(repo
            .save_channel_element(channel, id, None, false)
            .await
            .is_err());
        assert!(repo
            .save_atlas(channel, atlas.revision, "[]", &[], None)
            .await
            .is_err());
        assert_eq!(
            repo.atlas_state(channel).await.unwrap(),
            Some(atlas.clone())
        );
        let pages = [0x110, 0x220].map(|page| TeletextAtlasElement {
            page,
            element_id: id,
            instance: TeletextElementInstance {
                interval: Some(5),
                title: Some(format!("Title {page:X}")),
                subpages: vec![TeletextInstanceSheet {
                    part: 2,
                    ..Default::default()
                }],
                ..Default::default()
            },
        });
        repo.save_atlas(channel, atlas.revision, "[]", &pages, None)
            .await
            .unwrap();
        let links = repo.list_channel_elements(channel).await.unwrap();
        assert_eq!(links[1].id, link);
        assert_eq!(links[1].instance.as_ref(), Some(&pages[1].instance));
        assert!(groups.catalog().await.unwrap().channels[0].pending);
        detach(&groups, "Station").await;
        assert_eq!(repo.list_channel_elements(channel).await.unwrap(), links);
    }

    #[tokio::test]
    async fn element_groups_retain_targets_of_manual_and_guide_navigation_on_detach() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool);
        let mut pages = Vec::new();
        for page in [0x150, 0x220, 0x221, 0x222] {
            let mut item = element(&format!("Card {page:X}"));
            item.page_number = page;
            pages.push(TeletextAtlasElement {
                page,
                element_id: repo.create(&item).await.unwrap(),
                instance: TeletextElementInstance::default(),
            });
        }
        let mut draft = group_draft("Station", channel, pages[1].element_id);
        draft
            .teletext
            .extend([pages[2].element_id, pages[3].element_id]);
        save_group(&groups, &draft).await;
        let revision = repo.atlas_state(channel).await.unwrap().unwrap().revision;
        pages[0].instance.links.insert(
            "red".to_owned(),
            Some(ersatzrs_domain::TeletextPageNumber::new(220).unwrap()),
        );
        let layout = r#"[{"page":100,"links":{"green":221,"blue":null}}]"#;
        repo.save_atlas(channel, revision, layout, &pages, None)
            .await
            .unwrap();
        let mut unlink = groups.catalog().await.unwrap().groups.remove(0);
        unlink.channels.clear();
        let review = groups.review(&unlink).await.unwrap();
        assert_eq!(
            review.impacts[0]
                .retained_pages
                .iter()
                .filter_map(|p| p.page)
                .collect::<Vec<_>>(),
            [0x220, 0x221]
        );
        groups.save(&unlink, &review.token).await.unwrap();
        let links = repo.list_channel_elements(channel).await.unwrap();
        assert_eq!(
            links
                .iter()
                .map(|l| l.effective_page_number)
                .collect::<Vec<_>>(),
            [0x150, 0x220, 0x221]
        );
        assert_eq!(links[0].instance.as_ref(), Some(&pages[0].instance));
        assert_eq!(
            repo.atlas_state(channel)
                .await
                .unwrap()
                .unwrap()
                .guide_pages,
            layout
        );
    }

    #[tokio::test]
    async fn element_groups_undo_only_an_unchanged_unpublished_draft() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool.clone());
        let id = repo.create(&element("Card")).await.unwrap();
        save_group(&groups, &group_draft("Station", channel, id)).await;
        clear_group_publication(&mut pool.acquire().await.unwrap(), channel)
            .await
            .unwrap();

        for changed in [false, true] {
            detach(&groups, "Station").await;
            if changed {
                let mut item = repo.get(id).await.unwrap().unwrap();
                item.document = b"PN,10000\r\nOL,1,REVISED\r\n".to_vec();
                repo.update(&item, item.revision).await.unwrap();
            }
            let mut relink = groups.catalog().await.unwrap().groups.remove(0);
            relink.channels.push(channel);
            let review = groups.review(&relink).await.unwrap();
            assert_eq!(review.impacts[0].pending, changed);
            groups.save(&relink, &review.token).await.unwrap();
            assert_eq!(groups.catalog().await.unwrap().channels[0].pending, changed);
        }
    }

    #[tokio::test]
    async fn element_groups_reject_colliding_library_edits_and_still_detach() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool);
        let first = repo.create(&element("Index")).await.unwrap();
        let mut item = element("Second");
        item.page_number = 0x101;
        let second = repo.create(&item).await.unwrap();
        item.page_number = 0x102;
        item.name = "Loose".to_owned();
        let loose = repo.create(&item).await.unwrap();
        repo.save_channel_element(channel, loose, None, true)
            .await
            .unwrap();
        let mut draft = group_draft("Station", channel, first);
        draft.teletext.push(second);
        save_group(&groups, &draft).await;
        let atlas = repo.atlas_state(channel).await.unwrap();
        for id in [second, loose] {
            let stored = repo.get(id).await.unwrap().unwrap();
            let mut change = stored.clone();
            change.page_number = 0x100;
            assert!(matches!(
                repo.update(&change, change.revision).await,
                Err(RepositoryError::Conflict(_))
            ));
            assert_eq!(repo.get(id).await.unwrap(), Some(stored));
            assert_eq!(repo.atlas_state(channel).await.unwrap(), atlas);
        }
        detach(&groups, "Station").await;
        let links = repo.list_channel_elements(channel).await.unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].element_id, loose);
    }

    #[tokio::test]
    async fn element_groups_off_clears_work_only_for_the_reviewed_revision() {
        let pool = test_pool().await;
        let channel = seed_channel(&pool).await;
        let repo = SqliteTeletextElementRepository(pool.clone());
        let groups = SqliteElementGroupRepository(pool.clone());
        let revision = repo.save_atlas(channel, 0, "[]", &[], None).await.unwrap();
        sqlx::query(r#"INSERT INTO "ElementGroupTeletextPending" ("ChannelId", "BeforePages") VALUES (?, '[[1,256,1]]')"#)
            .bind(channel).execute(&pool).await.unwrap();
        assert!(!repo
            .finish_atlas_off(channel, revision - 1, None, None)
            .await
            .unwrap());
        assert!(groups.catalog().await.unwrap().channels[0].pending);
        assert!(repo
            .finish_atlas_off(channel, revision, None, None)
            .await
            .unwrap());
        assert!(!groups.catalog().await.unwrap().channels[0].pending);
    }

    #[tokio::test]
    async fn channel_links_upsert_report_usage_and_cascade() {
        let pool = test_pool().await;
        let channel_id = seed_channel(&pool).await;
        let repository = SqliteTeletextElementRepository(pool);
        let id = repository.create(&element("Welkom")).await.expect("create");
        let link = repository
            .save_channel_element(channel_id, id, None, true)
            .await
            .expect("link");
        let again = repository
            .save_channel_element(channel_id, id, Some(0x150), true)
            .await
            .expect("relink");
        assert_eq!(link, again);
        let links = repository
            .list_channel_elements(channel_id)
            .await
            .expect("links");
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].effective_page_number, 0x150);
        let usage = repository.usage(id).await.expect("usage");
        assert_eq!(usage[0].channel_name, "Mijn Kanaal");
        assert_eq!(
            repository.list_summaries().await.expect("list")[0].channel_count,
            1
        );
        assert!(repository.delete(id).await.expect("delete"));
        assert!(repository
            .list_channel_elements(channel_id)
            .await
            .expect("links")
            .is_empty());
    }
}
