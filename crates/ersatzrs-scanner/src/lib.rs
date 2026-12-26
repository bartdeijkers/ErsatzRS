#![forbid(unsafe_code)]

//! Discover local media and run scans against the same repository port in
//! the web host and companion process. Keep publication after membership commit.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

use ersatzrs_core::repositories::local_scan::{
    LocalFileKind, LocalLibraryPath, LocalScanRepository,
};
use ersatzrs_domain::{
    classify_extra_video, ExtraVideoClassification, LibraryMediaKind, ScanPlayoutRefresh,
    ScanProgressSink,
};
use ersatzrs_infra::ffprobe::{FfprobeExtractor, FfprobeMediaVersion};
use ersatzrs_infra::local_scan::{acquire, retry_scan, LocalScanProbe};
use ersatzrs_infra::remote_stream::{
    RemoteStreamDefinition, RemoteStreamError, ResolvedRemoteStream,
};
use tracing::warn;

pub use ersatzrs_infra::local_scan::{
    local_television, nfo, remote_stream_playlist, Result, ScannerError,
};

pub mod channel_packages;
#[cfg(test)]
mod date_added_tests;

/// Local scanner binding for the `ffprobe`, add-on and sidecar runtime.
pub type ScanStore = dyn LocalScanRepository<
    Error = ScannerError,
    Probe = LocalScanProbe,
    Remote = (RemoteStreamDefinition, ResolvedRemoteStream),
    RemoteProbe = FfprobeMediaVersion,
    Publication = remote_stream_playlist::PlaylistFileSync,
>;

#[derive(Debug, Clone)]
pub struct LocalScanConfig {
    pub library_id: i64,
    pub ffprobe_path: String,
    /// Refresh unchanged local content, including television season caches.
    pub deep_scan: bool,
    /// Exact acquired durable scan claim. Unmanaged callers cannot persist
    /// managed source observations by reconstructing operation identity.
    pub managed_claim: Option<ersatzrs_core::repositories::ManagedLibraryOperationClaim>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LocalScanReport {
    pub scanned_files: usize,
    pub failed_files: usize,
    pub issues: Vec<String>,
    pub playout_refreshes: Vec<ScanPlayoutRefresh>,
}

/// One pre-enumerated unit of work for the local scanner. Materializing the
/// full work list up front lets the with-progress variant report a true
/// fraction.
enum LocalScanWork {
    MoviePrimary {
        path: PathBuf,
    },
    ExtraVideo {
        path: PathBuf,
        extra: ExtraVideoClassification,
    },
    MusicVideo {
        artist_folder: String,
        file_path: PathBuf,
    },
    RemoteStream {
        path: PathBuf,
    },
    RemoteStreamPlaylist {
        path: PathBuf,
    },
    Generic {
        path: PathBuf,
    },
}

enum LocalScanBucketKind {
    Items(Vec<LocalScanWork>),
    Shows { expected_episodes: usize },
}

struct LocalScanBucket {
    library_path: LocalLibraryPath,
    kind: LocalScanBucketKind,
}

/// Scan a local `ErsatzTV` library path into media database rows.
///
/// # Errors
///
/// Returns an error when the library has no paths, ffprobe fails, or database
/// writes fail.
pub async fn scan_local_library(
    store: &ScanStore,
    config: &LocalScanConfig,
) -> Result<LocalScanReport> {
    scan_local_library_with_progress(store, config, None).await
}

/// Scan a local library while emitting fractional progress to `progress` if
/// provided. Mirrors `scan_local_library` and is the entry point used by the
/// web admin so the libraries page can render a percentage ring.
///
/// Progress is reported as `(files_processed / total_files)` after each item.
/// When `progress` is `None` this is a thin wrapper over the original
/// algorithm.
///
/// # Errors
///
/// Returns an error when the library has no paths, ffprobe fails, or database
/// writes fail.
pub async fn scan_local_library_with_progress(
    store: &ScanStore,
    config: &LocalScanConfig,
    progress: Option<&dyn ScanProgressSink>,
) -> Result<LocalScanReport> {
    retry_scan(|| scan_local_library_with_progress_once(store, config, progress)).await
}

#[allow(
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    reason = "The ordered discovery and scan passes share approximate UI progress counters."
)]
async fn scan_local_library_with_progress_once(
    store: &ScanStore,
    config: &LocalScanConfig,
    progress: Option<&dyn ScanProgressSink>,
) -> Result<LocalScanReport> {
    let paths = store.paths(config.library_id).await?;
    if paths.is_empty() {
        return Err(ScannerError::MissingLibraryPaths(config.library_id));
    }

    // Pre-enumerate files per path so we can report a true fraction. ETV's
    // `LocalFolderScanner` does the same up-front discovery before probing.
    let mut total_items: usize = 0;
    let mut buckets: Vec<LocalScanBucket> = Vec::new();
    for library_path in paths {
        let kind = match library_path.media_kind {
            LibraryMediaKind::Shows => {
                let expected_episodes = local_television::count_episode_files(&library_path.path);
                total_items = total_items.saturating_add(expected_episodes);
                LocalScanBucketKind::Shows { expected_episodes }
            }
            LibraryMediaKind::MusicVideos => {
                let items: Vec<LocalScanWork> = collect_music_video_files(&library_path.path)
                    .into_iter()
                    .map(|(artist_folder, file_path)| LocalScanWork::MusicVideo {
                        artist_folder,
                        file_path,
                    })
                    .collect();
                total_items = total_items.saturating_add(items.len());
                LocalScanBucketKind::Items(items)
            }
            LibraryMediaKind::RemoteStreams => {
                let items = collect_remote_stream_files(&library_path.path);
                total_items = total_items.saturating_add(items.len());
                LocalScanBucketKind::Items(items)
            }
            LibraryMediaKind::Movies => {
                let items = collect_movie_files(&library_path.path);
                total_items = total_items.saturating_add(items.len());
                LocalScanBucketKind::Items(items)
            }
            _ => {
                let items: Vec<LocalScanWork> =
                    collect_scannable_files(&library_path.path, library_path.media_kind)
                        .into_iter()
                        .map(|path| LocalScanWork::Generic { path })
                        .collect();
                total_items = total_items.saturating_add(items.len());
                LocalScanBucketKind::Items(items)
            }
        };
        buckets.push(LocalScanBucket { library_path, kind });
    }

    if let Some(sink) = progress {
        sink.report(0.0);
    }

    let extractor = FfprobeExtractor::new(config.ffprobe_path.clone());
    let mut report = LocalScanReport::default();
    let mut processed: usize = 0;
    for bucket in buckets {
        let library_path = bucket.library_path;
        store
            .prepare_path(&library_path, config.managed_claim.as_ref())
            .await?;
        match bucket.kind {
            LocalScanBucketKind::Items(items) => {
                let mut removed_playlist_definitions = std::collections::BTreeSet::new();
                for work in items {
                    let is_remote_stream = matches!(
                        &work,
                        LocalScanWork::RemoteStream { .. }
                            | LocalScanWork::RemoteStreamPlaylist { .. }
                    );
                    match work {
                        LocalScanWork::ExtraVideo { path, extra } => {
                            let parent_media_item_id =
                                store.extra_parent(&library_path, &extra).await?;
                            let probed =
                                acquire(&extractor, &path, config.managed_claim.as_ref()).await?;
                            store
                                .save_file(
                                    &library_path,
                                    &path,
                                    LocalFileKind::Extra {
                                        sub_kind: &extra.sub_kind,
                                        parent_id: parent_media_item_id,
                                    },
                                    probed,
                                )
                                .await?;
                        }
                        LocalScanWork::MoviePrimary { path } | LocalScanWork::Generic { path } => {
                            let probed =
                                acquire(&extractor, &path, config.managed_claim.as_ref()).await?;
                            store
                                .save_file(&library_path, &path, LocalFileKind::Primary, probed)
                                .await?;
                        }
                        LocalScanWork::MusicVideo {
                            artist_folder,
                            file_path,
                        } => {
                            let artist_id =
                                store.ensure_artist(&library_path, &artist_folder).await?;
                            let artist_dir = Path::new(&library_path.path).join(&artist_folder);
                            let probed =
                                acquire(&extractor, &file_path, config.managed_claim.as_ref())
                                    .await?;
                            store
                                .save_file(
                                    &library_path,
                                    &file_path,
                                    LocalFileKind::MusicVideo {
                                        artist_id,
                                        artist_dir: &artist_dir,
                                    },
                                    probed,
                                )
                                .await?;
                        }
                        LocalScanWork::RemoteStream { ref path }
                            if removed_playlist_definitions.contains(path) => {}
                        LocalScanWork::RemoteStream { path } => {
                            let result = match store
                                .resolve_remote(&path, &config.ffprobe_path)
                                .await
                            {
                                Ok(remote) => {
                                    let resolved = &remote.1;
                                    let probed = if is_managed_remote_stream_definition(&path)
                                        || resolved.liveness
                                            == ersatzrs_domain::RemoteStreamLiveness::Unknown
                                    {
                                        None
                                    } else {
                                        match extractor.extract_remote(resolved).await {
                                            Ok(probed) => Some(probed),
                                            Err(error) => {
                                                warn!(
                                                    error = %error,
                                                    definition = %path
                                                        .strip_prefix(&library_path.path)
                                                        .unwrap_or(&path)
                                                        .display(),
                                                    "remote stream probe failed; persisting definition with configured duration"
                                                );
                                                None
                                            }
                                        }
                                    };
                                    store
                                        .save_remote(&library_path, &path, &remote, probed.as_ref())
                                        .await
                                }
                                Err(error) => Err(error),
                            };
                            if let Err(error) = result {
                                // Keep the last scanned registration on add-on or database
                                // failures. Only a rejected definition needs quarantining here.
                                if matches!(
                                    error,
                                    ScannerError::RemoteStream(RemoteStreamError::Definition(_))
                                ) {
                                    store.quarantine_remote(&path).await?;
                                }
                                report.failed_files += 1;
                                let display_path = path
                                    .strip_prefix(&library_path.path)
                                    .unwrap_or(&path)
                                    .display()
                                    .to_string();
                                report.issues.push(format!("{display_path}: {error}"));
                                warn!(
                                    error = %error,
                                    definition = %display_path,
                                    "remote stream definition scan failed; continuing"
                                );
                            } else {
                                report.scanned_files += 1;
                            }
                        }
                        LocalScanWork::RemoteStreamPlaylist { path } => {
                            match synchronize_remote_stream_playlist_to_boundary(
                                store,
                                config.library_id,
                                &library_path,
                                &path,
                                &config.ffprobe_path,
                                PlaylistSyncBoundary::Published,
                                Some(&mut removed_playlist_definitions),
                            )
                            .await
                            {
                                Ok(playout_refreshes) => {
                                    report.playout_refreshes.extend(playout_refreshes);
                                    report.scanned_files += 1;
                                }
                                Err(error) => {
                                    report.failed_files += 1;
                                    let display_path = path
                                        .strip_prefix(&library_path.path)
                                        .unwrap_or(&path)
                                        .display()
                                        .to_string();
                                    report.issues.push(format!("{display_path}: {error}"));
                                    warn!(
                                        error = %error,
                                        manifest = %display_path,
                                        "remote stream playlist validation failed; continuing"
                                    );
                                }
                            }
                        }
                    }
                    if !is_remote_stream {
                        report.scanned_files += 1;
                    }
                    processed += 1;
                    if let Some(sink) = progress {
                        if total_items > 0 {
                            sink.report(processed as f32 / total_items as f32);
                        }
                    }
                }
            }
            LocalScanBucketKind::Shows { expected_episodes } => {
                let mut local_processed = 0usize;
                let scanned = store
                    .sync_shows(
                        &library_path,
                        &config.ffprobe_path,
                        config.managed_claim.as_ref(),
                        config.deep_scan,
                        &mut |count| {
                            local_processed += count;
                            if let Some(sink) = progress {
                                if total_items > 0 {
                                    let done = processed.saturating_add(local_processed);
                                    sink.report(done as f32 / total_items as f32);
                                }
                            }
                        },
                    )
                    .await?;
                report.scanned_files = report.scanned_files.saturating_add(scanned);
                processed = processed.saturating_add(expected_episodes.max(scanned));
            }
        }
        store.finish_path(&library_path).await?;
    }
    store
        .finish_library(
            config.library_id,
            report.failed_files == 0,
            config.managed_claim.as_ref(),
        )
        .await?;
    if let Some(sink) = progress {
        sink.report(1.0);
    }
    let mut refreshes = BTreeMap::new();
    for refresh in std::mem::take(&mut report.playout_refreshes) {
        refreshes
            .entry(refresh.playout_id)
            .and_modify(|reason: &mut ersatzrs_domain::ScanPlayoutRefreshReason| {
                *reason = reason.merge(refresh.reason);
            })
            .or_insert(refresh.reason);
    }
    report.playout_refreshes = refreshes
        .into_iter()
        .map(|(playout_id, reason)| ScanPlayoutRefresh { playout_id, reason })
        .collect();
    Ok(report)
}

/// Walks the music-video library root and yields `(artist_folder, file_path)`
/// pairs for each scannable video file, where `artist_folder` is the
/// top-level directory under the library root that owns the file.
///
/// Mirrors `ErsatzTV`'s per-artist sub-folder layout: each immediate
/// subdirectory of the library path is treated as one artist, matching
/// `MusicVideoFolderScanner.ListSubdirectories` behavior.
fn collect_music_video_files(root: &str) -> Vec<(String, PathBuf)> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return files;
    };
    let mut artist_folders: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    artist_folders.sort();
    for artist_folder in artist_folders {
        if !artist_folder.is_dir() {
            continue;
        }
        let artist_name = artist_folder
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or_default()
            .to_owned();
        if artist_name.starts_with('.') {
            continue;
        }
        let mut queue = VecDeque::from([artist_folder.clone()]);
        let mut artist_files = Vec::new();
        while let Some(path) = queue.pop_front() {
            let Ok(entries) = std::fs::read_dir(&path) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    queue.push_back(path);
                } else if is_scannable_for_kind(&path, LibraryMediaKind::MusicVideos) {
                    artist_files.push(path);
                }
            }
        }
        artist_files.sort();
        for file_path in artist_files {
            files.push((artist_name.clone(), file_path));
        }
    }
    files
}

/// Walks the remote-stream library root and distinguishes playlist manifests
/// from ordinary `.yml`/`.yaml` definitions before strict definition parsing.
fn collect_remote_stream_files(root: &str) -> Vec<LocalScanWork> {
    let mut files = Vec::new();
    let mut queue = VecDeque::from([PathBuf::from(root)]);
    while let Some(path) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.starts_with('.'))
                {
                    continue;
                }
                queue.push_back(path);
                continue;
            }
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .map(str::to_ascii_lowercase);
            let is_dot_underscore = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("._"));
            if !is_dot_underscore && matches!(extension.as_deref(), Some("yml" | "yaml")) {
                if remote_stream_playlist::is_playlist_manifest(&path) {
                    files.push(LocalScanWork::RemoteStreamPlaylist { path });
                } else {
                    files.push(LocalScanWork::RemoteStream { path });
                }
            }
        }
    }
    files.sort_by(|left, right| {
        let class = |work: &LocalScanWork| match work {
            LocalScanWork::RemoteStreamPlaylist { .. } => 0_u8,
            LocalScanWork::RemoteStream { .. } => 1_u8,
            _ => 2_u8,
        };
        class(left)
            .cmp(&class(right))
            .then_with(|| work_path(left).cmp(work_path(right)))
    });
    files
}

fn collect_movie_files(root: &str) -> Vec<LocalScanWork> {
    let mut primary_files = Vec::new();
    let mut extra_files = Vec::new();
    let mut queue = VecDeque::from([PathBuf::from(root)]);

    while let Some(path) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                queue.push_back(path);
            } else if is_scannable_for_kind(&path, LibraryMediaKind::Movies) {
                if let Some(extra) = classify_extra_video(Path::new(root), &path) {
                    extra_files.push(LocalScanWork::ExtraVideo { path, extra });
                } else {
                    primary_files.push(LocalScanWork::MoviePrimary { path });
                }
            }
        }
    }

    primary_files.sort_by(|left, right| work_path(left).cmp(work_path(right)));
    extra_files.sort_by(|left, right| work_path(left).cmp(work_path(right)));
    primary_files.extend(extra_files);
    primary_files
}

fn work_path(work: &LocalScanWork) -> &Path {
    match work {
        LocalScanWork::MoviePrimary { path }
        | LocalScanWork::ExtraVideo { path, .. }
        | LocalScanWork::RemoteStream { path }
        | LocalScanWork::RemoteStreamPlaylist { path }
        | LocalScanWork::Generic { path } => path,
        LocalScanWork::MusicVideo { file_path, .. } => file_path,
    }
}

fn collect_scannable_files(root: &str, media_kind: LibraryMediaKind) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut queue = VecDeque::from([PathBuf::from(root)]);

    while let Some(path) = queue.pop_front() {
        let Ok(entries) = std::fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                queue.push_back(path);
            } else if is_scannable_for_kind(&path, media_kind) {
                files.push(path);
            }
        }
    }

    files.sort();
    files
}

fn is_scannable_for_kind(path: &Path, media_kind: LibraryMediaKind) -> bool {
    if path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("._"))
    {
        return false;
    }

    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);

    matches!(
        (media_kind, extension.as_deref()),
        (
            LibraryMediaKind::Movies
                | LibraryMediaKind::OtherVideos
                | LibraryMediaKind::MusicVideos,
            Some(
                "mp4"
                    | "mkv"
                    | "avi"
                    | "mov"
                    | "m4v"
                    | "webm"
                    | "ts"
                    | "mts"
                    | "m2ts"
                    | "m2t"
                    | "mpeg"
                    | "mpg"
            )
        ) | (
            LibraryMediaKind::Songs,
            Some("mp3" | "flac" | "m4a" | "aac" | "ogg" | "opus" | "wav")
        ) | (
            LibraryMediaKind::Images,
            Some("jpg" | "jpeg" | "png" | "webp")
        )
    )
}

fn is_managed_remote_stream_definition(path: &Path) -> bool {
    const HEADER: &str = "# Generated by ErsatzRS from a Remote Stream playlist manifest.";
    std::fs::read_to_string(path).is_ok_and(|value| value.starts_with(HEADER))
}

#[cfg(test)]
async fn synchronize_remote_stream_playlist(
    store: &ScanStore,
    library_id: i64,
    library_path: &LocalLibraryPath,
    path: &Path,
    ffprobe_path: &str,
) -> Result<Vec<ScanPlayoutRefresh>> {
    synchronize_remote_stream_playlist_to_boundary(
        store,
        library_id,
        library_path,
        path,
        ffprobe_path,
        PlaylistSyncBoundary::Published,
        None,
    )
    .await
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlaylistSyncBoundary {
    Published,
    #[cfg(test)]
    DatabaseCommitted,
}

async fn synchronize_remote_stream_playlist_to_boundary(
    store: &ScanStore,
    library_id: i64,
    library_path: &LocalLibraryPath,
    path: &Path,
    ffprobe_path: &str,
    boundary: PlaylistSyncBoundary,
    removed_definitions: Option<&mut std::collections::BTreeSet<PathBuf>>,
) -> Result<Vec<ScanPlayoutRefresh>> {
    let resolution_generation = store.begin_playlist(library_id).await?;

    let result = async {
        let yaml =
            std::fs::read(path).map_err(|source| ScannerError::RemoteStreamPlaylistRead {
                path: path.display().to_string(),
                source,
            })?;
        let committed = store
            .commit_playlist(library_id, library_path, path, &yaml, ffprobe_path)
            .await?;
        let sync = committed.publication;
        let refreshes = committed.refreshes;
        #[cfg(test)]
        if boundary == PlaylistSyncBoundary::DatabaseCommitted {
            return Ok(refreshes);
        }
        #[cfg(not(test))]
        let _ = boundary;
        sync.publish_sidecar()?;
        store
            .complete_playlist(library_id, resolution_generation, committed.reason)
            .await?;
        // Discovery predates manifest synchronization. Suppress only queued
        // paths successfully removed under this manifest's ownership policy.
        // Retained definitions still follow their ordinary scan/probe path.
        if let Some(removed) = removed_definitions {
            removed.extend(sync.removed_definition_paths);
        }
        Ok::<_, ScannerError>(refreshes)
    }
    .await;

    match result {
        Ok(refreshes) => Ok(refreshes),
        Err(error) => {
            if let Err(state_error) = store
                .fail_playlist(library_id, resolution_generation, &error.to_string())
                .await
            {
                warn!(
                    library_id,
                    error = %state_error,
                    "failed to retain scan refresh resolution failure"
                );
            }
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests;
