//! A feed position, a publisher item ID and a provider identity are distinct.
//! Never match a retained source by title, URL or the global media catalogue.
use super::{Action, Error, Job, Result};
use crate::channel_package::playout;
use sqlx::SqliteConnection;

mod republish;

impl Job {
    // Bind only new publications, using the same library-local lookup as
    // initial import. Old bindings are deliberately immutable on refresh.
    async fn remember_sources(&self, conn: &mut SqliteConnection) -> Result<()> {
        sqlx::query(
            r#"INSERT INTO "ChannelPackageSource"
                  ("ChannelId","AddonId","ProviderId","AddonMediaListId","MediaItemId","EntryJson")
               SELECT c."ChannelId",c."AddonId",i."ProviderId",l."Id",MIN(r."Id"),
                 (SELECT p."EntryJson" FROM "ChannelPackageProgramme" p
                  WHERE p."ChannelId"=c."ChannelId" AND p."AddonId"=c."AddonId"
                    AND p."ProviderId"=i."ProviderId" AND p."Issue" IS NULL
                  ORDER BY p."Position" LIMIT 1)
               FROM "ChannelPackageList" c
               JOIN "AddonMediaList" l ON l."Id"=c."AddonMediaListId" AND l."AddonId"=c."AddonId"
                 AND l."PublishedRevision"=1 AND l."ReviewState"=2
                 AND l."DraftRevision"=c."DraftRevision" AND l."PublicationJournalJson" IS NULL
               JOIN "AddonMediaListLibrary" b ON b."AddonMediaListId"=l."Id"
               JOIN "AddonMediaListItem" i ON i."AddonMediaListId"=l."Id" AND i."Published"=1
               JOIN "RemoteStream" r ON r."AddonId"=l."AddonId" AND r."ProviderId"=i."ProviderId"
               JOIN "MediaItem" m ON m."Id"=r."Id" JOIN "LibraryPath" t ON t."Id"=m."LibraryPathId"
                 AND t."LibraryId"=b."LibraryId"
               WHERE c."ChannelId"=? AND c."Issue" IS NULL
               GROUP BY c."ChannelId",c."AddonId",i."ProviderId",l."Id"
               ON CONFLICT("ChannelId","AddonId","ProviderId") DO NOTHING"#,
        )
        .bind(self.channel)
        .execute(conn)
        .await?;
        Ok(())
    }

    async fn ordered(&self, conn: &mut SqliteConnection) -> Result<Vec<(String, i64)>> {
        let rows=sqlx::query_as::<_,(String,Option<i64>)>(
            r#"SELECT p."ItemId", (
                 SELECT r."Id" FROM "ChannelPackageSource" s
                 JOIN "AddonMediaList" l ON l."Id"=s."AddonMediaListId" AND l."AddonId"=s."AddonId"
                   AND l."PublicationJournalJson" IS NULL
                 JOIN "AddonMediaListLibrary" b ON b."AddonMediaListId"=l."Id"
                 JOIN "AddonMediaListItem" i ON i."AddonMediaListId"=l."Id"
                   AND i."ProviderId"=s."ProviderId" AND i."Published"=1
                 JOIN "RemoteStream" r ON r."Id"=s."MediaItemId" AND r."AddonId"=s."AddonId"
                   AND r."ProviderId"=s."ProviderId"
                 JOIN "MediaItem" m ON m."Id"=r."Id" JOIN "LibraryPath" t ON t."Id"=m."LibraryPathId"
                   AND t."LibraryId"=b."LibraryId"
                 WHERE s."ChannelId"=p."ChannelId" AND s."AddonId"=p."AddonId"
                   AND s."ProviderId"=p."ProviderId")
               FROM "ChannelPackageProgramme" p WHERE p."ChannelId"=? AND p."Issue" IS NULL
               ORDER BY p."Position""#,
        ).bind(self.channel).fetch_all(conn).await?;
        rows.into_iter()
            .map(|(key, id)| Ok((key, id.ok_or(Error::Publication)?)))
            .collect()
    }

    // Already reported gaps may persist. A newly failed source must never
    // displace working slots or let a partial provider result imply removal.
    async fn incomplete(&self, conn: &mut SqliteConnection) -> Result<bool> {
        Ok(sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackageProgramme" p
               LEFT JOIN "ChannelPackageItem" old ON old."ChannelId"=p."ChannelId"
                 AND old."ItemId"=p."ItemId" AND old."Active"=1
               WHERE p."ChannelId"=? AND p."Issue" IS NOT NULL AND old."Issue" IS NULL
                 AND (old."ItemId" IS NOT NULL OR p."Issue"='publication' OR EXISTS(
                    SELECT 1 FROM "ChannelPackageItem" a WHERE a."ChannelId"=p."ChannelId"
                    AND a."Active"=1 AND a."Issue" IS NULL AND NOT EXISTS (
                        SELECT 1 FROM "ChannelPackageProgramme" b
                        WHERE b."ChannelId"=a."ChannelId" AND b."ItemId"=a."ItemId"))))"#,
        )
        .bind(self.channel)
        .fetch_one(conn)
        .await?)
    }

    pub(super) async fn build_input(&self) -> Result<Action> {
        let mut tx = self.fenced().await?;
        if let Some(action) = self.resume_publication(&mut tx).await? {
            if matches!(action, Action::Done) {
                self.finish(tx, "build", 2, None).await?;
            } else {
                tx.commit().await?;
            }
            return Ok(action);
        }
        self.remember_sources(&mut tx).await?;
        let slots = self.ordered(&mut tx).await?;
        let active:bool=sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackagePlayout" WHERE "ChannelId"=? AND "Activated"=1)"#,
        ).bind(self.channel).fetch_one(&mut *tx).await?;
        if slots.is_empty() || (active && self.incomplete(&mut tx).await?) {
            let reason = if slots.is_empty() {
                "no_playable_items"
            } else {
                "partial_snapshot"
            };
            self.finish(tx, "failed", 0, Some(reason)).await?;
            return Ok(Action::Done);
        }
        if self.stage_changes(&mut tx).await? {
            // Validate local playlist ownership and edits before authorizing
            // provider changes. The playlist itself commits only at acceptance.
            // Nested savepoint on the existing BEGIN IMMEDIATE writer.
            let mut probe = sqlx::Acquire::begin(&mut tx).await?;
            if active {
                let pairs: Vec<_> = slots.iter().map(|(key, id)| (key.as_str(), *id)).collect();
                playout::refresh(&mut probe, self.channel, &pairs)
                    .await
                    .map_err(|_| Error::Publication)?;
            }
            probe.rollback().await?;
            self.finish(tx, "build", 0, None).await?;
            return Ok(Action::Done);
        }
        if active {
            let pairs: Vec<_> = slots.iter().map(|(key, id)| (key.as_str(), *id)).collect();
            playout::refresh(&mut tx, self.channel, &pairs)
                .await
                .map_err(|_| Error::Publication)?;
            self.finish(tx, "ready", 0, None).await?;
            return Ok(Action::RefreshQueued);
        }
        let media: Vec<_> = slots.into_iter().map(|(_, id)| id).collect();
        playout::recover_initial(&mut tx, self.channel, &media)
            .await
            .map_err(|_| Error::Publication)?;
        tx.commit().await?;
        Ok(Action::Build {
            channel: self.channel,
            sha: self.sha.clone(),
            media,
        })
    }

    /// # Errors
    /// An expired lease, changed lineup or incomplete build cannot enable a channel.
    pub async fn activate(&self, playout_id: i64, expected: &[i64]) -> Result<()> {
        let mut tx = self.fenced().await?;
        if self
            .ordered(&mut tx)
            .await?
            .iter()
            .map(|(_, id)| id)
            .ne(expected.iter())
        {
            return Err(Error::Publication);
        }
        playout::activate(&mut tx, self.channel, playout_id)
            .await
            .map_err(|_| Error::Publication)?;
        self.finish(tx, "ready", 0, None).await
    }

    pub(super) async fn complete_revision(
        &self,
        conn: &mut SqliteConnection,
        accepted: bool,
    ) -> Result<()> {
        if accepted {
            sqlx::query(
                r#"UPDATE "ChannelPackageItem" SET "Active"=0 WHERE "ChannelId"=? AND "Active"=1"#,
            )
            .bind(self.channel)
            .execute(&mut *conn)
            .await?;
            sqlx::query(
                r#"INSERT INTO "ChannelPackageItem"
                    ("ChannelId","ItemId","Active","Position","MediaItemId","AddonId","ProviderId","Issue")
                   SELECT p."ChannelId",p."ItemId",1,p."Position",s."MediaItemId",p."AddonId",p."ProviderId",p."Issue"
                   FROM "ChannelPackageProgramme" p LEFT JOIN "ChannelPackageSource" s
                     ON s."ChannelId"=p."ChannelId" AND s."AddonId"=p."AddonId" AND s."ProviderId"=p."ProviderId"
                   WHERE p."ChannelId"=?
                   ON CONFLICT("ChannelId","ItemId") DO UPDATE SET
                    "Active"=1,"Position"=excluded."Position","MediaItemId"=excluded."MediaItemId",
                    "AddonId"=excluded."AddonId","ProviderId"=excluded."ProviderId","Issue"=excluded."Issue""#,
            ).bind(self.channel).execute(&mut *conn).await?;
            sqlx::query(
                r#"UPDATE "ChannelPackage" SET "Archive"="PendingArchive","Sha256"="PendingSha256",
                      "IsRemote"="PendingRemote","RefreshAt"=NULL
                   WHERE "ChannelId"=? AND "PendingArchive" IS NOT NULL"#,
            )
            .bind(self.channel)
            .execute(&mut *conn)
            .await?;
        }
        sqlx::query(
            r#"UPDATE "ChannelPackage" SET "Revision"="Revision"+1,
               "PendingArchive"=NULL,"PendingSha256"=NULL,"PendingRemote"=NULL WHERE "ChannelId"=?"#,
        ).bind(self.channel).execute(conn).await?;
        Ok(())
    }
}
