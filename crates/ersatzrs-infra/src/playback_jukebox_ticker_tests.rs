use super::*;

const ROBOTO_STYLE: &str =
    "Style: Crawl,Roboto,35,&H0000CCFF,&H0000CCFF,&H8000CCFF,&H90000000,0,0,0,0,100,100,0.5,0,1,1.5,0,4,0,0,0,1";

#[test]
fn jukebox_ticker_uses_stable_codes_literal_metadata_and_the_frame_clock() {
    let (events, cycle) = crawl(
        [("019", "As {seen}", "Artist"), ("006", "Deux\n\\N", "")].into_iter(),
        ROBOTO_STYLE,
    )
    .unwrap();
    let geometry = region(FrameSize::new(1920, 1080));
    let input = lavfi_input(
        Path::new("jukebox-ticker.ass"),
        Path::new("fonts"),
        geometry,
        "30000/1001",
        3500,
        cycle * 10,
    );
    let with_notice = notice_input(
        &input,
        Path::new("jukebox-on-air-code.txt"),
        Path::new("fonts"),
        geometry,
        "30000/1001",
    );
    insta::assert_snapshot!(format!("{events}\n{with_notice}"));
}

async fn starter_script(entries: &[(&str, &str, &str)]) -> (String, i64) {
    // Exercise the same template that a new installation puts in the editor.
    let pool = crate::db::init("sqlite::memory:").await.unwrap();
    sqlx::query("INSERT INTO JukeboxTickerGraphic(AddonId) VALUES ('viewer')")
        .execute(&pool)
        .await
        .unwrap();
    let template: String = sqlx::query_scalar(
        "SELECT json_extract(Config,'$.template') FROM GraphicsElement WHERE Name='Jukebox ticker'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (events, cycle) = crawl(entries.iter().copied(), &template).unwrap();
    (template.replace("{{ JukeboxCrawl }}", &events), cycle * 10)
}

#[tokio::test]
#[ignore = "requires FFmpeg with libass"]
async fn jukebox_ticker_renders_tight_gaps_after_narrow_and_wide_titles() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ticker.ass");
    let metrics = CrawlMetrics::for_template(ROBOTO_STYLE).unwrap();
    let frame = FrameSize::new(1280, 896);
    for title in ["IIIIIIIIIIII", "WWWWWWWWWWWW", "À L'ÉTÉ"] {
        let (script, period) = starter_script(&[("001", title, ""), ("999", "Next", "")]).await;
        std::fs::write(&file, script).unwrap();
        let input = lavfi_input(
            &file,
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            region(frame),
            "25",
            0,
            period,
        );
        let pixels = ffmpeg(&[
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            &input,
            "-frames:v",
            "1",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .await;
        let width = usize::try_from(frame.width).unwrap();
        let occupied = |x: usize| {
            pixels
                .chunks_exact(width * 4)
                .any(|line| line[x * 4 + 3] > 128)
        };
        let boundary = usize::try_from(metrics.advance(&format!("001  {title} •"))).unwrap();
        let previous = (0..boundary).rfind(|&x| occupied(x)).unwrap();
        let following = (boundary..boundary + 12).find(|&x| occupied(x)).unwrap();
        let gap = following - previous - 1;
        assert!((8..=34).contains(&gap), "gap after {title:?} was {gap}px");
    }
}

#[tokio::test]
#[ignore = "requires FFmpeg with libass"]
async fn jukebox_ticker_renders_distinct_code_glyphs_and_repeats_on_frame_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ticker.ass");
    let (text, period) = starter_script(&[("001", "First", ""), ("999", "Second", "")]).await;
    std::fs::write(&path, text).unwrap();
    let filter = lavfi_input(
        &path,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        region(FrameSize::new(1280, 896)),
        "100",
        0,
        period,
    );
    let selection = format!(
        "crop=150:64:0:0,select='eq(n,0)+eq(n,100)+eq(n,{})'",
        period / 10
    );
    let pixels = ffmpeg(&[
        "-v",
        "error",
        "-nostdin",
        "-f",
        "lavfi",
        "-i",
        &filter,
        "-vf",
        &selection,
        "-fps_mode",
        "passthrough",
        "-frames:v",
        "3",
        "-pix_fmt",
        "rgba",
        "-f",
        "rawvideo",
        "pipe:1",
    ])
    .await;
    let frames: Vec<_> = pixels.chunks_exact(150 * 64 * 4).collect();
    assert_eq!(frames.len(), 3);
    assert!(frames[0]
        .chunks_exact(4)
        .any(|p| p[0] > 180 && p[1] > 150 && p[2] < 160));
    assert!(
        frames[0] != frames[1],
        "two different request codes must produce different glyphs"
    );
    assert!(
        frames[0] == frames[2],
        "the first request code must repeat after a full cycle"
    );
}

#[tokio::test]
#[ignore = "requires FFmpeg with libass, H.264 and FFV1"]
async fn jukebox_ticker_survives_native_transport_and_next_region_encoding() {
    use ersatzrs_domain::HardwareAccelerationKind;
    use ersatzrs_ffmpeg::{
        build_canvas_region_command, build_pipeline_command, CanvasRenderRequest,
        DesiredVideoState, FrameRate, GraphicsFrameRate, OutputFormat, PipelineRequest,
    };
    use std::time::Duration;

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("ticker.ass");
    let (script, period) = starter_script(&[("391", "Music video", "Artist")]).await;
    std::fs::write(&file, script).unwrap();
    let frame = FrameSize::new(1280, 896);
    let band = region(frame);
    let input = lavfi_input(
        &file,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        band,
        "10",
        0,
        period,
    );
    let duration = Duration::from_secs(1);
    let mut desired = DesiredVideoState::h264_1080p();
    desired.frame_size = frame;
    desired.scaled_size = frame;
    desired.frame_rate = Some(FrameRate::new(10, 1));
    let source = InputFile::lavfi_video("color=c=black:s=1280x896:r=10");
    let mut native = PipelineRequest::new(source, desired).without_audio();
    native.state.duration = Some(duration);
    native.state.thread_count = Some(2);
    native.state.report_progress = false;
    native.state.output_format = OutputFormat::MpegTs;
    native.graphics_overlays.push(overlay(
        InputFile::graphics_subtitle(input.clone()),
        i32::MAX,
    ));
    let native = build_pipeline_command(HardwareAccelerationKind::None, native).unwrap();

    let next = build_canvas_region_command(
        CanvasRenderRequest {
            resolution: frame,
            content_size: frame,
            frame_rate: GraphicsFrameRate::parse("10").unwrap(),
            duration,
            opacity_clock: ersatzrs_ffmpeg::WatermarkOpacityClock::default(),
            overlays: vec![overlay(InputFile::graphics_subtitle(input), i32::MAX)],
        },
        band,
    )
    .unwrap();
    let mut masks = Vec::new();
    for (command, name, y) in [(native, "native.ts", band.y), (next, "canvas.nut", 0)] {
        let encoded = ffmpeg(&command.arguments).await;
        let path = dir.path().join(name);
        std::fs::write(&path, encoded).unwrap();
        // The native transport already contains the picture. Composite the Next
        // canvas over that same black picture before comparing antialiased glyphs.
        let composite = format!("color=c=black:s=150x64:r=10[bg];[0:v]crop=150:64:0:{y}[strip];[bg][strip]overlay=format=rgb[v]");
        let pixels = ffmpeg(&[
            "-v",
            "error",
            "-i",
            path.to_str().unwrap(),
            "-filter_complex",
            &composite,
            "-map",
            "[v]",
            "-frames:v",
            "1",
            "-pix_fmt",
            "rgba",
            "-f",
            "rawvideo",
            "pipe:1",
        ])
        .await;
        assert_eq!(pixels.len(), 150 * 64 * 4);
        let mask: Vec<bool> = pixels
            .chunks_exact(4)
            .map(|p| p[0] > 170 && p[1] > 140 && p[2] < 170)
            .collect();
        assert!(
            mask.iter().filter(|&&amber| amber).count() > 200,
            "missing code glyphs in {name}"
        );
        masks.push(mask);
    }
    let mut union = 0;
    let mut matched = 0;
    for (&native, &next) in masks[0].iter().zip(&masks[1]) {
        union += usize::from(native || next);
        matched += usize::from(native && next);
    }
    assert!(
        matched * 4 > union * 3,
        "native and Next must render the same request code at the signed location ({matched}/{union} matching pixels)"
    );
}

async fn ffmpeg(arguments: &[impl AsRef<std::ffi::OsStr>]) -> Vec<u8> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        tokio::process::Command::new(ersatzrs_ffmpeg::ffmpeg_path())
            .args(arguments)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .expect("FFmpeg exceeded ticker test timeout")
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

#[test]
fn catalogue_pages_keep_all_codes_and_use_element_timing() {
    let source = r"; JukeboxPages: {}
; JukeboxPage: page {{ Page }}/{{ Pages }} {{ Start }} to {{ End }}
; JukeboxRow: {{ Row }} {{ Y }} {{ Code }} {{ Artist }} {{ Title }}";
    let entries: Vec<_> = (1..=241).map(|id| format!("{id:03}")).collect();
    let (events, period) = presentation::pages(
        entries
            .iter()
            .map(|code| (code.as_str(), "Title", "Artist")),
        source,
        r#"{"rows":12,"seconds":7,"top":80,"row_height":20}"#,
    )
    .unwrap();
    assert!(events.contains("page 21/21 0:02:20.00 to 0:02:27.00\n1 80 241 Artist Title"));
    assert_eq!(events.lines().count(), 241 + 21);
    assert_eq!(period, 14700);
}

#[test]
fn same_graphic_resolves_each_channels_public_request_url() {
    use crate::jukebox_viewer::public_request_url;
    let base = "https://music.example.test/tv/";
    for channel in [16, 25] {
        assert_eq!(
            public_request_url(base, channel),
            Some(format!("{base}jukebox/watch/{channel}"))
        );
    }
    for invalid in [
        "",
        "/music",
        "file:///tmp",
        "https://user@example.test",
        "https://example.test/?token=secret",
    ] {
        assert!(public_request_url(invalid, 16).is_none());
    }
}

#[test]
fn qr_image_keeps_four_quiet_modules_and_the_channels_own_code() {
    let code = |channel| {
        let url = crate::jukebox_viewer::public_request_url("https://music.example.test", channel)
            .unwrap();
        presentation::qr_code(&url).unwrap()
    };
    let first = code(1);
    let image = presentation::qr_image(&first);
    assert_ne!(image, presentation::qr_image(&code(2)));
    let width = (usize::try_from(first.size()).unwrap() + 8) * 4;
    let header = format!("P5\n{width} {width}\n255\n");
    let pixels = image.strip_prefix(header.as_bytes()).unwrap();
    assert_eq!(pixels.len(), width * width);
    for (y, row) in pixels.chunks_exact(width).enumerate() {
        for (x, pixel) in row.iter().enumerate() {
            if x < 16 || y < 16 || x >= width - 16 || y >= width - 16 {
                assert_eq!(*pixel, 255);
            }
        }
    }
    assert_eq!(pixels[16 * width + 16], 0);
    assert!(presentation::qr_code("").is_none());
    assert!(presentation::qr_code(&"a".repeat(1025)).is_none());
}

#[test]
fn announcement_stages_follow_the_approval_clock() {
    let template = r#"; JukeboxRequest: {"duration_ms":8000,"stages":[{"duration_ms":1000,"text":""},{"duration_ms":5000,"text":"{{ Code }}"},{"duration_ms":1000,"text":"bedankt!"},{"duration_ms":1000,"text":""}]}"#;
    let style = super::parse_request(template).unwrap().unwrap();
    for (elapsed, expected) in [
        (0, "\u{00a0}"),
        (999, "\u{00a0}"),
        (1000, "{{ Code }}"),
        (5999, "{{ Code }}"),
        (6000, "bedankt!"),
        (6999, "bedankt!"),
        (7000, "\u{00a0}"),
        (7999, "\u{00a0}"),
        (8000, "\n"),
    ] {
        assert_eq!(style.text_at(elapsed), expected);
    }
    assert!(super::parse_request(&template.replace("8000", "7000")).is_err());
    assert_eq!(
        super::parse_request("{}").unwrap().unwrap().text_at(1000),
        "{{ Code }}"
    );
}

fn ticker_template(directives: &str) -> String {
    format!("[Script Info]\n; JukeboxLabel: {{{{ Code }}}}  {{{{ Name }}}} •\n{directives}\n[V4+ Styles]\n{ROBOTO_STYLE}\n")
}

#[test]
fn title_rules_clean_only_the_displayed_song_title() {
    let template = ticker_template(concat!(
        r#"; JukeboxTitleReplace: {"pattern":"\\s*\\(Official Video\\)\\s*\\[4K\\]$"}"#,
        "\n",
        r#"; JukeboxTitleReplace: {"pattern":"\\bfeat\\.","replacement":"ft."}"#,
    ));
    let (events, _) = crawl(
        [
            ("001", "Night Drive (Official Video) [4K]", "Artist"),
            ("002", "4K Love", ""),
            ("003", "Song feat. Guest", "(Official Video) [4K]"),
        ]
        .into_iter(),
        &template,
    )
    .unwrap();
    assert!(events.contains("001  ARTIST - NIGHT DRIVE •"), "{events}");
    assert!(events.contains("002  4K LOVE •"), "{events}");
    // The artist keeps its value; only the title is rewritten.
    assert!(
        events.contains("003  (OFFICIAL VIDEO) [4K] - SONG FT. GUEST •"),
        "{events}"
    );
    assert!(!events.contains("NIGHT DRIVE (OFFICIAL"), "{events}");

    // Without rules the original labels remain.
    let (plain, _) = crawl(
        [("001", "Night Drive (Official Video) [4K]", "Artist")].into_iter(),
        &ticker_template(""),
    )
    .unwrap();
    assert!(plain.contains("001  ARTIST - NIGHT DRIVE (OFFICIAL VIDEO) [4K] •"));
}

#[test]
fn invalid_ticker_text_settings_are_rejected_when_saved() {
    for directive in [
        r#"; JukeboxTitleReplace: {"pattern":"(unclosed"}"#,
        r#"; JukeboxTitleReplace: {"pattern":""}"#,
        r#"; JukeboxTitleReplace: {"regex":"x"}"#,
        r#"; JukeboxMessages: {"messages":["Hi"]}"#,
        r#"; JukeboxMessages: {"messages":["Hi"],"every_seconds":60,"every_items":3}"#,
        r#"; JukeboxMessages: {"messages":[],"every_items":3}"#,
        r#"; JukeboxMessages: {"messages":[" "],"every_items":3}"#,
        r#"; JukeboxMessages: {"messages":["Hi"],"every_items":0}"#,
    ] {
        let template = format!("{}{{{{ JukeboxCrawl }}}}\n", ticker_template(directive));
        assert!(validate_source(&template).is_err(), "{directive}");
    }
}

#[test]
fn recurring_messages_follow_every_nth_song_across_the_loop_point() {
    let messages = text::Messages::parse(&ticker_template(
        r#"; JukeboxMessages: {"messages":["Request now","Text 1234"],"every_items":3}"#,
    ))
    .unwrap()
    .unwrap();
    // Seven songs repeat three times so every third entry is followed by a message.
    let (passes, after) = messages.plan(&[500; 7]);
    assert_eq!(passes, 3);
    assert_eq!(after, vec![2, 5, 8, 11, 14, 17, 20]);

    let codes: Vec<String> = (1..=7).map(|n| format!("{n:03}")).collect();
    let template = ticker_template(
        r#"; JukeboxMessages: {"messages":["Request now","Text 1234"],"every_items":3}"#,
    );
    let (events, _) = crawl(codes.iter().map(|c| (c.as_str(), "Song", "")), &template).unwrap();
    assert!(events.contains("Request now"), "{events}");
    assert!(events.contains("Text 1234"), "{events}");
}

#[test]
fn recurring_messages_in_seconds_and_minutes_share_one_even_cadence() {
    let parse = |directive: &str| {
        text::Messages::parse(&ticker_template(directive))
            .unwrap()
            .unwrap()
    };
    let seconds = parse(r#"; JukeboxMessages: {"messages":["Hi"],"every_seconds":60}"#);
    let minutes = parse(r#"; JukeboxMessages: {"messages":["Hi"],"every_minutes":1}"#);
    assert_eq!(seconds.cadence, minutes.cadence);
    // A 100-second catalogue gets two messages roughly 50 seconds apart:
    // round(100 / 60) = 2, placed at the first boundary after each half.
    let durations = [1000; 10];
    assert_eq!(seconds.plan(&durations), (1, vec![4, 9]));
    assert_eq!(minutes.plan(&durations), seconds.plan(&durations));
    // A 30-second interval in the same catalogue gives three messages.
    let thirty = parse(r#"; JukeboxMessages: {"messages":["Hi"],"every_seconds":30}"#);
    assert_eq!(thirty.plan(&durations), (1, vec![3, 6, 9]));
    // A catalogue shorter than the interval repeats before the message.
    assert_eq!(seconds.plan(&[1000, 1000]), (3, vec![5]));
}

#[test]
fn disabled_or_absent_messages_keep_the_ordinary_crawl() {
    let entries = [("001", "One", ""), ("002", "Two", "")];
    let plain = crawl(entries.into_iter(), &ticker_template("")).unwrap();
    let disabled = crawl(
        entries.into_iter(),
        &ticker_template(
            r#"; JukeboxMessages: {"enabled":false,"messages":["Hi"],"every_items":1}"#,
        ),
    )
    .unwrap();
    assert_eq!(plain, disabled);
    let enabled = crawl(
        entries.into_iter(),
        &ticker_template(r#"; JukeboxMessages: {"messages":["Hi"],"every_items":1}"#),
    )
    .unwrap();
    assert!(enabled.0.contains("Hi") && enabled.1 > plain.1);
}
