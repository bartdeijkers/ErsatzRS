//! Materialize one distinct remote stream per provider ID. Repeated feed
//! positions remain independent and reference that same stream at delivery.
use super::{Action, Error, Job, PlaylistEntry, Result};
use crate::addon_media_storage::ensure_list_library;
use crate::repositories::SqliteAddonMediaListRepository;
use ersatzrs_core::addon_media_list::EnumeratedAddonMediaListItem;
use ersatzrs_core::repositories::{AddonMediaListNfoMetadata, AddonMediaListNfoPerson};
use ersatzrs_domain::{AddonMediaListItemKind, RemoteStreamLiveness};
use sqlx::Row as _;

pub(super) fn projected(entry: PlaylistEntry, rank: i32) -> EnumeratedAddonMediaListItem {
    let title = entry.title;
    let metadata = AddonMediaListNfoMetadata {
        title: title.clone(),
        original_title: entry.original_title,
        sort_title: entry.sort_title,
        outline: entry.outline,
        plot: entry.plot,
        tagline: entry.tagline,
        show_title: entry.show_title,
        season: entry.season,
        episode: entry.episode,
        year: entry.year,
        release_date: entry.release_date,
        content_ratings: entry.content_rating.into_iter().collect(),
        genres: entry.genres,
        tags: entry.tags,
        people: entry
            .people
            .into_iter()
            .map(|person| AddonMediaListNfoPerson {
                name: person.name,
                role: Some(person.role),
                order: None,
                thumb: None,
            })
            .collect(),
        producers: entry.producers,
        original_broadcasters: entry.original_broadcasters,
        broadcasters: entry.broadcasters,
        collection: entry.collection,
        artwork_urls: entry
            .thumbnail_url
            .into_iter()
            .chain(entry.additional_image_urls.iter().cloned())
            .collect(),
        guids: entry.guids.clone(),
        ..Default::default()
    };
    EnumeratedAddonMediaListItem {
        provider_id: entry.provider_id.unwrap_or(entry.id),
        rank,
        display_title: title.clone(),
        title,
        year: entry.year,
        season: entry.season,
        episode: entry.episode,
        kind: AddonMediaListItemKind::RemoteStream,
        guids: entry.guids,
        source_url: Some(entry.url),
        availability: ersatzrs_domain::AddonMediaListItemAvailability::Available,
        availability_reason: None,
        availability_reason_code: None,
        content_kind: crate::addon_media_list::domain_content_kind(entry.content_kind),
        collection_role: ersatzrs_domain::AddonMediaListItemRole::Auto,
        duration_seconds: entry.duration_seconds,
        liveness: RemoteStreamLiveness::Finite,
        parent_provider_id: entry.parent_provider_id,
        fragment_start_seconds: entry.fragment_start_seconds,
        fragment_end_seconds: entry.fragment_end_seconds,
        additional_image_urls: entry.additional_image_urls,
        metadata,
    }
}

impl Job {
    async fn stage_list(&self, addon: &str) -> Result<()> {
        let mut tx = self.fenced().await?;
        let name: String = sqlx::query_scalar(r#"SELECT "Name" FROM "Channel" WHERE "Id"=?"#)
            .bind(self.channel)
            .fetch_one(&mut *tx)
            .await?;
        // A managed manifest requires an HTTPS identity. This non-routable
        // marker always selects the local publication, including later scans.
        let key = uuid::Uuid::new_v4();
        let source = format!("https://channel-package.invalid/{key}");
        let metadata = serde_json::to_string(&AddonMediaListNfoMetadata {
            title: name.clone(),
            ..Default::default()
        })
        .map_err(|_| Error::Storage)?;
        let list: i64 = sqlx::query_scalar(
            r#"INSERT INTO "AddonMediaList"
            ("AddonId","ProviderId","SourceUrl","Name","ProviderMetadataJson",
             "ReviewState","DraftRevision","DetailImportPolicy","RefreshPublicationPolicy",
             "PresentationKind","RequestedPresentationKind")
            VALUES (?,?,?,?,?,1,1,1,0,0,0) RETURNING "Id""#,
        )
        .bind(addon)
        .bind(format!("channel-package:{key}"))
        .bind(&source)
        .bind(&name)
        .bind(metadata)
        .fetch_one(&mut *tx)
        .await?;
        SqliteAddonMediaListRepository::initialize_option_defaults_in_tx(&mut tx, list).await?;
        let rows = sqlx::query(
            r#"SELECT MIN("Position") AS "Rank","EntryJson"
            FROM "ChannelPackageProgramme" p WHERE "ChannelId"=? AND "AddonId"=?
              AND "Issue" IS NULL AND NOT EXISTS (
                SELECT 1 FROM "ChannelPackageSource" s WHERE s."ChannelId"=p."ChannelId"
                AND s."AddonId"=p."AddonId" AND s."ProviderId"=p."ProviderId")
              GROUP BY "ProviderId" ORDER BY "Rank""#,
        )
        .bind(self.channel)
        .bind(addon)
        .fetch_all(&mut *tx)
        .await?;
        let count = i64::try_from(rows.len()).map_err(|_| Error::Storage)?;
        for row in rows {
            let json: &str = row.try_get("EntryJson")?;
            let item = projected(
                serde_json::from_str(json).map_err(|_| Error::Storage)?,
                row.try_get("Rank")?,
            );
            let id = crate::addon_media_list_sync::insert_item(&mut tx, list, &item, None).await?;
            crate::addon_media_list_sync::insert_item_guids(&mut tx, id, &item.guids).await?;
        }
        let revision: i32 = sqlx::query_scalar(
            r#"UPDATE "AddonMediaList" SET "ItemCount"=? WHERE "Id"=? RETURNING "DraftRevision""#,
        )
        .bind(count)
        .bind(list)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(r#"INSERT INTO "ChannelPackageList" ("ChannelId","AddonId","AddonMediaListId","DraftRevision") VALUES (?,?,?,?)"#)
            .bind(self.channel).bind(addon).bind(list).bind(revision).execute(&mut *tx).await?;
        self.finish(tx, "publish", 0, None).await
    }

    pub(super) async fn publication(&self) -> Result<Action> {
        let next:Option<String>=sqlx::query_scalar(r#"SELECT p."AddonId" FROM "ChannelPackageProgramme" p
            WHERE p."ChannelId"=? AND p."Issue" IS NULL AND NOT EXISTS (
                SELECT 1 FROM "ChannelPackageList" c WHERE c."ChannelId"=p."ChannelId" AND c."AddonId"=p."AddonId")
            AND NOT EXISTS (SELECT 1 FROM "ChannelPackageSource" s WHERE s."ChannelId"=p."ChannelId"
                AND s."AddonId"=p."AddonId" AND s."ProviderId"=p."ProviderId")
            ORDER BY p."Position" LIMIT 1"#).bind(self.channel).fetch_optional(&self.pool).await?;
        if let Some(addon) = next {
            self.stage_list(&addon).await?;
            return Ok(Action::Done);
        }
        let pending=sqlx::query(r#"SELECT c."AddonId", c."DraftRevision", l."Id", l."Name", l."SourceUrl",
              l."DraftRevision" AS "Current", l."PublishedRevision", l."ReviewState", m."LibraryId",
              (SELECT o."State" FROM "AddonMediaListPublicationJob" j
               JOIN "ManagedLibraryOperation" o ON o."Id"=j."OperationId"
               WHERE j."AddonMediaListId"=l."Id" ORDER BY j."OperationId" DESC LIMIT 1) AS "Operation"
            FROM "ChannelPackageList" c
            LEFT JOIN "AddonMediaList" l ON l."Id"=c."AddonMediaListId" AND c."AddonId"=l."AddonId"
            LEFT JOIN "AddonMediaListLibrary" m ON m."AddonMediaListId"=l."Id"
            WHERE c."ChannelId"=? AND c."Issue" IS NULL AND
                (l."Id" IS NULL OR l."PublishedRevision"<>1 OR l."ReviewState"<>2
                OR l."PublicationJournalJson" IS NOT NULL OR l."DraftRevision"<>c."DraftRevision")
            ORDER BY c."AddonId" LIMIT 1"#)
            .bind(self.channel).fetch_optional(&self.pool).await?;
        let Some(row) = pending else {
            self.finish(self.fenced().await?, "build", 0, None).await?;
            return Ok(Action::Done);
        };
        let addon: &str = row.try_get("AddonId")?;
        let Some(list_id) = row.try_get::<Option<i64>, _>("Id")? else {
            self.skip(addon).await?;
            return Ok(Action::Done);
        };
        let revision: i32 = row.try_get("DraftRevision")?;
        if let Some(0..=2) = row.try_get::<Option<i32>, _>("Operation")? {
            self.wait().await?;
            return Ok(Action::Done);
        }
        if row.try_get::<i32, _>("Current")? != revision
            || row.try_get::<i32, _>("PublishedRevision")? != 0
            || row.try_get::<Option<i32>, _>("Operation")?.is_some()
        {
            self.skip(addon).await?;
            return Ok(Action::Done);
        }
        if row.try_get::<Option<i64>, _>("LibraryId")?.is_none() {
            let source: &str = row.try_get("SourceUrl")?;
            if ensure_list_library(
                &self.pool,
                list_id,
                addon,
                row.try_get("Name")?,
                source,
                "",
                None,
            )
            .await
            .is_err()
            {
                self.skip(addon).await?;
                return Ok(Action::Done);
            }
        }
        Ok(Action::Publish { list_id, revision })
    }

    async fn skip(&self, addon: &str) -> Result<()> {
        let mut tx = self.fenced().await?;
        sqlx::query(
            r#"UPDATE "ChannelPackageList" SET "Issue"='publication'
            WHERE "ChannelId"=? AND "AddonId"=?"#,
        )
        .bind(self.channel)
        .bind(addon)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            r#"UPDATE "ChannelPackageProgramme" AS p SET "Issue"='publication'
            WHERE p."ChannelId"=? AND p."AddonId"=? AND p."Issue" IS NULL
            AND NOT EXISTS (SELECT 1 FROM "ChannelPackageSource" s
                WHERE s."ChannelId"=p."ChannelId" AND s."AddonId"=p."AddonId"
                AND s."ProviderId"=p."ProviderId")"#,
        )
        .bind(self.channel)
        .bind(addon)
        .execute(&mut *tx)
        .await?;
        self.finish(tx, "publish", 0, None).await
    }

    /// # Errors
    /// Rejects superseded work or a list outside this package.
    pub async fn publication_failed(&self, list_id: i64) -> Result<()> {
        if self.phase == "build" {
            return self.fail("publication").await;
        }
        let addon: String = sqlx::query_scalar(
            r#"SELECT "AddonId" FROM "ChannelPackageList"
            WHERE "ChannelId"=? AND "AddonMediaListId"=?"#,
        )
        .bind(self.channel)
        .bind(list_id)
        .fetch_one(&self.pool)
        .await?;
        self.skip(&addon).await
    }
}
