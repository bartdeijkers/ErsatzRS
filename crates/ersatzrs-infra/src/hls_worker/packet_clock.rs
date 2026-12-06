//! MPEG-TS uses a 33-bit, 90 kHz clock. The schedule remains the lower bound,
//! but a final encoded frame or audio packet can extend beyond the planned cut.
use super::{ffprobe_path, Duration, Path};
use tokio::process::Command;

const WRAP_SECONDS: f64 = 8_589_934_592.0 / 90_000.0;

pub(super) async fn append_offset(dir: &Path, scheduled: Duration) -> Duration {
    let Ok(playlist) = tokio::fs::read_to_string(dir.join("live.m3u8")).await else {
        return scheduled;
    };
    let mut end = scheduled;
    // A one-frame tail may have no audio. The previous segment can still hold
    // an audio packet whose end extends beyond that final video frame.
    for name in playlist
        .lines()
        .rev()
        .map(str::trim)
        .filter(|s| {
            !s.starts_with('#') && Path::new(s).extension() == Some(std::ffi::OsStr::new("ts"))
        })
        .take(2)
    {
        if let Some(packets) = probe_packets(&dir.join(name)).await {
            end = packet_end(&packets, end);
            if packets.lines().any(|row| row.starts_with("audio|"))
                && packets.lines().any(|row| row.starts_with("video|"))
            {
                break;
            }
        }
    }
    end
}

async fn probe_packets(segment: &Path) -> Option<String> {
    let mut probe = Command::new(ffprobe_path());
    probe
        .kill_on_drop(true)
        .args([
            "-v",
            "error",
            "-show_entries",
            "packet=codec_type,pts_time,dts_time,duration_time",
            "-of",
            "compact=p=0:nk=1",
        ])
        .arg(segment);
    let Ok(Ok(output)) = tokio::time::timeout(Duration::from_secs(3), probe.output()).await else {
        return None;
    };
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn packet_end(packets: &str, scheduled: Duration) -> Duration {
    let cursor = scheduled.as_secs_f64();
    let mut end = cursor;
    for line in packets.lines() {
        let mut fields = line.split('|');
        if !matches!(fields.next(), Some("audio" | "video")) {
            continue;
        }
        let pts = fields.next().and_then(|v| v.parse::<f64>().ok());
        let dts = fields.next().and_then(|v| v.parse::<f64>().ok());
        let duration = fields
            .next()
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or_default();
        for stamp in [pts, dts].into_iter().flatten().filter(|v| v.is_finite()) {
            let epoch = ((cursor - stamp) / WRAP_SECONDS).round();
            end = end.max(stamp + epoch * WRAP_SECONDS + duration.max(1.0 / 90_000.0));
        }
    }
    Duration::try_from_secs_f64(end).unwrap_or(scheduled)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn packet_clock_keeps_complete_av_packets_at_mixed_rate_cuts() {
        let planned = Duration::from_millis(2021);
        let rows = "audio|2.016000|2.016000|0.032000\nvideo|2.000|1.980|0.020\nsubtitle|90|90|5";
        assert_eq!(packet_end(rows, planned), Duration::from_millis(2048));
        assert_eq!(packet_end("video|N/A|N/A|N/A", planned), planned);
        assert_eq!(
            packet_end(rows, Duration::from_secs(3)),
            Duration::from_secs(3)
        );
        let next_epoch = Duration::from_secs_f64(WRAP_SECONDS + 2.021);
        assert_eq!(
            packet_end(rows, next_epoch),
            Duration::from_secs_f64(WRAP_SECONDS + 2.048)
        );
    }
}
