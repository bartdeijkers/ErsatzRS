//! Native `FFmpeg` publishes `live.m3u8` by atomic replacement. Watch its parent,
//! since a watch on the file itself would follow the old file after a rename.
//! This is an optional wakeup only, never evidence that a playlist is usable.
use std::path::PathBuf;
use std::time::Instant;

use notify::{Event, EventKind, RecursiveMode, Watcher};
use tokio::sync::watch;

pub(super) struct PlaylistWatch {
    stop: tokio::sync::oneshot::Sender<()>,
    task: tokio::task::JoinHandle<()>,
}

impl PlaylistWatch {
    pub(super) async fn shutdown(self) {
        let _ = self.stop.send(());
        let _ = self.task.await;
    }
}

pub(super) fn watch_playlist(
    directory: PathBuf,
    changes: watch::Sender<()>,
    deadline: Instant,
) -> PlaylistWatch {
    let (stop, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let signal = changes.clone();
        let watcher = tokio::task::spawn_blocking(move || {
            let mut watcher = notify::recommended_watcher(move |result: notify::Result<Event>| {
                if let Ok(event) = result {
                    if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
                        && event.paths.iter().any(|path| path.ends_with("live.m3u8"))
                    {
                        signal.send_replace(());
                    }
                }
            })
            .ok()?;
            watcher
                .watch(&directory, RecursiveMode::NonRecursive)
                .ok()?;
            Some((watcher, directory))
        })
        .await;
        if let Ok(Some((mut watcher, directory))) = watcher {
            // Cover a rename during installation. A single subscription is
            // shared by all pending masters of this worker generation.
            changes.send_replace(());
            tokio::select! {
                _ = stopped => {},
                () = changes.closed() => {},
                () = tokio::time::sleep_until(deadline.into()) => {},
            }
            // Explicit unwatch releases the Windows directory handle before
            // this worker removes its files and a successor reuses the path.
            let _ = tokio::task::spawn_blocking(move || {
                let _ = watcher.unwatch(&directory);
            })
            .await;
        }
    });
    PlaylistWatch { stop, task }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn startup_events_wake_on_atomic_playlist_publish_and_end_with_last_waiter() {
        let directory = tempfile::tempdir().unwrap();
        let (changes, mut viewer) = watch::channel(());
        let mut other = changes.subscribe();
        let watch = watch_playlist(
            directory.path().to_owned(),
            changes,
            Instant::now() + Duration::from_secs(30),
        );
        let next = |mut viewer: watch::Receiver<()>| async move {
            tokio::time::timeout(Duration::from_secs(5), viewer.changed())
                .await
                .unwrap()
                .unwrap();
            viewer
        };
        viewer = next(viewer).await;
        other = next(other).await;
        let temp = directory.path().join("live.m3u8.tmp");
        tokio::fs::write(&temp, "#EXTM3U").await.unwrap();
        tokio::fs::rename(&temp, directory.path().join("live.m3u8"))
            .await
            .unwrap();
        drop(next(viewer).await);
        drop(next(other).await);
        tokio::time::timeout(Duration::from_secs(5), watch.task)
            .await
            .unwrap()
            .unwrap();
    }

    #[tokio::test]
    async fn startup_watch_stops_before_successor_reuses_the_directory() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("channel");
        for _ in 0..3 {
            tokio::fs::create_dir(&dir).await.unwrap();
            let (changes, mut viewer) = watch::channel(());
            let watch = watch_playlist(
                dir.clone(),
                changes,
                Instant::now() + Duration::from_secs(30),
            );
            tokio::time::timeout(Duration::from_secs(5), viewer.changed())
                .await
                .unwrap()
                .unwrap();
            tokio::time::timeout(Duration::from_secs(5), watch.shutdown())
                .await
                .unwrap();
            tokio::fs::remove_dir(&dir).await.unwrap();
        }
    }
}
