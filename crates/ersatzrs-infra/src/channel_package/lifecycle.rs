//! Administrative and scheduled admission for ADR 0152. Network access
//! belongs to the leased worker. The live snapshot stays intact until commit.
use super::{identity::ImportError, validate_package};
use crate::addons::{review::require_enabled, AddonError};
use crate::db::{begin_write, DbPool};
use sqlx::{Row as _, SqliteConnection};

mod retry;
pub use retry::{retry, retryable_issue};

#[derive(Clone, Debug)]
pub struct PackageState {
    pub channel_id: i64,
    pub package_id: String,
    pub name: String,
    pub sha256: String,
    pub revision: i64,
    pub remote: bool,
    pub scheduled: bool,
    pub busy: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    SetDaily(bool),
    Detach,
}

/// List only local identities and settings. Never return the feed URL.
///
/// # Errors
/// Returns a redacted error if the profile cannot be read.
pub async fn list(pool: &DbPool) -> Result<Vec<PackageState>, ImportError> {
    let rows = sqlx::query(
        r#"SELECT p."ChannelId",p."PackageId",c."Name",p."Sha256",p."Revision",
           COALESCE(p."IsRemote",0),p."RefreshAt" IS NOT NULL,
           COALESCE(j."Phase" NOT IN ('ready','failed'),0)
           FROM "ChannelPackage" p JOIN "Channel" c ON c."Id"=p."ChannelId"
           LEFT JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId"
           ORDER BY c."Name",p."ChannelId""#,
    )
    .fetch_all(pool)
    .await?;
    rows.into_iter()
        .map(|row| {
            Ok(PackageState {
                channel_id: row.try_get(0)?,
                package_id: row.try_get(1)?,
                name: row.try_get(2)?,
                sha256: row.try_get(3)?,
                revision: row.try_get(4)?,
                remote: row.try_get(5)?,
                scheduled: row.try_get(6)?,
                busy: row.try_get(7)?,
            })
        })
        .collect()
}

/// Confirm a programming replacement bound to one package, channel and review.
/// Changing the ZIP does not grant permission to refresh its new feed daily.
///
/// # Errors
/// Rejects invalid or stale input, duplicate archives and revoked trust.
pub async fn replace(
    pool: &DbPool,
    channel: i64,
    revision: i64,
    bytes: Vec<u8>,
    sha: &str,
) -> Result<i64, ImportError> {
    let (package, bytes) =
        tokio::task::spawn_blocking(move || validate_package(&bytes).map(|p| (p, bytes)))
            .await
            .map_err(|_| ImportError::Storage)?
            .map_err(|_| ImportError::InvalidPackage)?;
    if package.sha256 != sha {
        return Err(ImportError::Stale);
    }
    let mut tx = begin_write(pool).await?;
    require_enabled(&mut tx)
        .await
        .map_err(|error| match error {
            AddonError::UnknownSourcesDisabled => ImportError::UnknownSourcesDisabled,
            _ => ImportError::Storage,
        })?;
    let old: String=sqlx::query_scalar(
        r#"SELECT "Sha256" FROM "ChannelPackage" WHERE "ChannelId"=? AND "PackageId"=? AND "Revision"=?"#,
    ).bind(channel).bind(package.manifest.id).bind(revision)
        .fetch_optional(&mut *tx).await?.ok_or(ImportError::Stale)?;
    if old == sha {
        return Err(ImportError::AlreadyImported);
    }
    retry::retain_bundle(&mut tx, channel).await?;
    admit(&mut tx, channel, revision, false).await?;
    sqlx::query(
        r#"UPDATE "ChannelPackage" SET "PendingArchive"=?, "PendingSha256"=?,
                "PendingRemote"=? WHERE "ChannelId"=?"#,
    )
    .bind(bytes)
    .bind(sha)
    .bind(package.items.is_none())
    .bind(channel)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(channel)
}

/// Apply the action only to the reviewed revision. Detach never deletes the
/// channel, its scheduling objects, lists, media or artwork.
///
/// # Errors
/// Rejects a stale revision, a bundled refresh or a second outstanding job.
pub async fn manage(
    pool: &DbPool,
    channel: i64,
    revision: i64,
    action: Action,
) -> Result<(), ImportError> {
    let mut tx = begin_write(pool).await?;
    match action {
        Action::Refresh => admit(&mut tx, channel, revision, true).await?,
        Action::SetDaily(enabled) => {
            let result = sqlx::query(
                r#"UPDATE "ChannelPackage" SET "RefreshAt"=CASE WHEN ? THEN unixepoch()+86400 END,
                    "Revision"="Revision"+1
                   WHERE "ChannelId"=? AND "Revision"=? AND "IsRemote"=1
                     AND "PendingArchive" IS NULL AND ("RefreshAt" IS NOT NULL)<>?"#,
            )
            .bind(enabled)
            .bind(channel)
            .bind(revision)
            .bind(enabled)
            .execute(&mut *tx)
            .await?;
            if result.rows_affected() != 1 {
                return Err(ImportError::Stale);
            }
        }
        Action::Detach => {
            let result =
                sqlx::query(r#"DELETE FROM "ChannelPackage" WHERE "ChannelId"=? AND "Revision"=?"#)
                    .bind(channel)
                    .bind(revision)
                    .execute(&mut *tx)
                    .await?;
            if result.rows_affected() != 1 {
                return Err(ImportError::Stale);
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

async fn admit(
    conn: &mut SqliteConnection,
    channel: i64,
    revision: i64,
    remote: bool,
) -> Result<(), ImportError> {
    let result = sqlx::query(
        r#"UPDATE "ChannelPackage" SET "Revision"="Revision"+1
           WHERE "ChannelId"=? AND "Revision"=? AND (?=0 OR "IsRemote"=1)
           AND NOT EXISTS(SELECT 1 FROM "ChannelPackageJob" WHERE "ChannelId"=?
              AND "Phase" NOT IN ('ready','failed'))"#,
    )
    .bind(channel)
    .bind(revision)
    .bind(remote)
    .bind(channel)
    .execute(&mut *conn)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ImportError::Stale);
    }
    // The staging rows have no ownership of media. Their deletion only
    // releases the previous worker's cursor and temporary group bindings.
    sqlx::query(r#"DELETE FROM "ChannelPackageJob" WHERE "ChannelId"=?"#)
        .bind(channel)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        r#"INSERT INTO "ChannelPackageJob" ("ChannelId","Sha256")
        SELECT "ChannelId","Sha256" FROM "ChannelPackage" WHERE "ChannelId"=?"#,
    )
    .bind(channel)
    .execute(conn)
    .await?;
    Ok(())
}

/// Lazily classify pre-migration archives without authorizing any network I/O.
/// SHA and revision checks prevent an old classification racing replacement.
pub(super) async fn classify_one(pool: &DbPool) -> Result<(), sqlx::Error> {
    let row:Option<(i64,String,Vec<u8>)>=sqlx::query_as(
        r#"SELECT "ChannelId","Sha256","Archive" FROM "ChannelPackage" WHERE "IsRemote" IS NULL LIMIT 1"#)
        .fetch_optional(pool).await?;
    if let Some((id, sha, bytes)) = row {
        let expected = sha.clone();
        let remote = tokio::task::spawn_blocking(move || {
            validate_package(&bytes).is_ok_and(|p| p.sha256 == expected && p.items.is_none())
        })
        .await
        .unwrap_or(false);
        sqlx::query(
            r#"UPDATE "ChannelPackage" SET "IsRemote"=? WHERE "ChannelId"=?
                       AND "Sha256"=? AND "IsRemote" IS NULL"#,
        )
        .bind(remote)
        .bind(id)
        .bind(sha)
        .execute(pool)
        .await?;
    }
    Ok(())
}

/// Admit a single due HTTPS snapshot. Skipped intervals never accumulate.
/// The read outside the transaction keeps idle polling free of write locks.
pub(super) async fn admit_due(pool: &DbPool) -> Result<(), sqlx::Error> {
    let due: Option<(i64, i64)> = sqlx::query_as(
        r#"SELECT p."ChannelId", p."Revision" FROM "ChannelPackage" p
           WHERE p."RefreshAt"<=unixepoch() AND p."IsRemote"=1 AND NOT EXISTS (
               SELECT 1 FROM "ChannelPackageJob" j WHERE j."ChannelId"=p."ChannelId"
               AND j."Phase" NOT IN ('ready','failed'))
           ORDER BY p."RefreshAt" LIMIT 1"#,
    )
    .fetch_optional(pool)
    .await?;
    if let Some((channel, revision)) = due {
        let mut tx = begin_write(pool).await?;
        let advanced = sqlx::query(
            r#"UPDATE "ChannelPackage" SET "RefreshAt"=unixepoch()+86400
               WHERE "ChannelId"=? AND "Revision"=? AND "RefreshAt"<=unixepoch()"#,
        )
        .bind(channel)
        .bind(revision)
        .execute(&mut *tx)
        .await?;
        if advanced.rows_affected() == 1 {
            admit(&mut tx, channel, revision, true)
                .await
                .map_err(|_| sqlx::Error::Protocol("cannot schedule channel package".into()))?;
            tx.commit().await?;
        }
    }
    Ok(())
}
