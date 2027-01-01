//! One read-only wakeup check for the six phases of the list worker.
//! The durable queues remain authoritative. No connection or result is
//! retained across ticks, so other processes and time alone can wake us.

use std::sync::LazyLock;

use ersatzrs_core::repositories::Result;
use ersatzrs_domain::{AddonMediaListRefreshCadence, AddonMediaListRefreshState};
use ersatzrs_time::{DateTime, Utc};

use super::{AddonMediaListImportCoordinator, CHANGED_PACKAGE_PENDING};
use crate::{
    addon_list_selection::{reassessment_cutoff, REASSESS_DUE},
    addon_media_list_auto_publication::SAVED_CHANGES,
    addon_media_list_refresh::REFRESH_DUE,
    repositories::{
        common::{encode_datetime, encode_enum},
        SqlxResultExt as _,
    },
};

// Share the selective joins with the actual coordinators. The remaining
// probes deliberately admit extra candidates, e.g. a queued publication
// whose operation hasn't finished. Only the normal claims may decide that.
// A pending cancellation can bypass a lease or pause. An expired probe or
// detail lease needs recovery even if there are no new jobs.
// The first six bindings belong to the refresh predicate, the seventh
// to the selection cutoff. Reuse the same instant for all other queues.
static PENDING: LazyLock<String> = LazyLock::new(|| {
    format!(
        r#"SELECT EXISTS(SELECT 1 WHERE
                ({refresh})
             OR EXISTS ({REASSESS_DUE})
             OR EXISTS (SELECT 1 FROM "AddonMediaListSourceProbeJob"
                        WHERE ("State" = 0 AND ("NextEligibleAt" IS NULL OR "NextEligibleAt" <= ?8))
                           OR ("State" = 1 AND "LeaseExpiresAt" <= ?8))
             OR EXISTS (SELECT 1 FROM "AddonMediaListImportJob"
                        WHERE ("CancellationRequested" = 1 AND "State" IN (0, 1, 2, 4, 5))
                           OR ("State" IN (0, 1, 2)
                               AND ("NextEligibleAt" IS NULL OR "NextEligibleAt" <= ?8)
                               AND ("LeaseExpiresAt" IS NULL OR "LeaseExpiresAt" <= ?8)))
             OR EXISTS (SELECT 1 FROM "AddonMediaListImportCheckpoint" AS "checkpoint"
                        WHERE "Committed" = 0 AND NOT EXISTS (
                            SELECT 1 FROM "AddonMediaListImportJob"
                            WHERE "CheckpointId" = "checkpoint"."Id"))
             OR EXISTS (SELECT 1 FROM "AddonMediaListDetailJob"
                        WHERE ("State" IN (1, 2, 4) AND "ResultRecordJson" IS NULL
                               AND ("NextEligibleAt" IS NULL OR "NextEligibleAt" <= ?8))
                           OR ("State" = 3 AND ("LeaseExpiresAt" <= ?8 OR
                               ("LeaseExpiresAt" IS NULL AND "ResultRecordJson" IS NOT NULL))))
             OR ({CHANGED_PACKAGE_PENDING})
             OR EXISTS (SELECT 1 {SAVED_CHANGES})
             OR EXISTS (SELECT 1 FROM "AddonMediaListAutoPublication"
                        WHERE "State" IN ('ready', 'preparing', 'queued')
                          AND ("NextEligibleAt" IS NULL OR "NextEligibleAt" <= ?8))
             OR EXISTS (SELECT 1 FROM "AddonMediaList"
                        WHERE "DetailProjectionPendingAt" IS NOT NULL
                          AND "ReviewState" = 2 AND "RefreshPublicationPolicy" <> 2)
        )"#,
        refresh = REFRESH_DUE.as_str(),
    )
});

impl AddonMediaListImportCoordinator {
    /// Check all list worker phases after an idle iteration. A positive
    /// result requires the full ordered pass, including its recovery checks.
    ///
    /// # Errors
    ///
    /// Returns an error if the read failed. Fall back to the full pass.
    pub async fn may_have_list_work(&self, now: DateTime<Utc>) -> Result<bool> {
        let time = encode_datetime(now);
        sqlx::query_scalar(PENDING.as_str())
            .bind(encode_enum(AddonMediaListRefreshState::Running))
            .bind(&time)
            .bind(encode_enum(AddonMediaListRefreshCadence::Never))
            .bind(encode_enum(AddonMediaListRefreshState::Queued))
            .bind(encode_enum(AddonMediaListRefreshState::WaitingToRetry))
            .bind(&time)
            .bind(reassessment_cutoff(now))
            .bind(&time)
            .fetch_one(&self.pool)
            .await
            .repository()
    }
}
