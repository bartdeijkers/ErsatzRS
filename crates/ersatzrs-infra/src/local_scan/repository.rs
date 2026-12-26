use async_trait::async_trait;
use ersatzrs_core::repositories::local_scan::{
    CommittedPlaylist, LocalFileKind, LocalScanRepository,
};
use ersatzrs_core::repositories::ManagedLibraryOperationClaim;
use ersatzrs_domain::{ExtraVideoClassification, LibraryMediaKind, ScanPlayoutRefreshReason};
use ersatzrs_time::Utc;
use std::path::Path;

use super::{retry_scan, LocalLibraryPath, LocalScanProbe, Result, ScannerError};
use crate::db::DbPool;
use crate::ffprobe::{FfprobeExtractor, FfprobeMediaVersion};
use crate::remote_stream::{RemoteStreamDefinition, ResolvedRemoteStream};

/// SQLite adapter shared by the standalone scanner and web host.
pub struct SqliteLocalScanRepository {
    pool: DbPool,
}

impl SqliteLocalScanRepository {
    #[must_use]
    pub fn new(pool: DbPool) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl LocalScanRepository for SqliteLocalScanRepository {
    type Error = ScannerError;
    type Probe = LocalScanProbe;
    type Remote = (RemoteStreamDefinition, ResolvedRemoteStream);
    type RemoteProbe = FfprobeMediaVersion;
    type Publication = super::remote_stream_playlist::PlaylistFileSync;

    async fn paths(&self, library_id: i64) -> Result<Vec<LocalLibraryPath>> {
        super::load_library_paths(&self.pool, library_id).await
    }

    async fn prepare_path(
        &self,
        root: &LocalLibraryPath,
        claim: Option<&ManagedLibraryOperationClaim>,
    ) -> Result<usize> {
        super::local_date_added::backfill(&self.pool, root, claim).await
    }

    async fn extra_parent(
        &self,
        root: &LocalLibraryPath,
        extra: &ExtraVideoClassification,
    ) -> Result<Option<i64>> {
        super::resolve_movie_extra_parent(&self.pool, root, extra).await
    }

    async fn ensure_artist(&self, root: &LocalLibraryPath, folder: &str) -> Result<i64> {
        retry_scan(|| super::upsert_artist_for_folder(&self.pool, root, folder)).await
    }

    async fn save_file(
        &self,
        root: &LocalLibraryPath,
        path: &Path,
        kind: LocalFileKind<'_>,
        probe: Self::Probe,
    ) -> Result<()> {
        // Every attempt gets a fresh write marker but the same source handle and claim.
        retry_scan(|| async {
            match &kind {
                LocalFileKind::Primary => {
                    super::upsert_local_file(&self.pool, root, path, probe.clone()).await
                }
                LocalFileKind::Extra {
                    sub_kind,
                    parent_id,
                } => super::upsert_local_extra_video(
                    &self.pool,
                    root,
                    path,
                    probe.clone(),
                    sub_kind,
                    *parent_id,
                )
                .await
                .map(|_| ()),
                LocalFileKind::MusicVideo {
                    artist_id,
                    artist_dir,
                } => {
                    super::upsert_local_music_video(
                        &self.pool,
                        root,
                        *artist_id,
                        artist_dir,
                        path,
                        probe.clone(),
                    )
                    .await
                }
            }
        })
        .await
    }

    async fn sync_shows(
        &self,
        root: &LocalLibraryPath,
        ffprobe: &str,
        claim: Option<&ManagedLibraryOperationClaim>,
        deep: bool,
        on_episode: &mut (dyn FnMut(usize) + Send),
    ) -> Result<usize> {
        super::local_television::sync_local_show_library(
            &self.pool,
            root,
            &FfprobeExtractor::new(ffprobe.to_owned()),
            claim,
            deep,
            on_episode,
        )
        .await
    }

    async fn resolve_remote(&self, path: &Path, ffprobe: &str) -> Result<Self::Remote> {
        super::load_remote_stream_definition(&self.pool, path, ffprobe).await
    }

    async fn save_remote(
        &self,
        root: &LocalLibraryPath,
        path: &Path,
        remote: &Self::Remote,
        probe: Option<&Self::RemoteProbe>,
    ) -> Result<()> {
        retry_scan(|| {
            super::upsert_local_remote_stream(&self.pool, root, path, &remote.0, &remote.1, probe)
        })
        .await
        .map(|_| ())
    }

    async fn quarantine_remote(&self, path: &Path) -> Result<()> {
        retry_scan(|| super::flag_invalid_remote_stream(&self.pool, path)).await
    }

    async fn begin_playlist(&self, library_id: i64) -> Result<i64> {
        Ok(crate::scan_refresh::begin_resolution(
            &self.pool,
            library_id,
            ScanPlayoutRefreshReason::RemoteStreamMembershipMixed,
        )
        .await?)
    }

    async fn commit_playlist(
        &self,
        library_id: i64,
        root: &LocalLibraryPath,
        path: &Path,
        yaml: &[u8],
        ffprobe: &str,
    ) -> Result<CommittedPlaylist<Self::Publication>> {
        super::commit_playlist(&self.pool, library_id, root, path, yaml, ffprobe).await
    }

    async fn complete_playlist(
        &self,
        library_id: i64,
        generation: i64,
        reason: ScanPlayoutRefreshReason,
    ) -> Result<()> {
        super::complete_scan_refresh_resolution(&self.pool, library_id, generation, reason).await
    }

    async fn fail_playlist(&self, library_id: i64, generation: i64, message: &str) -> Result<()> {
        Ok(
            crate::scan_refresh::fail_resolution(&self.pool, library_id, generation, message)
                .await?,
        )
    }

    async fn finish_path(&self, root: &LocalLibraryPath) -> Result<()> {
        let pool = &self.pool;
        // Trailing pass: flag items whose backing file disappeared since the
        // last scan, mirroring ErsatzTV's per-FolderScanner FlagFileNotFound.
        retry_scan(|| async { super::flag_missing_local_files(pool, root.id).await }).await?;
        retry_scan(|| async { super::link_alternate_versions_for_library_path(pool, root).await })
            .await?;
        if root.media_kind == LibraryMediaKind::MusicVideos {
            retry_scan(|| async { super::delete_empty_artists(pool, root.id).await }).await?;
        }
        let now = Utc::now();
        retry_scan(|| async { super::update_library_path_scan(pool, root.id, now).await }).await?;

        Ok(())
    }

    async fn finish_library(
        &self,
        library_id: i64,
        successful: bool,
        claim: Option<&ManagedLibraryOperationClaim>,
    ) -> Result<()> {
        retry_scan(|| super::finish_library_scan(&self.pool, library_id, successful, claim)).await
    }
}
