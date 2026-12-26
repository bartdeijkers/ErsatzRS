//! Local scan storage boundary. Probe and publication handles stay opaque so
//! implementations can retain the original source and staged sidecar until commit.
use super::ManagedLibraryOperationClaim;
use async_trait::async_trait;
use ersatzrs_domain::{
    ExtraVideoClassification, LibraryMediaKind, ScanPlayoutRefresh, ScanPlayoutRefreshReason,
};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct LocalLibraryPath {
    pub id: i64,
    pub path: String,
    pub media_kind: LibraryMediaKind,
}

/// A leaf mutation, including its already resolved parent when applicable.
pub enum LocalFileKind<'a> {
    Primary,
    Extra {
        sub_kind: &'a str,
        parent_id: Option<i64>,
    },
    MusicVideo {
        artist_id: i64,
        artist_dir: &'a Path,
    },
}

/// Membership and refresh intent have committed. Publication still has to succeed
/// before the resolution can be completed and removed paths can be skipped.
#[must_use]
pub struct CommittedPlaylist<P> {
    pub publication: P,
    pub refreshes: Vec<ScanPlayoutRefresh>,
    pub reason: ScanPlayoutRefreshReason,
}

/// The scanner orders work. The repository owns atomic writes, claim checks
/// and contention handling. Failed attempts must not reuse mutable write state.
#[async_trait]
pub trait LocalScanRepository: Send + Sync {
    type Error;
    type Probe;
    type Remote;
    type RemoteProbe;
    type Publication;
    async fn paths(&self, library_id: i64) -> Result<Vec<LocalLibraryPath>, Self::Error>;
    async fn prepare_path(
        &self,
        root: &LocalLibraryPath,
        claim: Option<&ManagedLibraryOperationClaim>,
    ) -> Result<usize, Self::Error>;
    async fn extra_parent(
        &self,
        root: &LocalLibraryPath,
        extra: &ExtraVideoClassification,
    ) -> Result<Option<i64>, Self::Error>;
    async fn ensure_artist(
        &self,
        root: &LocalLibraryPath,
        folder: &str,
    ) -> Result<i64, Self::Error>;
    async fn save_file(
        &self,
        root: &LocalLibraryPath,
        path: &Path,
        kind: LocalFileKind<'_>,
        probe: Self::Probe,
    ) -> Result<(), Self::Error>;
    async fn sync_shows(
        &self,
        root: &LocalLibraryPath,
        ffprobe: &str,
        claim: Option<&ManagedLibraryOperationClaim>,
        deep: bool,
        on_episode: &mut (dyn FnMut(usize) + Send),
    ) -> Result<usize, Self::Error>;
    async fn resolve_remote(&self, path: &Path, ffprobe: &str)
        -> Result<Self::Remote, Self::Error>;
    async fn save_remote(
        &self,
        root: &LocalLibraryPath,
        path: &Path,
        remote: &Self::Remote,
        probe: Option<&Self::RemoteProbe>,
    ) -> Result<(), Self::Error>;
    async fn quarantine_remote(&self, path: &Path) -> Result<(), Self::Error>;
    async fn begin_playlist(&self, library_id: i64) -> Result<i64, Self::Error>;
    async fn commit_playlist(
        &self,
        library_id: i64,
        root: &LocalLibraryPath,
        path: &Path,
        yaml: &[u8],
        ffprobe: &str,
    ) -> Result<CommittedPlaylist<Self::Publication>, Self::Error>;
    async fn complete_playlist(
        &self,
        library_id: i64,
        generation: i64,
        reason: ScanPlayoutRefreshReason,
    ) -> Result<(), Self::Error>;
    async fn fail_playlist(
        &self,
        library_id: i64,
        generation: i64,
        message: &str,
    ) -> Result<(), Self::Error>;
    async fn finish_path(&self, root: &LocalLibraryPath) -> Result<(), Self::Error>;
    async fn finish_library(
        &self,
        library_id: i64,
        successful: bool,
        claim: Option<&ManagedLibraryOperationClaim>,
    ) -> Result<(), Self::Error>;
}
