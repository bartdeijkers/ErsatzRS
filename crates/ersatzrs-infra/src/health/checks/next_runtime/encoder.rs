//! `NextHardware.Check` and `HardwareAccelerationHealthCheck` (upstream row 315).
//! Keep probe data local to one Health run. Only allowlisted reasons leave this module.
use super::{Duration, HealthCheckResult, HealthCheckStatus, Path};
use crate::next_engine::{
    indexed_runtime,
    protocol::{StreamMode, Video, CHANNEL_VERSION},
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Report {
    runtime_capability: Capability,
}
#[derive(Deserialize)]
struct Capability {
    ffmpeg: Tool,
    accels: Vec<Entry>,
}
#[derive(Deserialize)]
struct Tool {
    path: String,
    version: String,
}
#[derive(Deserialize)]
struct Entry {
    accel: String,
    configured: bool,
    device: Option<String>,
    driver: Option<String>,
    status: String,
    error: Option<String>,
    encode: Vec<Encoder>,
}
#[derive(Deserialize)]
struct Encoder {
    format: String,
    bit_depths: Vec<u8>,
}

const UNKNOWN: &str = "Next encoder verification incomplete";
const UNAVAILABLE: &str = "Next accelerator unavailable, software processing expected";
const SOFTWARE: &str =
    "Next encoder does not support this format or bit depth, software encoding expected";
const FAILED: &str = "Next encoder probe failed, software encoding expected";
const NVENC: &str = "Next cannot load the NVIDIA encoder library, software encoding expected";

fn selected(bytes: &[u8], ffmpeg: &str, video: &serde_json::Value) -> Option<Entry> {
    let report = serde_json::from_slice::<Report>(bytes)
        .ok()?
        .runtime_capability;
    if report.ffmpeg.path != ffmpeg || report.ffmpeg.version.trim().is_empty() {
        return None;
    }
    let mut configured = report.accels.into_iter().filter(|entry| entry.configured);
    let entry = configured.next()?;
    if configured.next().is_some() || entry.accel != video["accel"].as_str()? {
        return None;
    }
    // The worker chooses its default render node when no device is provided.
    if entry.accel == "vaapi"
        && (entry.driver.as_deref() != video["vaapi_driver"].as_str()
            || entry.device.as_deref().is_none_or(|device| {
                device.is_empty()
                    || video["vaapi_device"]
                        .as_str()
                        .is_some_and(|wanted| wanted != device)
            }))
    {
        return None;
    }
    if entry.accel == "amf" {
        if let Some(index) = video["amf_device"].as_u64() {
            if entry
                .device
                .as_deref()?
                .split(':')
                .next()?
                .parse::<u64>()
                .ok()?
                != index
            {
                return None;
            }
        }
    }
    Some(entry)
}

fn warning(entry: &Entry, format: &str, depth: u8) -> Option<&'static str> {
    match entry.status.as_str() {
        "available"
            if entry
                .encode
                .iter()
                .any(|e| e.format == format && e.bit_depths.contains(&depth)) =>
        {
            None
        }
        "available" => Some(match entry.error.as_deref() {
            Some(error)
                if entry.accel == "cuda"
                    && error.starts_with("libnvidia-encode not available:") =>
            {
                NVENC
            }
            Some(_) => FAILED,
            None => SOFTWARE,
        }),
        "probe_failed" | "ffmpeg_missing" => Some(UNAVAILABLE),
        _ => Some(UNKNOWN),
    }
}

async fn probe(binary: &Path, ffmpeg: &str, device: &serde_json::Value) -> Option<Entry> {
    let config = serde_json::json!({
        "version": CHANNEL_VERSION, "ffmpeg": {"ffmpeg_path": ffmpeg},
        "normalization": {"video": device}
    });
    let file = tempfile::Builder::new().suffix(".json").tempfile().ok()?;
    tokio::fs::write(file.path(), serde_json::to_vec(&config).ok()?)
        .await
        .ok()?;
    let before = tokio::fs::metadata(ffmpeg).await.ok()?;
    let bytes = indexed_runtime::describe_hardware(binary, file.path())
        .await
        .ok()?;
    let after = tokio::fs::metadata(ffmpeg).await.ok()?;
    if !before.is_file()
        || before.len() != after.len()
        || before.modified().ok()? != after.modified().ok()?
    {
        return None;
    }
    selected(&bytes, ffmpeg, device)
}

pub(super) async fn check(
    title: &str,
    binary: &Path,
    ffmpeg: &str,
    targets: Vec<(&str, Video)>,
    overrides: &[bool],
) -> HealthCheckResult {
    let mut warnings = Vec::new();
    let mut probes = BTreeMap::new();
    // Bound the whole run even if a large number of different devices time out.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    for ((number, video), overridden) in targets.into_iter().zip(overrides) {
        if *overridden {
            warnings.push(format!("{UNKNOWN} ({number})"));
            continue;
        }
        if video.accel.is_none() || matches!(video.mode, StreamMode::Copy) {
            continue;
        }
        // Reuse the wire spelling, including driver names. A probe covers every codec/depth.
        let mut device = serde_json::json!(video);
        if let Some(fields) = device.as_object_mut() {
            fields.retain(|key, _| {
                matches!(
                    key.as_str(),
                    "accel" | "amf_device" | "vaapi_device" | "vaapi_driver"
                )
            });
        }
        let key = device.to_string();
        let selected = match probes.entry(key) {
            std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::btree_map::Entry::Vacant(entry) => {
                let result = tokio::time::timeout_at(deadline, probe(binary, ffmpeg, &device))
                    .await
                    .ok()
                    .flatten();
                entry.insert(result)
            }
        };
        let format = serde_json::json!(video.format);
        let format = format.as_str().unwrap_or_default();
        let accel = device["accel"].as_str().unwrap_or_default();
        let reason = match selected {
            Some(entry) => warning(entry, format, video.bit_depth),
            None => Some(UNKNOWN),
        };
        if let Some(reason) = reason {
            warnings.push(format!(
                "{reason} ({number}, {accel}, {format}, {} bit)",
                video.bit_depth
            ));
        }
    }
    if warnings.is_empty() {
        HealthCheckResult::pass(title)
    } else {
        HealthCheckResult::new(
            title,
            HealthCheckStatus::Warning,
            warnings.join("\n"),
            warnings[0].clone(),
        )
        .with_link("/channels")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn next_encoder_matches_device_driver_format_and_depth() {
        let target = json!({"accel":"vaapi","vaapi_device":"selected","vaapi_driver":"ihd"});
        let mut report = json!({"runtime_capability":{
            "ffmpeg":{"path":"tool","version":"9"},
            "accels":[{"accel":"vaapi","device":"selected","driver":"ihd","configured":true,
                "status":"available","encode":[{"format":"hevc","bit_depths":[8]}]}]
        }});
        let parse =
            |value: &serde_json::Value| selected(value.to_string().as_bytes(), "tool", &target);
        let entry = parse(&report).unwrap();
        assert_eq!(warning(&entry, "hevc", 8), None);
        assert_eq!(warning(&entry, "hevc", 10), Some(SOFTWARE));
        assert_eq!(warning(&entry, "h264", 8), Some(SOFTWARE));
        for field in ["driver", "accel", "device", "configured"] {
            let mut other = report.clone();
            other["runtime_capability"]["accels"][0][field] = json!("wrong");
            assert!(parse(&other).is_none());
        }
        report["runtime_capability"]["ffmpeg"]["path"] = json!("stale");
        assert!(parse(&report).is_none());
        assert!(parse(&json!({"runtime_capability":null})).is_none());
    }

    #[test]
    fn next_encoder_never_forwards_untrusted_probe_errors() {
        let mut entry: Entry = serde_json::from_value(json!({"accel":"cuda","configured":true,
            "status":"available","encode":[],"error":"libnvidia-encode not available: private marker"})).unwrap();
        assert_eq!(warning(&entry, "h264", 8), Some(NVENC));
        entry.error = Some("private marker".into());
        assert_eq!(warning(&entry, "h264", 8), Some(FAILED));
        for (status, expected) in [
            ("timeout", UNKNOWN),
            ("skipped", UNKNOWN),
            ("future", UNKNOWN),
            ("probe_failed", UNAVAILABLE),
            ("ffmpeg_missing", UNAVAILABLE),
        ] {
            entry.status = status.into();
            assert_eq!(warning(&entry, "h264", 8), Some(expected));
        }
    }

    #[tokio::test]
    #[ignore = "requires the released Next worker and FFmpeg 9 with a CUDA probe"]
    async fn real_next_encoder_probe_matches_selected_executables() {
        use crate::startup_config::environment_variable;
        let binary = environment_variable("ERSATZRS_NEXT_TEST_BIN").unwrap();
        let ffmpeg = environment_variable("ERSATZRS_NEXT_TEST_FFMPEG").unwrap();
        let entry = probe(
            Path::new(&binary),
            ffmpeg.to_str().unwrap(),
            &json!({"accel":"cuda"}),
        )
        .await
        .unwrap();
        assert_eq!(entry.accel, "cuda");
        assert!(entry.configured);
    }
}
