//! ADR 0064: verify the actual YUV samples as well as the output colour tags.

use std::process::Command;

use ersatzrs_ffmpeg::{dolby_vision_profile_5_sdr_filter, FrameSize};

#[test]
#[ignore = "requires a packaged FFmpeg 9 runtime, no GPU required"]
#[allow(clippy::disallowed_methods)] // Explicit runtime supplied by the package gate.
fn profile_5_sdr_readback_encodes_limited_bt709_primaries() {
    let ffmpeg = std::env::var_os("ERSATZRS_FFMPEG")
        .expect("ERSATZRS_FFMPEG must point to packaged FFmpeg 9");
    let filter = dolby_vision_profile_5_sdr_filter(FrameSize::new(16, 16));
    let (_, conversion) = filter
        .split_once("hwdownload,format=rgba,")
        .expect("the software stage starts after RGBA readback");

    // Exercise the production software stage independently of CUDA and Vulkan.
    // Implicit RGB conversion can encode red as BT.601 (81, 90, 240) while
    // setparams still advertises BT.709.
    for (rgb, expected) in [
        ("ff0000", [63, 102, 240]),
        ("00ff00", [173, 42, 26]),
        ("0000ff", [32, 240, 118]),
    ] {
        let input = format!("color=c=0x{rgb}:s=16x16,format=rgba");
        let output = Command::new(&ffmpeg)
            .args([
                "-nostdin",
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                &input,
                "-vf",
                conversion,
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .expect("run packaged FFmpeg");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let bytes = &output.stdout;
        assert_eq!(bytes.len(), 16 * 16 * 3 / 2);
        let yuv = [bytes[0], bytes[256], bytes[320]];
        assert_eq!(yuv, expected, "RGB {rgb}");
    }
}
