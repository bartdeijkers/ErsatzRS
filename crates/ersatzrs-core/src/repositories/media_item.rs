use async_trait::async_trait;
use ersatzrs_domain::{EntityId, MediaItem};

use super::Result;

#[async_trait]
pub trait MediaItemRepository: Send + Sync {
    /// Release unused storage caches, including idle statement caches when forced.
    async fn release_idle_memory(&self, force: bool) -> Result<()>;

    async fn get_with_version(&self, id: EntityId) -> Result<MediaItem>;
    async fn list_for_library_path(&self, path_id: EntityId) -> Result<Vec<MediaItem>>;
    async fn find_by_path(&self, path: &str) -> Result<MediaItem>;
    async fn upsert(&self, item: &MediaItem) -> Result<()>;
    /// Explicit deletion independent of media state.
    async fn delete_admin(&self, ids: &[EntityId]) -> Result<u64>;
    /// Delete only selected items still marked as missing at write time.
    async fn delete_selected_trash_admin(&self, ids: &[EntityId]) -> Result<u64>;
    async fn empty_trash_admin(&self) -> Result<u64>;
}
