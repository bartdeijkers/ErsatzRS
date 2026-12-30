//! Provision the normal managed runtime for CI and append its paths to an env file.
//! Usage: `cargo run -p ersatzrs-ffmpeg --example provision_runtime -- ROOT ENV_FILE`

use std::{
    env,
    error::Error,
    fmt::Write as _,
    fs::OpenOptions,
    io::Write,
    path::{Path, PathBuf},
};

use ersatzrs_ffmpeg::FfmpegRuntimeSource;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let root = PathBuf::from(args.next().ok_or("missing runtime root")?);
    let output = PathBuf::from(args.next().ok_or("missing environment output file")?);
    if args.next().is_some() {
        return Err("unexpected argument".into());
    }
    let mut config = ersatzrs_ffmpeg::FfmpegRuntimeManagerConfig::from_env(root);
    // Standalone CI runs use the same fixed release as the workflow.
    config.release_tag_pinned = true;
    let (token, github_path) = ci_environment();
    let client = ersatzrs_ffmpeg::GitHubFfmpegReleaseClient::default_repository().with_token(token);
    let report = ersatzrs_ffmpeg::resolve_or_acquire_ffmpeg_runtime_with(
        &config,
        None,
        None,
        &client,
        &ersatzrs_ffmpeg::CapabilityRuntimeValidator,
    )
    .await?;
    if report.has_errors() {
        return Err("FFmpeg runtime capability validation failed".into());
    }
    let acquisition = &report.acquisition;
    if !matches!(
        acquisition.source,
        FfmpegRuntimeSource::Managed | FfmpegRuntimeSource::Downloaded
    ) || acquisition.installed_tag.as_deref() != Some(config.release_tag.as_str())
    {
        return Err(format!(
            "CI requires managed ErsatzRS-ffmpeg {}, got {} (tag {:?})",
            config.release_tag, acquisition.source, acquisition.installed_tag
        )
        .into());
    }
    let version = &report.ffmpeg.version;
    if (version.major, version.minor) != (9, 1) || *version != report.ffprobe.version {
        return Err(format!(
            "CI requires matching 9.1 tools, got ffmpeg {version} and ffprobe {}",
            report.ffprobe.version
        )
        .into());
    }

    let mut entries = String::new();
    for (name, value) in [
        ("ErsatzRS_FFMPEG__PATH", &report.ffmpeg.path),
        ("ErsatzRS_FFPROBE__PATH", &report.ffprobe.path),
        ("ERSATZRS_FFMPEG", &report.ffmpeg.path),
        ("ERSATZRS_FFPROBE", &report.ffprobe.path),
        ("ERSATZRS_TELETEXT_TEST_FFMPEG", &report.ffmpeg.path),
        ("ERSATZRS_NEXT_TEST_FFMPEG", &report.ffmpeg.path),
        ("ERSATZRS_NEXT_TEST_FFPROBE", &report.ffprobe.path),
        ("FFMPEG_PATH", &report.ffmpeg.path),
        ("FFPROBE_PATH", &report.ffprobe.path),
    ] {
        if value.contains(['\r', '\n']) {
            return Err("runtime path cannot be represented in an environment file".into());
        }
        writeln!(entries, "{name}={value}")?;
    }
    // Make bare commands use the same pair as callers that use explicit paths.
    if let Some(path_file) = github_path {
        let bin = Path::new(&report.ffmpeg.path)
            .parent()
            .ok_or("managed FFmpeg directory missing")?;
        let mut path = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path_file)?;
        writeln!(path, "{}", bin.display())?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(output)?;
    file.write_all(entries.as_bytes())?;
    println!("Managed ErsatzRS-ffmpeg release: {}", config.release_tag);
    println!("FFmpeg version: {}", report.ffmpeg.version);
    println!("ffprobe version: {}", report.ffprobe.version);
    println!("FFmpeg SHA-256: {:?}", report.ffmpeg.sha256);
    println!("ffprobe SHA-256: {:?}", report.ffprobe.sha256);
    Ok(())
}

/// CI hosts share the anonymous GitHub API limit. Use the job token when available.
#[allow(clippy::disallowed_methods)] // reason: CI-only provisioning tool, outside the product configuration layer
fn ci_environment() -> (Option<String>, Option<PathBuf>) {
    let token = env::var("GH_TOKEN")
        .or_else(|_| env::var("GITHUB_TOKEN"))
        .ok();
    (token, env::var_os("GITHUB_PATH").map(PathBuf::from))
}
