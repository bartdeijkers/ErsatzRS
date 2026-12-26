//! Use one managed `FFmpeg` demuxer. Only completed Matroska files named by
//! the segment muxer's CSV pipe are readable. The worker never sees the URL.
use super::{cues::Cues, unavailable, Input, Source, Window};
use crate::{managed_process::ManagedProcess, remote_stream::RemoteStreamError};
use ersatzrs_core::repositories::Result;
use futures_util::{
    future::{BoxFuture, Shared},
    FutureExt as _,
};
use std::{path::Path, process::Stdio, time::Duration};
use tokio::{
    io::{AsyncBufReadExt as _, BufReader, Lines},
    process::{ChildStdout, Command},
    sync::watch,
    time::{timeout, Instant},
};

const MAX_SPOOL_BYTES: u64 = 256 * 1024 * 1024;
const MAX_FILES: usize = 16;

pub(super) struct Stream {
    directory: tempfile::TempDir,
    records: Lines<BufReader<ChildStdout>>,
    cancel: watch::Sender<bool>,
    owner: Shared<BoxFuture<'static, bool>>,
    sequence: u64,
    previous_end: Option<u64>,
    pub(super) helpers: crate::ffprobe::LocalProbeCleanupScope,
    cues: Cues,
    audio: bool,
    skip: u64,
}

pub(super) struct Cancel(Option<watch::Sender<bool>>);
impl Cancel {
    pub(super) fn disarm(&mut self) {
        self.0 = None;
    }
}
impl Drop for Cancel {
    fn drop(&mut self) {
        if let Some(tx) = self.0.take() {
            tx.send_replace(true);
        }
    }
}

impl Stream {
    pub(super) fn start(
        ffmpeg: &Path,
        input: Input,
        remaining: ersatzrs_time::Duration,
    ) -> Result<Self> {
        let directory = private_directory()?;
        let (source, video, audio, text) = input;
        let mut command = Command::new(ffmpeg);
        command
            .current_dir(directory.path())
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .args([
                "-nostdin",
                "-loglevel",
                "error",
                "-xerror",
                "-analyzeduration",
                "2000000",
                "-readrate",
                "1",
            ]);
        let (uri, skip) = source_options(&mut command, source)?;
        let duration = remaining.to_std().map_err(|_| unavailable())?;
        let read = duration
            .checked_add(Duration::from_millis(skip))
            .ok_or_else(unavailable)?;
        command
            .arg("-readrate_initial_burst")
            .arg((skip / 1000 + 8).to_string())
            .arg("-i")
            .arg(uri)
            .arg("-map")
            .arg(format!("0:{video}"));
        if let Some(index) = audio {
            command.arg("-map").arg(format!("0:{index}"));
        }
        command
            .arg("-map")
            .arg(format!("0:{text}"))
            .arg("-t")
            .arg(ersatzrs_ffmpeg::format_time_limit(read))
            .args([
                "-c",
                "copy",
                "-c:s",
                "srt",
                "-f",
                "segment",
                "-segment_time",
                "4",
                "-reset_timestamps",
                "1",
                "-max_interleave_delta",
                "500000",
                "-segment_list_type",
                "csv",
                "-segment_list",
                "pipe:1",
                "%d.mkv",
            ]);
        let mut child = ManagedProcess::spawn(command).map_err(|_| unavailable())?;
        let records = BufReader::new(child.take_stdout().ok_or_else(unavailable)?).lines();
        let (cancel, rx) = watch::channel(false);
        let path = directory.path().to_owned();
        let owner = tokio::spawn(async move { supervise(child, rx, &path, duration).await });
        Ok(Self {
            directory,
            records,
            cancel,
            owner: async move { owner.await.unwrap_or(false) }.boxed().shared(),
            sequence: 0,
            previous_end: None,
            helpers: crate::ffprobe::LocalProbeCleanupScope::new(),
            cues: Cues::default(),
            audio: audio.is_some(),
            skip,
        })
    }

    pub(super) fn cancel_on_drop(&self) -> Cancel {
        Cancel(Some(self.cancel.clone()))
    }

    pub(super) async fn window(&mut self, ffmpeg: &Path, deadline: Instant) -> Result<Window> {
        loop {
            if *self.cancel.borrow() {
                return Err(unavailable());
            }
            if self.sequence > 0 {
                let previous = self
                    .directory
                    .path()
                    .join(format!("{}.mkv", self.sequence - 1));
                tokio::fs::remove_file(&previous)
                    .await
                    .map_err(|_| unavailable())?;
                if let Err(e) = tokio::fs::remove_file(previous.with_extension("srt")).await {
                    if e.kind() != std::io::ErrorKind::NotFound {
                        return Err(unavailable());
                    }
                }
            }
            let record = self
                .records
                .next_line()
                .await
                .map_err(|_| unavailable())?
                .ok_or_else(unavailable)?;
            let (start, end) = bounds(&record, self.sequence, self.previous_end)?;
            let video = self.directory.path().join(format!("{}.mkv", self.sequence));
            let subtitle = self
                .helpers
                .scope(self.cues.sidecar(ffmpeg, &video, start, end, deadline))
                .await?;
            self.previous_end = Some(end);
            self.sequence += 1;
            // A finite producer without a seek command still has just one
            // claim. Discard elapsed windows, keeping any crossing cues.
            if end > self.skip {
                return Ok(Window {
                    video,
                    subtitle,
                    audio: self.audio,
                    start_ms: self.skip.saturating_sub(start),
                    end_ms: end - start,
                });
            }
        }
    }

    pub(super) async fn shutdown(&mut self) -> std::result::Result<(), RemoteStreamError> {
        self.cancel.send_replace(true);
        // A failed rollover must also fail the eventual session shutdown.
        self.helpers.close();
        let (confirmed, helpers) = tokio::join!(self.owner.clone(), self.helpers.wait_cleanup());
        if !confirmed || helpers.is_err() {
            return Err(RemoteStreamError::PreparedTerminationUnconfirmed);
        }
        Ok(())
    }
}

fn private_directory() -> Result<tempfile::TempDir> {
    let mut builder = tempfile::Builder::new();
    builder.prefix("next-text-");
    // Unix can share the temp root across accounts. Windows inherits the
    // profile temp directory's ACL and has no Unix mode bits.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    builder.tempdir().map_err(|_| unavailable())
}

fn bounds(record: &str, sequence: u64, previous_end: Option<u64>) -> Result<(u64, u64)> {
    let mut fields = record.split(',');
    if fields.next() != Some(format!("{sequence}.mkv").as_str()) {
        return Err(unavailable());
    }
    let mut timestamp = || {
        fields
            .next()
            .and_then(|field| field.parse::<f64>().ok())
            .and_then(|seconds| Duration::try_from_secs_f64(seconds).ok())
            .and_then(|d| u64::try_from(d.as_millis()).ok())
            .ok_or_else(unavailable)
    };
    let reported = timestamp()?;
    // The muxer rounds the last packet duration and the following keyframe
    // independently. Use a single shared edge without accumulating drift.
    let start = previous_end.unwrap_or(reported);
    if reported.abs_diff(start) > 1 {
        return Err(unavailable());
    }
    let end = timestamp()?;
    if end <= start || fields.next().is_some() {
        return Err(unavailable());
    }
    Ok((start, end))
}

async fn supervise(
    mut child: ManagedProcess,
    mut cancel: watch::Receiver<bool>,
    dir: &Path,
    duration: Duration,
) -> bool {
    let guard = async {
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            if !within_budget(dir).await.unwrap_or(false) {
                break;
            }
        }
    };
    tokio::select! {
        result=child.wait()=>return result.is_ok(),
        _=cancel.changed()=>{},
        ()=guard=>{},
        ()=tokio::time::sleep(duration+Duration::from_secs(30))=>{},
    }
    matches!(
        timeout(Duration::from_secs(5), child.kill()).await,
        Ok(Ok(()))
    )
}

async fn within_budget(dir: &Path) -> std::io::Result<bool> {
    let mut files = tokio::fs::read_dir(dir).await?;
    let mut count = 0;
    let mut bytes = 0u64;
    while let Some(file) = files.next_entry().await? {
        match file.metadata().await {
            Ok(m) => bytes = bytes.saturating_add(m.len()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        }
        count += 1;
        if count > MAX_FILES || bytes > MAX_SPOOL_BYTES {
            return Ok(false);
        }
    }
    Ok(true)
}

// A prepared HTTP transfer can be claimed only once. Never enable the
// reconnect or range-probe options used by reopenable network inputs.
fn source_options(command: &mut Command, source: Source) -> Result<(String, u64)> {
    let (uri, headers, skip) = match source {
        Source::Http {
            uri,
            headers,
            in_point_ms,
            is_live,
            ..
        } => {
            let skip = if is_live == Some(true) {
                0
            } else {
                in_point_ms.unwrap_or_default()
            };
            (uri, headers, skip)
        }
        Source::Rtsp { uri, .. } => (uri, Vec::new(), 0),
        _ => return Err(unavailable()),
    };
    let scheme = uri
        .split_once(':')
        .map(|(scheme, _)| scheme.to_ascii_lowercase())
        .ok_or_else(unavailable)?;
    match scheme.as_str() {
        "http" | "https" => {
            command.args([
                "-seekable",
                "0",
                "-multiple_requests",
                "1",
                "-rw_timeout",
                "20000000",
            ]);
            if !headers.is_empty() {
                command
                    .arg("-headers")
                    .arg(format!("{}\r\n", headers.join("\r\n")));
            }
        }
        "rtsp" | "rtsps" => {
            command.args(["-rtsp_transport", "tcp", "-timeout", "20000000"]);
        }
        _ => {
            command.args(["-rw_timeout", "20000000"]);
        }
    }
    Ok((uri, skip))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_muxer_reported_closed_windows_are_eligible() {
        assert_eq!(
            bounds("2.mkv,8.021000,12.021000", 2, None).unwrap(),
            (8021, 12021)
        );
        for record in [
            "1.mkv,4,8",
            "../2.mkv,4,8",
            "2.mkv,4,4",
            "2.mkv,4,-1",
            "2.mkv,NaN,8",
            "2.mkv,4,8,9",
        ] {
            assert!(bounds(record, 2, None).is_err());
        }
    }

    #[test]
    fn neighbouring_windows_share_the_rounded_edge_but_reject_clock_jumps() {
        let (_, first) = bounds("0.mkv,0.000000,4.188000", 0, None).unwrap();
        let (_, second) = bounds("1.mkv,4.188000,8.355000", 1, Some(first)).unwrap();
        assert_eq!(
            bounds("2.mkv,8.354000,12.521000", 2, Some(second)).unwrap(),
            (8355, 12521)
        );
        assert_eq!(
            bounds("2.mkv,8.356000,12.521000", 2, Some(second)).unwrap(),
            (8355, 12521)
        );
        assert!(bounds("2.mkv,8.350000,12.521000", 2, Some(second)).is_err());
        assert!(bounds("1.mkv,6.021000,10.021000", 1, Some(4021)).is_err());
    }

    // Only Unix exposes group and other permission bits.
    #[cfg(unix)]
    #[test]
    fn private_spool_denies_access_to_other_accounts() {
        use std::os::unix::fs::PermissionsExt as _;
        let root = private_directory().unwrap();
        assert_eq!(
            root.path().metadata().unwrap().permissions().mode() & 0o077,
            0
        );
    }

    #[test]
    fn rtsp_uses_demuxer_timeout_without_http_options() {
        let mut command = Command::new("ffmpeg");
        let (uri, skip) = source_options(
            &mut command,
            Source::Rtsp {
                uri: "rtsp://example.test/fixture".into(),
                timeout_us: None,
                probe_hint: None,
            },
        )
        .unwrap();
        assert_eq!(skip, 0);
        assert!(uri.starts_with("rtsp://"));
        assert!(command
            .as_std()
            .get_args()
            .eq(["-rtsp_transport", "tcp", "-timeout", "20000000"]));
    }
}
