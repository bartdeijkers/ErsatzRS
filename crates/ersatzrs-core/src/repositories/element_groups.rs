//! Joint review and atomic persistence of graphics and teletext memberships.
use async_trait::async_trait;
use ersatzrs_domain::element_groups::{GroupCatalog, GroupDraft, GroupReview};

use super::Result;

pub struct GroupArchive {
    pub filename: String,
    pub bytes: Vec<u8>,
}

#[async_trait]
pub trait ElementGroupRepository: Send + Sync {
    async fn catalog(&self) -> Result<GroupCatalog>;
    async fn review(&self, draft: &GroupDraft) -> Result<GroupReview>;
    async fn save(&self, draft: &GroupDraft, token: &str) -> Result<i64>;
    async fn delete_unlinked(&self, id: i64, revision: i64) -> Result<()>;
    async fn prepare_export(&self, id: i64, snapshot: &str) -> Result<String>;
    async fn export(&self, id: i64, token: &str) -> Result<GroupArchive>;
}
