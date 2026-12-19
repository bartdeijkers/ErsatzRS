//! Profile-local package management and one-use reviews (ADR 0152).
//! Unconfirmed archives never reach persistent storage.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use uuid::Uuid;

use crate::ApplicationServices;
pub use ersatzrs_core::channel_packages::{Availability, Problem, Programme, Report, State};

const LIFETIME: Duration = Duration::from_mins(15);
const MAX_REVIEWS: usize = 4;

/// Only the feed host is shown. Paths, queries and source URLs stay private.
#[derive(Clone)]
pub enum Origin {
    Bundled(usize),
    Https(String),
}

/// Data exposed in a review. The original archive is retained separately.
#[derive(Clone)]
pub struct Summary {
    pub package_id: String,
    pub name: String,
    pub logo: Arc<[u8]>,
    pub graphics: usize,
    pub feed: Origin,
    pub sha256: String,
}

/// Safe management data for one attached package. Revision fences every mutation.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// Changes to an existing attachment do not grant trust to new uploads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Refresh,
    Retry(i64),
    SetDaily(bool),
    Detach,
}

/// The immutable decision associated with a preview and its confirmation token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Create,
    Duplicate,
    Replace(PackageState),
}

impl Target {
    fn for_upload(summary: &Summary, packages: Vec<PackageState>) -> Self {
        match packages
            .into_iter()
            .find(|p| p.package_id == summary.package_id)
        {
            None => Self::Create,
            Some(p) if p.sha256 == summary.sha256 => Self::Duplicate,
            Some(p) => Self::Replace(p),
        }
    }
}

/// Confirmation distinguishes creating a channel from queueing a revision.
pub enum Confirmation {
    Created(i64),
    Replacing(i64),
}

/// Errors suitable for presentation through localized admin messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewError {
    Disabled,
    Invalid,
    Stale,
    Conflict,
    Unavailable,
}

struct Review {
    link: Uuid,
    token: Uuid,
    expires: Instant,
    summary: Summary,
    target: Target,
    bytes: Vec<u8>,
}

#[derive(Default, Clone)]
pub(super) struct Reviews(Arc<Mutex<Vec<Review>>>);

impl Reviews {
    pub(super) fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
    }

    fn active(&self) -> Result<std::sync::MutexGuard<'_, Vec<Review>>, ReviewError> {
        let mut reviews = self.0.lock().map_err(|_| ReviewError::Unavailable)?;
        let now = Instant::now();
        reviews.retain(|entry| entry.expires > now);
        Ok(reviews)
    }

    fn stage(&self, bytes: Vec<u8>, summary: Summary, target: Target) -> Result<Uuid, ReviewError> {
        let mut entries = self.active()?;
        let link = Uuid::new_v4();
        if entries.len() >= MAX_REVIEWS {
            // Abandoned tabs must not lock all operators out of the workflow.
            entries.remove(0);
        }
        entries.push(Review {
            link,
            token: Uuid::new_v4(),
            expires: Instant::now() + LIFETIME,
            summary,
            target,
            bytes,
        });
        Ok(link)
    }

    fn preview(&self, link: Uuid) -> Result<(Uuid, Summary, Target), ReviewError> {
        self.active()?
            .iter()
            .find(|r| r.link == link)
            .map(|r| (r.token, r.summary.clone(), r.target.clone()))
            .ok_or(ReviewError::Stale)
    }

    fn consume(&self, token: Uuid) -> Result<Review, ReviewError> {
        let mut entries = self.active()?;
        let index = entries
            .iter()
            .position(|r| r.token == token)
            .ok_or(ReviewError::Stale)?;
        Ok(entries.remove(index))
    }
}

impl ApplicationServices {
    /// Return one bounded page of the latest attempt or retained bundle.
    pub async fn channel_package_report(
        &self,
        channel_id: i64,
        filter: Option<Availability>,
        page: i64,
        retained: bool,
    ) -> Result<Report, ReviewError> {
        self.ports
            .channel_runtime()
            .package_report(channel_id, filter, page, retained)
            .await
    }

    /// List current attachments even when new uploads are disabled.
    pub async fn channel_packages(&self) -> Result<Vec<PackageState>, ReviewError> {
        self.ports.channel_runtime().packages().await
    }

    /// Apply a revision-checked control to an already trusted package.
    pub async fn manage_channel_package(
        &self,
        channel_id: i64,
        revision: i64,
        action: Action,
    ) -> Result<(), ReviewError> {
        self.ports
            .channel_runtime()
            .manage_package(channel_id, revision, action)
            .await
    }

    async fn require_channel_package_trust(&self) -> Result<(), ReviewError> {
        match self.unverified_addon_sources_enabled().await {
            Ok(true) => Ok(()),
            Ok(false) => Err(ReviewError::Disabled),
            Err(_) => Err(ReviewError::Unavailable),
        }
    }

    /// Validate without writing to the profile or contacting a provider.
    pub async fn prepare_channel_package(&self, bytes: Vec<u8>) -> Result<Uuid, ReviewError> {
        self.require_channel_package_trust().await?;
        let (bytes, summary) = self.ports.channel_runtime().inspect_package(bytes).await?;
        let target = Target::for_upload(&summary, self.channel_packages().await?);
        self.require_channel_package_trust().await?;
        self.channel_reviews.stage(bytes, summary, target)
    }

    /// Issue the form token only on the review page. A link cannot be used to confirm.
    pub async fn channel_package_preview(
        &self,
        link: Uuid,
    ) -> Result<(Uuid, Summary, Target), ReviewError> {
        self.require_channel_package_trust().await?;
        self.channel_reviews.preview(link)
    }

    /// Forget the original bytes even if Unknown Sources has since been disabled.
    pub fn cancel_channel_package(&self, token: Uuid) -> Result<(), ReviewError> {
        self.channel_reviews.consume(token).map(drop)
    }

    /// Consume the review once, including on failure. Retrying requires a fresh preview.
    pub async fn confirm_channel_package(
        &self,
        token: Uuid,
        sha256: &str,
    ) -> Result<Confirmation, ReviewError> {
        let review = self.channel_reviews.consume(token)?;
        if review.summary.sha256 != sha256 {
            return Err(ReviewError::Stale);
        }
        self.require_channel_package_trust().await?;
        let runtime = self.ports.channel_runtime();
        match review.target {
            Target::Create => runtime
                .import_package(review.bytes, sha256)
                .await
                .map(Confirmation::Created),
            Target::Duplicate => Err(ReviewError::Conflict),
            Target::Replace(target) => runtime
                .replace_package(target.channel_id, target.revision, review.bytes, sha256)
                .await
                .map(Confirmation::Replacing),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(reviews: &Reviews) -> Uuid {
        reviews
            .stage(
                vec![1],
                Summary {
                    package_id: "station".into(),
                    name: "Station".into(),
                    logo: Arc::from([1]),
                    graphics: 0,
                    feed: Origin::Bundled(1),
                    sha256: "hash".into(),
                },
                Target::Create,
            )
            .unwrap()
    }

    #[test]
    fn channel_package_links_never_authorize_import_and_tokens_are_single_use() {
        let reviews = Reviews::default();
        let link = stage(&reviews);
        let (token, _, _) = reviews.preview(link).unwrap();
        assert!(reviews.consume(link).is_err());
        assert!(Reviews::default().consume(token).is_err());
        assert!(reviews.clone().consume(token).is_ok());
        assert!(reviews.consume(token).is_err());
        assert!(reviews.preview(link).is_err());
    }

    #[test]
    fn channel_package_expiry_capacity_and_trust_revocation_release_reviews() {
        let reviews = Reviews::default();
        let first = stage(&reviews);
        for _ in 0..MAX_REVIEWS {
            stage(&reviews);
        }
        assert!(reviews.preview(first).is_err());
        let link = stage(&reviews);
        let (token, _, _) = reviews.preview(link).unwrap();
        reviews.0.lock().unwrap().last_mut().unwrap().expires = Instant::now();
        assert!(reviews.consume(token).is_err());
        reviews.clear();
        assert!(reviews.active().unwrap().is_empty());
    }

    #[test]
    fn channel_package_review_binds_the_original_target_and_revision() {
        let reviews = Reviews::default();
        let link = stage(&reviews);
        let (_, mut summary, target) = reviews.preview(link).unwrap();
        assert_eq!(target, Target::Create);
        let mut existing = PackageState {
            channel_id: 7,
            package_id: summary.package_id.clone(),
            name: "Local".into(),
            sha256: summary.sha256.clone(),
            revision: 3,
            remote: true,
            scheduled: true,
            busy: false,
        };
        assert_eq!(
            Target::for_upload(&summary, vec![existing.clone()]),
            Target::Duplicate
        );
        summary.sha256 = "new".into();
        let target = Target::for_upload(&summary, vec![existing.clone()]);
        let link = reviews.stage(vec![2], summary, target).unwrap();
        let (token, _, target) = reviews.preview(link).unwrap();
        assert_eq!(target, Target::Replace(existing.clone()));
        existing.revision += 1;
        let consumed = reviews.consume(token).unwrap();
        assert_eq!(consumed.target, target);
        assert_ne!(consumed.target, Target::Replace(existing));
        assert!(reviews.consume(token).is_err());
    }
}
