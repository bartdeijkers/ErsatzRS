//! Retry one reviewed slot, preserving every other provider checkpoint.
use super::{begin_write, validate_package, DbPool, ImportError, SqliteConnection};

/// Only resolution and detail failures can be retried individually.
/// A failed publication needs review of its managed list.
#[must_use]
pub fn retryable_issue(issue: &str) -> bool {
    matches!(
        issue,
        "no-provider"
            | "ambiguous"
            | "unsupported"
            | "provider-failed"
            | "not-single"
            | "unavailable"
            | "unknown"
            | "oversized_metadata"
    )
}

/// Requeue a single source from the current programming snapshot. No URL,
/// provider selection or item identifier comes from the operator form.
///
/// # Errors
/// A stale revision, non-retryable issue or unverified snapshot is rejected
/// without changing programming or requesting provider access.
pub async fn retry(
    pool: &DbPool,
    channel: i64,
    revision: i64,
    position: i64,
) -> Result<(), ImportError> {
    let (sha, issue, archive, retained): (String, String, Option<Vec<u8>>, bool) = sqlx::query_as(
        r#"SELECT p."Sha256",i."Issue",CASE WHEN j."Phase"='failed' THEN p."Archive" END,0
           FROM "ChannelPackage" p
           JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId" AND j."Sha256"=p."Sha256"
           JOIN "ChannelPackageProgramme" i ON i."ChannelId"=p."ChannelId"
           WHERE p."ChannelId"=? AND p."Revision"=? AND p."PendingArchive" IS NULL
             AND i."Position"=? AND i."Resolved"=1 AND i."Issue" IS NOT NULL
             AND (j."Phase"='ready' OR (j."Phase"='failed' AND j."Issue"='no_playable_items'
                 AND p."IsRemote"=0 AND NOT EXISTS (
                     SELECT 1 FROM "ChannelPackagePlayout" a
                     WHERE a."ChannelId"=p."ChannelId" AND a."Activated"=1)))
           UNION ALL
           SELECT p."Sha256",i."Issue",p."Archive",1 FROM "ChannelPackage" p
           JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId" AND j."Sha256"=p."Sha256"
           JOIN "ChannelPackagePlayout" a ON a."ChannelId"=p."ChannelId" AND a."Activated"=1
           JOIN "ChannelPackageRetainedProgramme" i ON i."ChannelId"=p."ChannelId"
              AND i."Sha256"=p."Sha256"
           WHERE p."ChannelId"=? AND p."Revision"=? AND p."PendingArchive" IS NULL
             AND p."IsRemote"=0 AND j."Phase"='failed'
             AND i."Position"=? AND i."Issue" IS NOT NULL"#,
    )
    .bind(channel)
    .bind(revision)
    .bind(position)
    .bind(channel)
    .bind(revision)
    .bind(position)
    .fetch_optional(pool)
    .await?
    .ok_or(ImportError::Stale)?;
    if !retryable_issue(&issue) {
        return Err(ImportError::Stale);
    }

    // For any failure check the complete bundle against the retained ZIP,
    // including rows other than the one the operator wants to retry.
    // A failed remote snapshot must use the normal HTTPS refresh instead.
    let verified = if let Some(bytes) = archive {
        let expected = sha.clone();
        Some(
            tokio::task::spawn_blocking(move || {
                validate_package(&bytes)
                    .ok()
                    .filter(|p| p.sha256 == expected)
                    .and_then(|p| p.items)
                    .ok_or(ImportError::Stale)
            })
            .await
            .map_err(|_| ImportError::Storage)??,
        )
    } else {
        None
    };
    let mut tx = begin_write(pool).await?;
    // A refresh, confirmation, detach or another retry invalidates this
    // admission, including changes while the archive was being checked.
    let result = sqlx::query(
        r#"UPDATE "ChannelPackage" SET "Revision"="Revision"+1
           WHERE "ChannelId"=? AND "Revision"=? AND "Sha256"=? AND "PendingArchive" IS NULL"#,
    )
    .bind(channel)
    .bind(revision)
    .bind(&sha)
    .execute(&mut *tx)
    .await?;
    if result.rows_affected() != 1 {
        return Err(ImportError::Stale);
    }
    if retained {
        restore_bundle(&mut tx, channel, &sha).await?;
    }
    if let Some(items) = verified {
        let rows: Vec<(i64, String, String, Option<String>)> = sqlx::query_as(
            r#"SELECT "Position","ItemId","SourceUrl","Title" FROM "ChannelPackageProgramme"
               WHERE "ChannelId"=? ORDER BY "Position""#,
        )
        .bind(channel)
        .fetch_all(&mut *tx)
        .await?;
        if rows.into_iter().ne((0_i64..)
            .zip(items)
            .map(|(i, item)| (i, item.id, item.url, item.title)))
        {
            return Err(ImportError::Stale);
        }
    }
    requeue(&mut tx, channel, position, &issue).await?;
    tx.commit().await?;
    Ok(())
}

async fn requeue(
    conn: &mut SqliteConnection,
    channel: i64,
    position: i64,
    issue: &str,
) -> Result<(), ImportError> {
    let changed = sqlx::query(
        r#"UPDATE "ChannelPackageProgramme" SET "Resolved"=0, "Issue"=NULL,
               "AddonId"=NULL, "ProviderId"=NULL, "EntryJson"=NULL
           WHERE "ChannelId"=? AND "Position"=? AND "Issue"=? AND "Resolved"=1
           AND NOT EXISTS (SELECT 1 FROM "ChannelPackageProgramme"
                           WHERE "ChannelId"=? AND "Resolved"=0)"#,
    )
    .bind(channel)
    .bind(position)
    .bind(issue)
    .bind(channel)
    .execute(&mut *conn)
    .await?;
    if changed.rows_affected() != 1 {
        return Err(ImportError::Stale);
    }
    // Clear only the staging associations. Existing media and libraries
    // remain in ChannelPackageSource even for the same provider.
    sqlx::query(r#"DELETE FROM "ChannelPackageList" WHERE "ChannelId"=?"#)
        .bind(channel)
        .execute(&mut *conn)
        .await?;
    let queued = sqlx::query(
        r#"UPDATE "ChannelPackageJob" SET "Phase"='resolve',"Issue"=NULL,
                  "Attempts"=0,"EligibleAt"=0
           WHERE "ChannelId"=? AND "Phase" IN ('ready','failed') AND "Lease" IS NULL"#,
    )
    .bind(channel)
    .execute(conn)
    .await?;
    if queued.rows_affected() != 1 {
        return Err(ImportError::Stale);
    }
    Ok(())
}

// Capture only a published bundle with gaps. Repeated rejected replacements
// leave this copy untouched. A successful operation clears it atomically.
pub(super) async fn retain_bundle(
    conn: &mut SqliteConnection,
    channel: i64,
) -> Result<(), ImportError> {
    sqlx::query(
        r#"INSERT INTO "ChannelPackageRetainedProgramme"
              ("ChannelId","Sha256","ItemId","Position","SourceUrl","Title",
               "AddonId","ProviderId","EntryJson","Issue")
           SELECT p."ChannelId",p."Sha256",i."ItemId",i."Position",i."SourceUrl",i."Title",
                  i."AddonId",i."ProviderId",i."EntryJson",i."Issue"
           FROM "ChannelPackage" p
           JOIN "ChannelPackageJob" j ON j."ChannelId"=p."ChannelId" AND j."Sha256"=p."Sha256"
           JOIN "ChannelPackagePlayout" a ON a."ChannelId"=p."ChannelId" AND a."Activated"=1
           JOIN "ChannelPackageProgramme" i ON i."ChannelId"=p."ChannelId"
           WHERE p."ChannelId"=? AND p."IsRemote"=0 AND j."Phase"='ready'
             AND EXISTS (SELECT 1 FROM "ChannelPackageProgramme" g
                         WHERE g."ChannelId"=p."ChannelId" AND g."Issue" IS NOT NULL)"#,
    )
    .bind(channel)
    .execute(conn)
    .await?;
    Ok(())
}

// The failed attempt is diagnostic only. Restore the entire accepted set
// and requeue the selected position in the same revision-fenced transaction.
async fn restore_bundle(
    conn: &mut SqliteConnection,
    channel: i64,
    sha: &str,
) -> Result<(), ImportError> {
    sqlx::query(r#"DELETE FROM "ChannelPackageProgramme" WHERE "ChannelId"=?"#)
        .bind(channel)
        .execute(&mut *conn)
        .await?;
    sqlx::query(
        r#"INSERT INTO "ChannelPackageProgramme"
              ("ChannelId","ItemId","Position","SourceUrl","Title","AddonId",
               "ProviderId","EntryJson","Issue","Resolved")
           SELECT "ChannelId","ItemId","Position","SourceUrl","Title",
                  "AddonId","ProviderId","EntryJson","Issue",1
           FROM "ChannelPackageRetainedProgramme" WHERE "ChannelId"=? AND "Sha256"=?"#,
    )
    .bind(channel)
    .bind(sha)
    .execute(conn)
    .await?;
    Ok(())
}
