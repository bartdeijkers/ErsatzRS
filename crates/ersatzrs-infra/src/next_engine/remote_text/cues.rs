//! Timed text for one remote occurrence, extracted only from its closed windows.
//! The segment muxer resets timestamps and writes a cue to the window in which
//! it starts, even when its end lies several windows later.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};

use ersatzrs_core::repositories::Result;
use ersatzrs_domain::MediaPlaybackTimeline;
use tokio::{io::AsyncReadExt as _, process::Command, sync::oneshot, time::Instant};

use super::unavailable;
use crate::{
    ffprobe::local_cleanup_scope::{self, OwnerGuard},
    managed_process::ManagedProcess,
    subtitles::map_srt_through_timeline,
};

// Bound both the extraction and the combination with earlier, still-active cues.
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_TIMESTAMP_MS: u64 = i64::MAX.unsigned_abs();

#[derive(Default)]
pub(super) struct Cues {
    // The remaining SRT has time zero at the end of the last delivered window.
    origin_ms: u64,
    remaining: String,
}

impl Cues {
    pub(super) async fn sidecar(
        &mut self,
        ffmpeg: &Path,
        segment: &Path,
        start_ms: u64,
        end_ms: u64,
        deadline: Instant,
    ) -> Result<Option<PathBuf>> {
        if start_ms < self.origin_ms || start_ms >= end_ms || Instant::now() >= deadline {
            return Err(unavailable());
        }
        let text = extract(ffmpeg, segment, deadline).await?;
        let (current, next) = self.split(&text, start_ms, end_ms)?;
        let path = if current.is_empty() {
            None
        } else {
            // The session owns this directory. Only expose the path after a
            // complete write, and advance the carry only on successful delivery.
            let path = segment.with_extension("srt");
            tokio::time::timeout_at(deadline, tokio::fs::write(&path, current))
                .await
                .map_err(|_| unavailable())?
                .map_err(|_| unavailable())?;
            Some(path)
        };
        *self = next;
        Ok(path)
    }

    fn split(&self, text: &str, start_ms: u64, end_ms: u64) -> Result<(String, Self)> {
        let skip = start_ms
            .checked_sub(self.origin_ms)
            .ok_or_else(unavailable)?;
        let width = end_ms.checked_sub(start_ms).ok_or_else(unavailable)?;
        if width == 0 || width >= MAX_TIMESTAMP_MS || text.contains('\0') {
            return Err(unavailable());
        }
        let mut combined = if skip == 0 {
            self.remaining.clone()
        } else {
            clip(&self.remaining, skip..MAX_TIMESTAMP_MS)?
        };
        if text.len() > MAX_TEXT_BYTES.saturating_sub(combined.len()) {
            return Err(unavailable());
        }
        combined.push_str(text);
        // The shared mapper validates all cues, orders overlaps, renumbers
        // blocks and rebases each half-open intersection to its own zero.
        let current = clip(&combined, 0..width)?;
        let remaining = clip(&combined, width..MAX_TIMESTAMP_MS)?;
        Ok((
            current,
            Self {
                origin_ms: end_ms,
                remaining,
            },
        ))
    }
}

fn clip(text: &str, range: Range<u64>) -> Result<String> {
    if text.is_empty() {
        return Ok(String::new());
    }
    let timeline =
        MediaPlaybackTimeline::from_exclusions(range.end, range, &[]).map_err(|_| unavailable())?;
    map_srt_through_timeline(text, &timeline, MAX_TEXT_BYTES).map_err(|_| unavailable())
}

async fn extract(ffmpeg: &Path, segment: &Path, deadline: Instant) -> Result<String> {
    // The ingest already selected exactly one text track and normalized it
    // to SubRip. Keep the segment's clock even when audio starts before zero.
    let mut command = Command::new(ffmpeg);
    command
        .args([
            "-nostdin", "-v", "error", "-xerror", "-copyts", "-f", "matroska", "-i",
        ])
        .arg(segment)
        .args(["-map", "0:s:0", "-c:s", "copy", "-f", "srt", "pipe:1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // A callback can disappear while FFmpeg is blocked. Register before
    // spawning so the stream cannot release its files before cleanup finishes.
    let owner = local_cleanup_scope::register_current()
        .map_err(|_| unavailable())?
        .ok_or_else(unavailable)?;
    let (mut reply, receive) = oneshot::channel();
    tokio::spawn(async move {
        let result = capture(command, deadline, owner, &mut reply).await;
        let _ = reply.send(result);
    });
    receive.await.map_err(|_| unavailable())?
}

async fn capture(
    command: Command,
    deadline: Instant,
    owner: OwnerGuard,
    reply: &mut oneshot::Sender<Result<String>>,
) -> Result<String> {
    if reply.is_closed() || owner.cancellation_requested() || Instant::now() >= deadline {
        owner.complete(true);
        return Err(unavailable());
    }
    let Ok(mut child) = ManagedProcess::spawn(command) else {
        owner.complete(true);
        return Err(unavailable());
    };
    let mut bytes = Vec::new();
    let result = tokio::select! {
        biased;
        () = reply.closed() => Err(unavailable()),
        () = owner.cancelled() => Err(unavailable()),
        () = tokio::time::sleep_until(deadline) => Err(unavailable()),
        result = async {
            child.take_stdout().ok_or_else(unavailable)?
                .take(MAX_TEXT_BYTES as u64 + 1)
                .read_to_end(&mut bytes)
                .await
                .map_err(|_| unavailable())?;
            if bytes.len() > MAX_TEXT_BYTES {
                return Err(unavailable());
            }
            child.wait().await.map_err(|_| unavailable())
        } => result,
    };
    match result {
        Ok(status) => {
            owner.complete(true);
            if !status.success() {
                return Err(unavailable());
            }
            String::from_utf8(bytes).map_err(|_| unavailable())
        }
        Err(error) => {
            // Cleanup has a fresh budget even if the callback has timed out.
            let stopped = tokio::time::timeout(Duration::from_secs(5), child.kill()).await;
            owner.complete(matches!(stopped, Ok(Ok(()))));
            Err(error)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // This fixture uses a POSIX script and PID check. The managed owner is
    // shared by all targets, including the Windows job implementation.
    #[cfg(unix)]
    #[tokio::test]
    async fn blocked_extraction_is_reaped_on_callback_drop_or_scope_close() {
        use crate::ffprobe::LocalProbeCleanupScope;
        use std::os::unix::fs::PermissionsExt as _;
        use tokio::time::{sleep, timeout};

        for drop_callback in [true, false] {
            let directory = tempfile::tempdir().unwrap();
            let script = directory.path().join("extract");
            let pid_file = script.with_extension("pid");
            std::fs::write(
                &script,
                r#"#!/bin/sh
printf '%s' "$$" > "$0.pid"
exec sleep 30
"#,
            )
            .unwrap();
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
            let scope = LocalProbeCleanupScope::new();
            let caller_scope = scope.clone();
            let caller = tokio::spawn(async move {
                caller_scope
                    .scope(extract(
                        &script,
                        Path::new("fixture.mkv"),
                        Instant::now() + Duration::from_secs(30),
                    ))
                    .await
            });
            let pid = timeout(Duration::from_secs(5), async {
                loop {
                    if let Some(pid) = std::fs::read_to_string(&pid_file)
                        .ok()
                        .and_then(|s| s.parse().ok())
                    {
                        break nix::unistd::Pid::from_raw(pid);
                    }
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap();
            assert_eq!(scope.cleanup_status(), Ok(false));
            if drop_callback {
                caller.abort();
                assert!(caller.await.unwrap_err().is_cancelled());
            } else {
                scope.close();
                assert!(timeout(Duration::from_secs(8), caller)
                    .await
                    .unwrap()
                    .unwrap()
                    .is_err());
            }
            timeout(Duration::from_secs(8), scope.wait_cleanup())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                nix::sys::signal::kill(pid, None),
                Err(nix::errno::Errno::ESRCH)
            );
            scope.close();
        }
    }

    #[test]
    fn spanning_cue_survives_quiet_windows_and_overlapping_new_text() {
        let (first, cues) = Cues::default()
            .split(
                "7\r\n00:00:01,250 --> 00:00:08,001\r\nÉén\r\n東京\r\n",
                0,
                3_000,
            )
            .unwrap();
        assert_eq!(first, "1\n00:00:01,250 --> 00:00:03,000\nÉén\n東京\n\n");
        let (second, cues) = cues.split("", 3_000, 6_000).unwrap();
        assert_eq!(second, "1\n00:00:00,000 --> 00:00:03,000\nÉén\n東京\n\n");
        let (third, cues) = cues
            .split("1\n00:00:00,250 --> 00:00:03,000\nاثنان\n\n", 6_000, 9_000)
            .unwrap();
        assert_eq!(third, "1\n00:00:00,000 --> 00:00:02,001\nÉén\n東京\n\n2\n00:00:00,250 --> 00:00:03,000\nاثنان\n\n");
        assert!(cues.split("", 9_000, 12_000).unwrap().0.is_empty());
    }

    #[test]
    fn boundary_cue_starts_in_next_window_and_gaps_advance_its_clock() {
        let (first, cues) = Cues::default()
            .split("1\n00:00:01,000 --> 00:00:02,000\nLate\n", 8_000, 9_000)
            .unwrap();
        assert!(first.is_empty());
        let (second, _) = cues.split("", 9_100, 11_000).unwrap();
        assert_eq!(second, "1\n00:00:00,000 --> 00:00:00,900\nLate\n\n");
    }

    #[test]
    fn invalid_or_oversized_input_cannot_replace_the_carry() {
        let (_, cues) = Cues::default()
            .split("1\n00:00:00,000 --> 00:00:02,000\nValid\n", 0, 1_000)
            .unwrap();
        assert!(cues.split("", 999, 2_000).is_err());
        assert!(cues.split("", 1_000, 1_000).is_err());
        assert!(cues.split("bad\n", 1_000, 2_000).is_err());
        assert!(cues
            .split(&"a".repeat(MAX_TEXT_BYTES), 1_000, 2_000)
            .is_err());
        assert!(cues.split("", 1_000, 2_000).unwrap().0.contains("Valid"));
    }
}
