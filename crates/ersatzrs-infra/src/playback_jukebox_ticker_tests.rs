use super::*;

#[test]
fn jukebox_ticker_uses_stable_codes_literal_metadata_and_the_frame_clock() {
    let ass = script([("019", "As {seen}", "Artist"), ("006", "Deux\n\\N", "")].into_iter());
    let events = ass.split_once("[Events]").unwrap().1.trim();
    let geometry = region(FrameSize::new(1920, 1080));
    let input = lavfi_input(
        Path::new("jukebox-ticker.ass"),
        Path::new("fonts"),
        geometry,
        "30000/1001",
        3500,
        16,
    );
    insta::assert_snapshot!(format!("{events}\n{input}"));
}

#[tokio::test]
#[ignore = "requires FFmpeg with libass"]
async fn jukebox_ticker_renders_distinct_code_glyphs_and_repeats_on_frame_time() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ticker.ass");
    let text = script([("001", "First", ""), ("999", "Second", "")].into_iter());
    std::fs::write(&path, text).unwrap();
    let filter = lavfi_input(
        &path,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        region(FrameSize::new(1280, 896)),
        "2",
        0,
        16,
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
        "crop=150:64:0:0,select='eq(n,0)+eq(n,16)+eq(n,32)'",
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
    std::fs::write(
        &file,
        script([("391", "Music video", "Artist")].into_iter()),
    )
    .unwrap();
    let frame = FrameSize::new(1280, 896);
    let band = region(frame);
    let input = lavfi_input(
        &file,
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        band,
        "10",
        0,
        8,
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
    native.graphics_overlays.push(overlay(input.clone()));
    let native = build_pipeline_command(HardwareAccelerationKind::None, native).unwrap();

    let next = build_canvas_region_command(
        CanvasRenderRequest {
            resolution: frame,
            content_size: frame,
            frame_rate: GraphicsFrameRate::parse("10").unwrap(),
            duration,
            opacity_clock: ersatzrs_ffmpeg::WatermarkOpacityClock::default(),
            overlays: vec![overlay(input)],
        },
        band,
    )
    .unwrap();
    let mut masks = Vec::new();
    for (command, name, y) in [(native, "native.ts", band.y), (next, "canvas.nut", 0)] {
        let encoded = ffmpeg(&command.arguments).await;
        let path = dir.path().join(name);
        std::fs::write(&path, encoded).unwrap();
        let crop = format!("crop=150:64:0:{y}");
        let pixels = ffmpeg(&[
            "-v",
            "error",
            "-i",
            path.to_str().unwrap(),
            "-vf",
            &crop,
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
        "native and Next must render the same request code at the signed location"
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
