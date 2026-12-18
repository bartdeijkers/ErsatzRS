//! A changed provider record goes through the same revisioned publication
//! and scan as a list edit. Never rewrite a live `RemoteStream` directly.
use super::{super::projection::projected, Action, Error, Job, Result};
use crate::repositories::{addon_media_list::mark_list_ready_tx, common::encode_enum};
use sqlx::{Row as _, Sqlite, Transaction};

type Write<'a> = Transaction<'a, Sqlite>;

impl Job {
    // Poll before looking up playable rows. A journal temporarily hides a
    // publishing list from ordered(). A restart must resume that operation.
    pub(super) async fn resume_publication(&self, tx: &mut Write<'_>) -> Result<Option<Action>> {
        let row = sqlx::query(
            r#"SELECT u."AddonMediaListId",u."DraftRevision",u."TargetRevision",
                  l."DraftRevision" AS "Current",l."PublishedRevision",l."ReviewState",
                  l."PublicationJournalJson" IS NOT NULL AS "Busy",
                  (SELECT o."State" FROM "AddonMediaListPublicationJob" j
                   JOIN "ManagedLibraryOperation" o ON o."Id"=j."OperationId"
                   WHERE j."AddonMediaListId"=l."Id" AND j."SavedRevision"=u."DraftRevision"
                   ORDER BY j."Id" DESC LIMIT 1) AS "Operation"
               FROM "ChannelPackageRepublication" u LEFT JOIN "AddonMediaList" l
                 ON l."Id"=u."AddonMediaListId" WHERE u."ChannelId"=?"#,
        )
        .bind(self.channel)
        .fetch_optional(&mut **tx)
        .await?;
        let Some(row) = row else { return Ok(None) };
        let list_id: i64 = row.try_get("AddonMediaListId")?;
        let revision: i32 = row.try_get("DraftRevision")?;
        if row.try_get::<Option<i32>, _>("Current")? != Some(revision) {
            return Err(Error::Publication);
        }
        let operation: Option<i32> = row.try_get("Operation")?;
        if matches!(operation, Some(0..=2)) {
            return Ok(Some(Action::Done));
        }
        let state: i32 = row.try_get("ReviewState")?;
        let published: i32 = row.try_get("PublishedRevision")?;
        let target: i32 = row.try_get("TargetRevision")?;
        if row.try_get::<bool, _>("Busy")? {
            return Err(Error::Publication);
        }
        if operation.is_none() && state == 1 && published.checked_add(1) == Some(target) {
            return Ok(Some(Action::Publish { list_id, revision }));
        }
        if state != 2 || published != target {
            return Err(Error::Publication);
        }
        sqlx::query(
            r#"UPDATE "ChannelPackageSource" AS s SET "EntryJson"=p."EntryJson"
               FROM (SELECT "AddonId","ProviderId",MIN("Position"),"EntryJson"
                     FROM "ChannelPackageProgramme" WHERE "ChannelId"=? AND "Issue" IS NULL
                     GROUP BY "AddonId","ProviderId") p
               WHERE s."ChannelId"=? AND s."AddonMediaListId"=?
                 AND s."AddonId"=p."AddonId" AND s."ProviderId"=p."ProviderId""#,
        )
        .bind(self.channel)
        .bind(self.channel)
        .bind(list_id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(r#"DELETE FROM "ChannelPackageRepublication" WHERE "ChannelId"=?"#)
            .bind(self.channel)
            .execute(&mut **tx)
            .await?;
        Ok(None)
    }

    pub(super) async fn stage_changes(&self, tx: &mut Write<'_>) -> Result<bool> {
        // The first playable occurrence owns the shared projection, exactly
        // as in stage_list. Position itself is not part of provider identity.
        let rows = sqlx::query(
            r#"WITH candidate AS (
                SELECT "AddonId","ProviderId",MIN("Position") AS "Rank","EntryJson"
                FROM "ChannelPackageProgramme" WHERE "ChannelId"=? AND "Issue" IS NULL
                GROUP BY "AddonId","ProviderId"
            ), changed AS (
                SELECT s."AddonMediaListId" AS "ListId",p.* FROM candidate p
                JOIN "ChannelPackageSource" s ON s."ChannelId"=? AND s."AddonId"=p."AddonId"
                 AND s."ProviderId"=p."ProviderId"
                WHERE p."EntryJson" IS NOT NULL AND p."EntryJson" IS NOT s."EntryJson"
            )
            SELECT c."ListId",c."EntryJson",c."Rank",i."Id" FROM changed c
            JOIN "AddonMediaListItem" i ON i."AddonMediaListId"=c."ListId"
              AND i."ProviderId"=c."ProviderId" AND i."Published"=1
            WHERE c."ListId"=(SELECT MIN("ListId") FROM changed)"#,
        )
        .bind(self.channel)
        .bind(self.channel)
        .fetch_all(&mut **tx)
        .await?;
        let Some(first) = rows.first() else {
            return Ok(false);
        };
        let list: i64 = first.try_get("ListId")?;
        // Never publish an operator's unreviewed draft on a package refresh.
        let ready: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "AddonMediaList" WHERE "Id"=?
                 AND "ReviewState"=2 AND "PublicationJournalJson" IS NULL
                 AND "SourceUrl" GLOB 'https://channel-package.invalid/*')"#,
        )
        .bind(list)
        .fetch_one(&mut **tx)
        .await?;
        if !ready {
            return Err(Error::Publication);
        }
        mark_list_ready_tx(tx, list).await?;
        update_provider_fields(tx, rows).await?;
        sqlx::query(r#"INSERT INTO "ChannelPackageRepublication"
            ("ChannelId","AddonMediaListId","DraftRevision","TargetRevision")
            SELECT ?,"Id","DraftRevision","PublishedRevision"+1 FROM "AddonMediaList" WHERE "Id"=?"#)
            .bind(self.channel).bind(list).execute(&mut **tx).await?;
        Ok(true)
    }
    // Only undo the unpublished draft we wrote. An intervening editor
    // revision or a live managed journal always wins. A legacy binding
    // without an earlier provider checkpoint requires manual review.
    pub(in crate::channel_package::programming) async fn discard_draft(
        &self,
        tx: &mut Write<'_>,
    ) -> Result<()> {
        let list:Option<i64>=sqlx::query_scalar(
            r#"UPDATE "AddonMediaList" AS l
               SET "ReviewState"=2,"DraftRevision"="DraftRevision"+1
               WHERE "ReviewState"=1 AND "PublicationJournalJson" IS NULL
                 AND "Id"=(SELECT u."AddonMediaListId" FROM "ChannelPackageRepublication" u
                    WHERE u."ChannelId"=?1 AND u."DraftRevision"=l."DraftRevision"
                      AND u."TargetRevision"=l."PublishedRevision"+1)
                 AND NOT EXISTS (SELECT 1 FROM "ChannelPackageSource" s
                      WHERE s."ChannelId"=?1 AND s."AddonMediaListId"=l."Id" AND s."EntryJson" IS NULL)
               RETURNING "Id""#,
        ).bind(self.channel).fetch_optional(&mut **tx).await?;
        if let Some(list) = list {
            let rows = sqlx::query(
                r#"SELECT i."Id",i."Rank",s."EntryJson" FROM "ChannelPackageSource" s
                   JOIN "AddonMediaListItem" i ON i."AddonMediaListId"=s."AddonMediaListId"
                     AND i."ProviderId"=s."ProviderId"
                   WHERE s."ChannelId"=? AND s."AddonMediaListId"=?
                     AND EXISTS (SELECT 1 FROM "ChannelPackageProgramme" p
                        WHERE p."ChannelId"=s."ChannelId" AND p."AddonId"=s."AddonId"
                          AND p."ProviderId"=s."ProviderId" AND p."Issue" IS NULL
                          AND p."EntryJson" IS NOT s."EntryJson")"#,
            )
            .bind(self.channel)
            .bind(list)
            .fetch_all(&mut **tx)
            .await?;
            update_provider_fields(tx, rows).await?;
        }
        sqlx::query(r#"DELETE FROM "ChannelPackageRepublication" WHERE "ChannelId"=?"#)
            .bind(self.channel)
            .execute(&mut **tx)
            .await?;
        Ok(())
    }
}

async fn update_provider_fields(
    tx: &mut Write<'_>,
    rows: Vec<sqlx::sqlite::SqliteRow>,
) -> Result<()> {
    for row in rows {
        let item = projected(
            serde_json::from_str(row.try_get("EntryJson")?).map_err(|_| Error::Storage)?,
            row.try_get("Rank")?,
        );
        let id: i64 = row.try_get("Id")?;
        let metadata = serde_json::to_string(&item.metadata).map_err(|_| Error::Storage)?;
        let images = (!item.additional_image_urls.is_empty())
            .then(|| serde_json::to_string(&item.additional_image_urls))
            .transpose()
            .map_err(|_| Error::Storage)?;
        // Preserve row identity, user metadata, replacements, options,
        // selection and liveness overrides. Only provider fields change.
        sqlx::query(
            r#"UPDATE "AddonMediaListItem" SET "SourceUrl"=?,"Title"=?,
                "DisplayTitle"=?,"Year"=?,"Season"=?,"Episode"=?,"DurationSeconds"=?,
                "ContentKind"=?,"AdditionalImageUrls"=?,"ProviderMetadataJson"=?,
                "FragmentStartSeconds"=?,"FragmentEndSeconds"=?
                WHERE "Id"=?"#,
        )
        .bind(item.source_url)
        .bind(item.title)
        .bind(item.display_title)
        .bind(item.year)
        .bind(item.season)
        .bind(item.episode)
        .bind(seconds(item.duration_seconds)?)
        .bind(encode_enum(item.content_kind))
        .bind(images)
        .bind(metadata)
        .bind(seconds(item.fragment_start_seconds)?)
        .bind(seconds(item.fragment_end_seconds)?)
        .bind(id)
        .execute(&mut **tx)
        .await?;
        sqlx::query(r#"DELETE FROM "AddonMediaListItemGuid" WHERE "AddonMediaListItemId"=?"#)
            .bind(id)
            .execute(&mut **tx)
            .await?;
        crate::addon_media_list_sync::insert_item_guids(tx, id, &item.guids).await?;
    }
    Ok(())
}

fn seconds(value: Option<u64>) -> Result<Option<i64>> {
    value
        .map(i64::try_from)
        .transpose()
        .map_err(|_| Error::Publication)
}
