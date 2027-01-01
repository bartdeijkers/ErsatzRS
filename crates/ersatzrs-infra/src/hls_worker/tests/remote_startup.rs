use super::*;
use tokio::io::AsyncReadExt as _;

fn session(root: &Path) -> Arc<HlsSessionWorker> {
    HlsSessionWorker::new(
        "remote-start".into(),
        1,
        root.into(),
        OutputFormat::Hls,
        Vec::new(),
        test_ffmpeg_runtime(FfmpegCapabilityReport::default()),
    )
}

#[tokio::test(start_paused = true)]
async fn remote_promotion_samples_only_the_initial_window_more_often() {
    let start = tokio::time::Instant::now();
    // A provider passes the published media threshold at 5.1 seconds.
    let ready = start + Duration::from_millis(5100);
    let mut cleanup = tokio::time::interval(SEGMENT_CLEANUP_INTERVAL);
    while tokio::time::Instant::now() < ready {
        tokio::time::advance(remote_promotion_check(start) - tokio::time::Instant::now()).await;
    }
    let promoted = tokio::time::Instant::now();
    let mut previous = cleanup.tick().await;
    while previous < ready {
        previous = cleanup.tick().await;
    }
    assert_eq!(previous - ready, Duration::from_millis(4900));
    assert_eq!(promoted - ready, Duration::from_millis(400));
    tokio::time::advance(Duration::from_secs(HLS_REMOTE_PROMOTION_BUFFER_SECONDS)).await;
    assert_eq!(
        remote_promotion_check(start) - tokio::time::Instant::now(),
        SEGMENT_CLEANUP_INTERVAL
    );
}

#[tokio::test(start_paused = true)]
async fn unconfirmed_early_cleanup_quarantines_admission_on_failure_or_timeout() {
    let root = tempfile::tempdir().unwrap();
    let worker = session(root.path());
    let mut quarantined = 0;
    worker
        .cancel_opening(async { Ok(()) }, || quarantined += 1)
        .await;
    assert_eq!(quarantined, 0);
    worker
        .cancel_opening(async { Err(io::Error::other("cleanup failed")) }, || {
            quarantined += 1;
        })
        .await;
    assert_eq!(quarantined, 1);
    worker
        .cancel_opening(std::future::pending(), || quarantined += 1)
        .await;
    assert_eq!(quarantined, 2);
}

#[test]
fn promotion_releases_only_the_matching_burst_after_thirty_new_seconds() {
    let _guard = hls_counter_test_guard();
    let active = try_reserve_active_transcode(
        1,
        test_active_slot(
            "remote-start",
            ActiveTranscodeKind::HlsWorkAhead,
            Duration::ZERO,
            true,
        ),
    )
    .unwrap();
    let (mut reservation, _) = work_ahead::SLOTS.request(1, true);
    assert!(reservation.is_some());
    let root = tempfile::tempdir().unwrap();
    let worker = session(root.path());
    let playlist = root.path().join("live.m3u8");
    let baseline = HashSet::from(["live000001.ts".to_owned()]);
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    runtime.block_on(async {
        for (duration, slot, held) in [
            ("29.999", active.slot_id(), true),
            ("30", active.slot_id() + 1, true),
            ("30", active.slot_id(), false),
        ] {
            tokio::fs::write(&playlist, format!("#EXTM3U\n#EXT-X-TARGETDURATION:30\n#EXTINF:30,\nlive000001.ts\n#EXTINF:{duration},\nlive000002.ts\n")).await.unwrap();
            let newly_published = playlist_duration_excluding_uris(root.path(), &baseline).await.unwrap();
            assert_eq!(newly_published.as_millis(), if duration == "29.999" { 29_999 } else { 30_000 });
            worker.promote_remote_if_buffered(&baseline, slot, &mut reservation).await;
            assert_eq!(reservation.is_some(), held);
        }
    });
    assert!(work_ahead::SLOTS.available(1));
    assert_eq!(
        crate::transcode_capacity::active_transcode_snapshot(1).active,
        1
    );
    assert!(!promote_hls_transcode_to_realtime(active.slot_id()));
}

// The producer records each launch, then produces a small, bounded payload.
// A local gate allows the test to observe the opening before FFmpeg attaches.
fn commands(root: &Path) -> (RemoteStreamCommand, FfmpegCommand) {
    #[cfg(not(windows))]
    let (shell, prefix, source, consume) = (
        "sh",
        ["-c"],
        // Fill more than a pipe of diagnostics before reporting readiness.
        "dd if=/dev/zero bs=1024 count=256 1>&2 2>/dev/null && echo start >> starts && while [ ! -f ready ]; do sleep 0.01; done; printf original",
        "cat",
    );
    #[cfg(windows)]
    let (shell, prefix, source, consume) = (
        "cmd.exe",
        ["/D", "/S", "/C"],
        "echo start >> starts & <nul set /p=original",
        "more",
    );
    let args = |script: &str| {
        prefix
            .iter()
            .copied()
            .chain([script])
            .map(str::to_owned)
            .collect()
    };
    (
        RemoteStreamCommand {
            tool_paths: Vec::new(),
            program: shell.into(),
            args: args(source),
            working_directory: root.into(),
            environment: std::collections::BTreeMap::new(),
        },
        FfmpegCommand {
            executable: shell.into(),
            arguments: args(consume),
            environment: vec![],
            mpegts_output: None,
        },
    )
}

async fn wait_for_start(root: &Path) {
    timeout(Duration::from_secs(5), async {
        while !tokio::fs::read_to_string(root.join("starts"))
            .await
            .is_ok_and(|s| s.contains("start"))
        {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("producer did not start during setup");
}

#[tokio::test]
async fn opening_overlaps_setup_without_restarting_or_consuming_provider_bytes() {
    let root = tempfile::tempdir().unwrap();
    let worker = session(root.path());
    let (producer, command) = commands(root.path());
    let ((), launch) = worker
        .open_remote_during_setup(&command, &producer, wait_for_start(root.path()), || {
            panic!("unexpected quarantine")
        })
        .await
        .unwrap();
    tokio::fs::write(root.path().join("ready"), "")
        .await
        .unwrap();
    let mut child = launch
        .unwrap()
        .attach(None, RemoteStreamSpawnContext::hls("remote-start"))
        .unwrap();
    let mut output = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut output)
        .await
        .unwrap();
    assert!(child.wait().await.unwrap().success());
    assert!(output.contains("original"));
    assert_eq!(
        tokio::fs::read_to_string(root.path().join("starts"))
            .await
            .unwrap()
            .lines()
            .count(),
        1
    );
}

#[tokio::test]
async fn cancelling_during_local_setup_finishes_the_write_without_attaching() {
    let root = tempfile::tempdir().unwrap();
    let worker = session(root.path());
    let (producer, command) = commands(root.path());
    let setup = async {
        wait_for_start(root.path()).await;
        worker.cancel().await;
        tokio::task::yield_now().await;
        tokio::fs::write(root.path().join("complete"), "")
            .await
            .unwrap();
    };
    assert!(worker
        .open_remote_during_setup(&command, &producer, setup, || panic!(
            "unexpected quarantine"
        ))
        .await
        .is_none());
    assert!(root.path().join("complete").is_file());
    assert_eq!(
        tokio::fs::read_to_string(root.path().join("starts"))
            .await
            .unwrap()
            .lines()
            .count(),
        1
    );
}
