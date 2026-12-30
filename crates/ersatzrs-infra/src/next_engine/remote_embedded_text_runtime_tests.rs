//! Single-open remote playback, including a subtitle crossing a window boundary.
use super::*;

#[tokio::test]
#[ignore = "requires managed Next, FFmpeg and installed POSIX producer fixture"]
async fn real_next_remote_embedded_text_single_open_burn_and_convert() {
    prepared_artifact_runtime::run_isolated_test("next_engine::process::runtime_tests::text_subtitle_runtime_tests::remote_embedded_text_runtime_tests::fixture_child_remote_embedded_text").await;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Input {
    LiveHttp,
    LiveProducer,
    FiniteProducer,
}

#[tokio::test]
#[ignore = "child of real_next_remote_embedded_text_single_open_burn_and_convert"]
async fn fixture_child_remote_embedded_text() {
    let ffmpeg = runtime_path("ERSATZRS_NEXT_TEST_FFMPEG");
    let ffprobe = runtime_path("ERSATZRS_NEXT_TEST_FFPROBE");
    ersatzrs_ffmpeg::set_resolved_ffmpeg_tools(ffmpeg.to_str().unwrap(), ffprobe.to_str().unwrap());
    let root = prepared_artifact_runtime::temporary_root().await;
    let clip = embedded_clip(&ffmpeg, root.path()).await;
    for input in [Input::LiveHttp, Input::LiveProducer, Input::FiniteProducer] {
        for convert in [false, true] {
            eprintln!("remote embedded text: {input:?}, convert={convert}");
            run_case(&ffmpeg, &ffprobe, &clip, input, convert).await;
        }
    }
}

async fn embedded_clip(ffmpeg: &Path, root: &Path) -> PathBuf {
    let video = root.join("blue.mkv");
    generate_clip(ffmpeg, &video).await;
    let english = root.join("english.srt");
    let dutch = root.join("dutch.srt");
    tokio::fs::write(&english, "1\n00:00:00,000 --> 00:00:30,000\nWRONG TRACK\n")
        .await
        .unwrap();
    // The finite producer seeks to the eight-second keyframe. Its cues must
    // restart at the leading edge, just as they do for a live source.
    tokio::fs::write(
        &dutch,
        "1
00:00:00,100 --> 00:00:01,500
EERSTE REGEL

2
00:00:02,800 --> 00:00:05,400
DOORLOPENDE REGEL

3
00:00:06,400 --> 00:00:07,600
TWEEDE REGEL

4
00:00:08,100 --> 00:00:09,500
EERSTE REGEL

5
00:00:10,800 --> 00:00:13,400
DOORLOPENDE REGEL

6
00:00:14,400 --> 00:00:15,600
TWEEDE REGEL

7
00:00:18,000 --> 00:00:30,000
LATER
",
    )
    .await
    .unwrap();
    let clip = root.join("embedded.mkv");
    let mut mux = Command::new(ffmpeg);
    mux.args(["-v", "error", "-nostdin", "-i"])
        .arg(video)
        .arg("-i")
        .arg(english)
        .arg("-i")
        .arg(dutch)
        .args([
            "-map",
            "0",
            "-map",
            "1:s:0",
            "-map",
            "2:s:0",
            "-c",
            "copy",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            // Match the four-second HLS windows at 25 fps. The producer
            // stream-copies from the preceding keyframe, so a seek between
            // 8 and 12 seconds must still start at the eight-second cues.
            "-g",
            "100",
            "-threads",
            "2",
            "-metadata:s:a:0",
            "title=English",
            "-metadata:s:a:1",
            "title=Dutch",
            "-metadata:s:s:0",
            "language=eng",
            "-metadata:s:s:0",
            "title=English",
            "-metadata:s:s:1",
            "language=nld",
            "-metadata:s:s:1",
            "title=Dutch",
            "-disposition:s:0",
            "default",
            "-disposition:s:1",
            "0",
        ])
        .arg(&clip);
    tool(mux).await;
    clip
}

async fn select_tracks(pool: &crate::db::DbPool, convert: bool) {
    sqlx::raw_sql(r#"
        UPDATE "MediaFile" SET "Path"='unavailable/published-only.mkv' WHERE "Id"=1;
        DELETE FROM "MediaStream" WHERE "MediaStreamKind"=3;
        INSERT INTO "MediaStream" ("Index","Codec","MediaStreamKind","Language","Channels","Title","Default","Forced","MediaVersionId")
            VALUES (3,'subrip',3,'eng',0,'English',1,0,100),(4,'subrip',3,'nld',0,'Dutch',0,0,100);
        INSERT INTO "Subtitle" ("RemoteStreamMetadataId","SubtitleKind","Title","StreamIndex","Codec","Default","Forced","SDH","Language","IsExtracted","DateAdded","DateUpdated")
            VALUES (30,0,'English',3,'subrip',1,0,0,'eng',0,'2026-09-23','2026-09-23'),
                   (30,0,'Dutch',4,'subrip',0,0,0,'nld',0,'2026-09-23','2026-09-23');
        UPDATE "PlayoutItem" SET "MediaVersionId"=100,"VideoStreamIndex"=0,"AudioStreamIndex"=2,"SubtitleStreamIndex"=4 WHERE "Id"=1;
    "#).execute(pool).await.unwrap();
    sqlx::query(
        r#"UPDATE "Channel" SET "SubtitleMode"=2,"NextEngineTextSubtitleMode"=? WHERE "Id"=1"#,
    )
    .bind(i32::from(convert))
    .execute(pool)
    .await
    .unwrap();
}

async fn serve_once(
    pool: &crate::db::DbPool,
    clip: PathBuf,
) -> (
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<()>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let uri = format!("http://{}/source.mkv", listener.local_addr().unwrap());
    direct_remote_runtime::configure(pool, &uri, true).await;
    let (release, released) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut header = Vec::new();
        while !header.ends_with(b"\r\n\r\n") {
            assert!(header.len() < 8192);
            header.push(socket.read_u8().await.unwrap());
        }
        assert!(header.starts_with(b"GET /source.mkv HTTP/"));
        socket
            .write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
        // Withhold the final quarter of the programme and its Matroska index.
        // An extractor waiting for HTTP EOF would block publication indefinitely.
        let file = tokio::fs::File::open(clip).await.unwrap();
        let limit = file.metadata().await.unwrap().len() * 3 / 4;
        let mut prefix = file.take(limit);
        tokio::select! {
            biased;
            _ = listener.accept() => panic!("second HTTP open"),
            _ = released => {},
            () = async {
                let _ = tokio::io::copy(&mut prefix, &mut socket).await;
                std::future::pending::<()>().await;
            } => unreachable!(),
        }
        // The channel's stop operation must have released the live input.
        let mut byte = [0];
        match socket.read(&mut byte).await {
            Ok(0) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::ConnectionReset | std::io::ErrorKind::ConnectionAborted
                ) => {}
            result => panic!("live request still active after session shutdown: {result:?}"),
        }
    });
    (release, task)
}

async fn run_case(ffmpeg: &Path, ffprobe: &Path, clip: &Path, input: Input, convert: bool) {
    let root = prepared_artifact_runtime::temporary_root().await;
    let root = root.path();
    let source = root.join("source.mkv");
    tokio::fs::copy(clip, &source).await.unwrap();
    let (pool, locker) = prepare_schedule(&source, false, &text_profile()).await;
    let server = if input == Input::LiveHttp {
        Some(serve_once(&pool, source).await)
    } else {
        ordinary_callback_runtime::install(&pool, root, input == Input::LiveProducer).await;
        None
    };
    select_tracks(&pool, convert).await;
    let host = Arc::new(host::NextHost::new(pool, locker, root.join("playout")));
    let mut callback = callback_listener(host.clone()).await;
    let registry = Arc::new(crate::hls::InMemoryHlsSessionRegistry::new());
    let output = root.join("output");
    let task = host
        .start(
            registry.clone(),
            host::NextStart {
                channel_id: 1,
                preview: false,
                number: "1".into(),
                executable: runtime_path("ERSATZRS_NEXT_TEST_BIN"),
                output: output.clone(),
                ffmpeg: ffmpeg.to_owned(),
                ffprobe: ffprobe.to_owned(),
                replacements: Vec::new(),
                idle_timeout: None,
                deadline: Instant::now() + Duration::from_secs(30),
            },
        )
        .await
        .expect("remote playback was not admitted");
    let handle = registry.try_get("1").await.unwrap();
    let saved = [root.join("first.ts"), root.join("second.ts")];
    let captured = capture(handle.as_ref(), &output, &saved).await;
    let stopped = registry.stop_channel("1").await;
    task.await.unwrap();
    callback.stop().await;
    if let Some((release, server)) = server {
        let _ = release.send(());
        timeout(Duration::from_secs(3), server)
            .await
            .unwrap()
            .unwrap();
    } else {
        assert_eq!(
            tokio::fs::read_to_string(root.join("producer-starts"))
                .await
                .unwrap(),
            "play\n"
        );
        let seek = tokio::fs::read_to_string(root.join("producer-seek"))
            .await
            .unwrap();
        if input == Input::LiveProducer {
            assert_eq!(seek.trim(), "0");
        } else {
            eprintln!("finite producer seek: {}", seek.trim());
            assert!((7.0..12.0).contains(&vtt_seconds(seek.trim())), "{seek}");
        }
    }
    let bodies = captured.unwrap();
    assert!(stopped && !output.exists());
    assert_cues(&bodies, convert);
    for segment in &saved {
        assert_programme_video(ffmpeg, segment, "embedded").await;
        assert_text_video_and_audio(ffmpeg, segment, !convert).await;
        assert_glyphs(ffmpeg, segment, "2.0", false).await;
    }
    assert_glyphs(ffmpeg, &saved[0], "3.6", !convert).await;
    assert_glyphs(ffmpeg, &saved[1], "3.0", !convert).await;
}

async fn capture(
    handle: &dyn ersatzrs_core::hls::HlsSessionHandle,
    output: &Path,
    saved: &[PathBuf; 2],
) -> Result<Vec<String>, String> {
    timeout(Duration::from_secs(30), async {
        loop {
            match handle.startup_readiness() {
                HlsStartupReadiness::Failed => return Err("remote session failed".into()),
                HlsStartupReadiness::Ready => {
                    let playlist = handle.trim_playlist().await.ok_or("missing playlist")?;
                    let segments: Vec<_> = playlist
                        .lines()
                        .filter(|line| {
                            !line.starts_with('#')
                                && Path::new(line)
                                    .extension()
                                    .is_some_and(|ext| ext.eq_ignore_ascii_case("ts"))
                        })
                        .take(2)
                        .collect();
                    if segments.len() == 2 {
                        let mut bodies = Vec::new();
                        for (name, path) in segments.into_iter().zip(saved) {
                            let segment = output.join(name);
                            tokio::fs::copy(&segment, path)
                                .await
                                .map_err(|e| e.to_string())?;
                            bodies.push(read_vtt_segment(&segment.with_extension("vtt")).await);
                        }
                        return Ok(bodies);
                    }
                }
                _ => {}
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .map_err(|_| "timed out waiting for two remote segments".to_string())?
}

async fn assert_glyphs(ffmpeg: &Path, segment: &Path, time: &str, expected: bool) {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(segment)
        .args([
            "-ss",
            time,
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-vf",
            "crop=320:48:0:132",
            "-pix_fmt",
            "gray",
            "-f",
            "rawvideo",
            "pipe:1",
        ]);
    let frame = tool(command).await;
    assert_eq!(frame.len(), 320 * 48);
    let white = frame.iter().filter(|&&pixel| pixel > 180).count();
    assert!(
        if expected { white > 20 } else { white == 0 },
        "{segment:?} at {time}: {white} white pixels"
    );
}

fn mapped_cue(body: &str, text: &str) -> (f64, f64) {
    let map = body
        .lines()
        .find_map(|line| line.strip_prefix("X-TIMESTAMP-MAP=LOCAL:00:00:00.000,MPEGTS:"))
        .unwrap()
        .parse::<f64>()
        .unwrap()
        / 90_000.0;
    let (start, end) = body
        .lines()
        .zip(body.lines().skip(1))
        .find_map(|(time, line)| (line == text).then(|| time.split_once(" --> ")).flatten())
        .unwrap_or_else(|| panic!("missing {text}: {body}"));
    (
        map + vtt_seconds(start),
        map + vtt_seconds(end.split_whitespace().next().unwrap()),
    )
}

fn assert_cues(bodies: &[String], convert: bool) {
    for body in bodies {
        assert!(body.starts_with("WEBVTT\n"));
        assert!(!body.contains("WRONG TRACK"));
        assert_eq!(body.contains(" --> "), convert);
    }
    if convert {
        let first = mapped_cue(&bodies[0], "EERSTE REGEL");
        let crossing = mapped_cue(&bodies[0], "DOORLOPENDE REGEL");
        let repeated = mapped_cue(&bodies[1], "DOORLOPENDE REGEL");
        let late = mapped_cue(&bodies[1], "TWEEDE REGEL");
        let close = |a: f64, b: f64| assert!((a - b).abs() < 0.20, "{a} vs {b}: {bodies:?}");
        close(first.1 - first.0, 1.4);
        close(crossing.0 - first.0, 2.7);
        close(crossing.1 - first.0, 3.9);
        close(repeated.0, crossing.1);
        close(repeated.1 - first.0, 5.3);
        close(late.0 - first.0, 6.3);
        close(late.1 - first.0, 7.5);
    }
}
