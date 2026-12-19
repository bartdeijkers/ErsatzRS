//! Share the managed-list host limiter between package discovery and detail work.

use crate::addon_media_list_import::{load_detail_wait_range, sample_provider_delay_seconds};
use crate::addon_media_list_refresh::{claim_provider_host, release_provider_host_lease};
use crate::db::{begin_write, DbPool};
use crate::repositories::common::encode_datetime;
use crate::repositories::SqlxResultExt as _;
use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_time::{Duration, Utc};
use uuid::Uuid;

/// One operation only. Process interruption leaves a bounded lease behind.
#[must_use]
pub struct ProviderLease {
    host: String,
    owner: String,
    delay: u32,
}

impl ProviderLease {
    /// Attempt admission without waiting in the database queue for a cooldown.
    /// Both list and item processes have a two-minute execution budget.
    ///
    /// # Errors
    /// The source, host configuration, recovery fence or storage is unavailable.
    pub async fn claim(pool: &DbPool, source: &str) -> Result<Option<Self>> {
        let host = url::Url::parse(source)
            .ok()
            .and_then(|url| url.host_str().map(str::to_ascii_lowercase))
            .ok_or_else(|| RepositoryError::Decode {
                kind: "channel package source",
                value: "invalid host".to_owned(),
            })?;
        let id = Uuid::new_v4();
        let owner = id.to_string();
        let delay =
            sample_provider_delay_seconds(id.as_bytes(), load_detail_wait_range(pool).await?);
        let mut tx = begin_write(pool).await.repository()?;
        let now = Utc::now();
        let blocked = claim_provider_host(
            &mut tx,
            &host,
            &encode_datetime(now),
            &owner,
            &encode_datetime(now + Duration::seconds(180)),
            delay,
            None,
        )
        .await?;
        tx.commit().await.repository()?;
        Ok(blocked.is_none().then_some(Self { host, owner, delay }))
    }

    /// End an attempt, including failed provider calls. Preserve longer cooldowns.
    ///
    /// # Errors
    /// The lease or subsequent eligibility time could not be persisted.
    pub async fn release(self, pool: &DbPool) -> Result<()> {
        let mut tx = begin_write(pool).await.repository()?;
        let now = Utc::now();
        release_provider_host_lease(
            &mut tx,
            &self.host,
            &self.owner,
            &encode_datetime(now),
            &encode_datetime(now + Duration::seconds(i64::from(self.delay))),
            self.delay,
        )
        .await?;
        tx.commit().await.repository()
    }
}
