//! Restartable programming. The current archive remains authoritative until
//! an entire candidate can be published. Every provider call is checkpointed.
use crate::db::{begin_write, DbPool};
use ersatzrs_addon_contract::{channel_package::ChannelItem, PlaylistEntry};
use sqlx::{Row as _, Sqlite, Transaction};
use uuid::Uuid;

mod projection;
mod snapshot;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("package worker storage unavailable")]
    Storage,
    #[error("package job superseded")]
    Stale,
    #[error("package publication failed")]
    Publication,
}

impl From<sqlx::Error> for Error {
    fn from(_: sqlx::Error) -> Self {
        Self::Storage
    }
}
impl From<ersatzrs_core::repositories::RepositoryError> for Error {
    fn from(_: ersatzrs_core::repositories::RepositoryError) -> Self {
        Self::Publication
    }
}

type Result<T> = std::result::Result<T, Error>;

pub struct Job {
    pool: DbPool,
    channel: i64,
    sha: String,
    lease: String,
    phase: String,
    attempts: i32,
}

pub enum Action {
    RefreshQueued,
    ReadFeed,
    Resolve(ChannelItem),
    Enrich(ChannelItem, String, Box<PlaylistEntry>),
    Publish {
        list_id: i64,
        revision: i32,
    },
    Build {
        channel: i64,
        sha: String,
        media: Vec<i64>,
    },
    Done,
}

impl Job {
    /// Claim one due step. No write transaction spans network access.
    ///
    /// # Errors
    /// Returns a redacted error if SQLite cannot grant a lease.
    pub async fn claim(pool: &DbPool) -> Result<Option<Self>> {
        super::lifecycle::classify_one(pool).await?;
        super::lifecycle::admit_due(pool).await?;
        let due = r#"SELECT "ChannelId" FROM "ChannelPackageJob"
            WHERE "Phase" NOT IN ('ready', 'failed') AND "EligibleAt" <= unixepoch()
                AND "LeaseUntil" <= unixepoch() ORDER BY "EligibleAt", "ChannelId" LIMIT 1"#;
        let Some(channel) = sqlx::query_scalar::<_, i64>(due)
            .fetch_optional(pool)
            .await?
        else {
            return Ok(None);
        };
        let lease = Uuid::new_v4().to_string();
        let claimed = sqlx::query_as::<_, (String, String, i32)>(
            r#"UPDATE "ChannelPackageJob" SET "Lease"=?, "LeaseUntil"=unixepoch()+180,
               "Attempts"="Attempts"+1 WHERE "ChannelId"=? AND "LeaseUntil"<=unixepoch()
               AND "EligibleAt"<=unixepoch() AND "Phase" NOT IN ('ready','failed')
               RETURNING "Sha256", "Phase", "Attempts""#,
        )
        .bind(&lease)
        .bind(channel)
        .fetch_optional(pool)
        .await?;
        Ok(claimed.map(|(sha, phase, attempts)| Self {
            pool: pool.clone(),
            channel,
            sha,
            lease,
            phase,
            attempts,
        }))
    }

    async fn fenced(&self) -> Result<Transaction<'static, Sqlite>> {
        let mut tx = begin_write(&self.pool).await?;
        let current: bool = sqlx::query_scalar(
            r#"SELECT EXISTS(SELECT 1 FROM "ChannelPackageJob" j JOIN "ChannelPackage" p
               ON p."ChannelId"=j."ChannelId" AND p."Sha256"=j."Sha256"
               WHERE j."ChannelId"=? AND j."Lease"=? AND j."LeaseUntil">unixepoch())"#,
        )
        .bind(self.channel)
        .bind(&self.lease)
        .fetch_one(&mut *tx)
        .await?;
        if !current {
            return Err(Error::Stale);
        }
        Ok(tx)
    }

    /// # Errors
    /// Stops the caller if ownership changed or the lease expired.
    pub async fn heartbeat(&self) -> Result<()> {
        let mut tx = self.fenced().await?;
        sqlx::query(
            r#"UPDATE "ChannelPackageJob" SET "LeaseUntil"=unixepoch()+180 WHERE "ChannelId"=?"#,
        )
        .bind(self.channel)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    async fn finish(
        &self,
        mut tx: Transaction<'_, Sqlite>,
        phase: &str,
        delay: i64,
        issue: Option<&str>,
    ) -> Result<()> {
        // Keep rejected replacement diagnostics separate. Their staging rows
        // belong to a discarded archive and must never be retried under the
        // retained digest.
        let replacement_failed = phase == "failed"
            && sqlx::query_scalar::<_, bool>(
                r#"SELECT "PendingArchive" IS NOT NULL FROM "ChannelPackage" WHERE "ChannelId"=?"#,
            )
            .bind(self.channel)
            .fetch_one(&mut *tx)
            .await?;
        if phase == "failed" && self.phase == "build" {
            self.discard_draft(&mut tx).await?;
        }
        if phase == "ready" {
            // The new accepted checkpoints supersede any retained bundle.
            sqlx::query(r#"DELETE FROM "ChannelPackageRetainedProgramme" WHERE "ChannelId"=?"#)
                .bind(self.channel)
                .execute(&mut *tx)
                .await?;
        }
        if matches!(phase, "ready" | "failed") {
            self.complete_revision(&mut tx, phase == "ready").await?;
        }
        sqlx::query(
            r#"UPDATE "ChannelPackageJob" SET "Phase"=?, "Lease"=NULL,
            "LeaseUntil"=0,"EligibleAt"=unixepoch()+?,
            "Issue"=CASE WHEN ? THEN 'replacement_' ELSE '' END || ?,
            "Attempts"=CASE WHEN ? IS NULL THEN 0 ELSE "Attempts" END,
            "Sha256"=(SELECT "Sha256" FROM "ChannelPackage" WHERE "ChannelId"=?)
            WHERE "ChannelId"=?"#,
        )
        .bind(phase)
        .bind(delay)
        .bind(replacement_failed)
        .bind(issue)
        .bind(issue)
        .bind(self.channel)
        .bind(self.channel)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// # Errors
    /// Returns an error when the persisted operation no longer belongs to this worker.
    pub async fn fail(&self, issue: &'static str) -> Result<()> {
        self.finish(self.fenced().await?, "failed", 0, Some(issue))
            .await
    }

    /// # Errors
    /// Fails if this lease has been superseded.
    pub async fn wait(&self) -> Result<()> {
        self.finish(self.fenced().await?, &self.phase, 2, None)
            .await
    }

    /// # Errors
    /// Fails on storage errors or stale work. Exhaustion is reported through Health.
    pub async fn retry(&self, issue: &'static str) -> Result<()> {
        if self.attempts >= 3 {
            return self.fail(issue).await;
        }
        self.finish(
            self.fenced().await?,
            &self.phase,
            15 * i64::from(self.attempts),
            Some(issue),
        )
        .await
    }

    /// # Errors
    /// Rejects inconsistent or missing checkpoints.
    pub async fn action(&self) -> Result<Action> {
        if self.attempts > 3 {
            self.fail("interrupted").await?;
            return Ok(Action::Done);
        }
        match self.phase.as_str() {
            "feed" => Ok(Action::ReadFeed),
            "resolve" => self.next_item().await,
            "publish" => self.publication().await,
            "build" => self.build_input().await,
            _ => Err(Error::Stale),
        }
    }

    /// # Errors
    /// Checks the original upload again before resolving either feed form.
    pub async fn read_feed(&self) -> Result<()> {
        self.read_feed_using(super::feed::read).await
    }

    pub(super) async fn read_feed_using(
        &self,
        read: impl AsyncFnOnce(
            super::ValidatedPackage,
        ) -> std::result::Result<Vec<ChannelItem>, super::feed::FeedError>,
    ) -> Result<()> {
        let (bytes,expected): (Vec<u8>,String) = sqlx::query_as(
            r#"SELECT COALESCE(p."PendingArchive",p."Archive"),COALESCE(p."PendingSha256",p."Sha256")
               FROM "ChannelPackage" p JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId"
               WHERE p."ChannelId"=? AND p."Sha256"=? AND j."Lease"=? AND j."LeaseUntil">unixepoch()"#,
        )
        .bind(self.channel)
        .bind(&self.sha)
        .bind(&self.lease)
        .fetch_optional(&self.pool)
        .await?
        .ok_or(Error::Stale)?;
        let Ok(Ok(package)) =
            tokio::task::spawn_blocking(move || super::validate_package(&bytes)).await
        else {
            return self.fail("archive").await;
        };
        if package.sha256 != expected {
            return self.fail("archive").await;
        }
        let items = match read(package).await {
            Ok(items) => items,
            Err(super::feed::FeedError::Unavailable) => {
                return self.retry("feed_unavailable").await
            }
            Err(super::feed::FeedError::UnsafeDestination) => {
                return self.fail("feed_destination").await
            }
            Err(super::feed::FeedError::Invalid) => return self.fail("feed_invalid").await,
        };
        let mut tx = self.fenced().await?;
        for (position, item) in items.into_iter().enumerate() {
            sqlx::query(
                r#"INSERT INTO "ChannelPackageProgramme"
                ("ChannelId","ItemId","Position","SourceUrl","Title") VALUES (?,?,?,?,?)"#,
            )
            .bind(self.channel)
            .bind(item.id)
            .bind(i64::try_from(position).map_err(|_| Error::Storage)?)
            .bind(item.url)
            .bind(item.title)
            .execute(&mut *tx)
            .await?;
        }
        self.finish(tx, "resolve", 0, None).await
    }

    async fn next_item(&self) -> Result<Action> {
        let row = sqlx::query(r#"SELECT "ItemId","SourceUrl","Title","AddonId","EntryJson"
            FROM "ChannelPackageProgramme" WHERE "ChannelId"=? AND "Resolved"=0 ORDER BY "Position" LIMIT 1"#)
            .bind(self.channel).fetch_optional(&self.pool).await?;
        let Some(row) = row else {
            self.finish(self.fenced().await?, "publish", 0, None)
                .await?;
            return Ok(Action::Done);
        };
        let item = ChannelItem {
            id: row.try_get(0)?,
            url: row.try_get(1)?,
            title: row.try_get(2)?,
        };
        if let Some(json) = row.try_get::<Option<String>, _>(4)? {
            let entry = serde_json::from_str(&json).map_err(|_| Error::Storage)?;
            Ok(Action::Enrich(item, row.try_get(3)?, Box::new(entry)))
        } else {
            Ok(Action::Resolve(item))
        }
    }

    /// # Errors
    /// Rejects stale or unserializable provider evidence.
    pub async fn record(
        &self,
        item: &ChannelItem,
        addon: &str,
        entry: &PlaylistEntry,
        enriched: bool,
    ) -> Result<()> {
        let json = serde_json::to_string(entry).map_err(|_| Error::Storage)?;
        if json.len() > 64 * 1024 {
            return self.reject(item, "oversized_metadata").await;
        }
        let mut tx = self.fenced().await?;
        sqlx::query(
            r#"UPDATE "ChannelPackageProgramme" SET "AddonId"=?,"ProviderId"=?,"EntryJson"=?,
            "Resolved"=? WHERE "ChannelId"=? AND "ItemId"=? AND "Resolved"=0"#,
        )
        .bind(addon)
        .bind(entry.provider_id.as_ref().unwrap_or(&entry.id))
        .bind(json)
        .bind(enriched)
        .bind(self.channel)
        .bind(&item.id)
        .execute(&mut *tx)
        .await?;
        self.finish(tx, "resolve", 0, None).await
    }

    /// # Errors
    /// Fails if the diagnostic cannot be checkpointed.
    pub async fn reject(&self, item: &ChannelItem, issue: &'static str) -> Result<()> {
        let mut tx = self.fenced().await?;
        sqlx::query(
            r#"UPDATE "ChannelPackageProgramme" SET "Resolved"=1,"Issue"=?,
            "EntryJson"=NULL WHERE "ChannelId"=? AND "ItemId"=? AND "Resolved"=0"#,
        )
        .bind(issue)
        .bind(self.channel)
        .bind(&item.id)
        .execute(&mut *tx)
        .await?;
        self.finish(tx, "resolve", 0, None).await
    }
}
