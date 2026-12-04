//! Same-response recovery exercises both the TS packet boundary and receiver output.
use super::*;
use crate::transport::iptv::{
    teletext_binding::{
        authored_tests::encode_test_service, teletext_output_control_channel, TeletextOutputUpdate,
    },
    teletext_output::tests::policy,
    teletext_startup::TeletextStartupPrefix,
};
use ersatzrs_ffmpeg::teletext::EncodedTeletextAuthoredService;
use serde_json::json;
use std::{path::Path, process::Command, time::Duration};

#[tokio::test(start_paused = true)]
async fn retry_forwards_the_original_fragment_once_and_resumes_on_a_packet_boundary() {
    let (mut sender, mut source) = tokio::io::duplex(2048);
    let bytes: Vec<u8> = (0..251).cycle().take(940).collect();
    let tail = bytes[201..].to_vec();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(2)).await;
        sender.write_all(&tail[..193]).await.unwrap();
        tokio::time::sleep(Duration::from_secs(1)).await;
        sender.write_all(&tail[193..]).await.unwrap();
    });
    let mut sink = Vec::new();
    let (written, eof) = pass_until_retry(
        &mut source,
        &mut sink,
        &bytes[..201],
        Duration::from_secs(1),
        Duration::from_secs(4),
    )
    .await
    .unwrap();
    assert!(!eof);
    assert_eq!(written, 376);
    assert_eq!(sink, bytes[..376]);
    source.read_to_end(&mut sink).await.unwrap();
    assert_eq!(sink, bytes);
}

#[tokio::test(start_paused = true)]
async fn startup_capacity_rejection_returns_every_consumed_byte_before_next_attempt() {
    use crate::transport::iptv::teletext_output::tests::{authored_set, fixture, flatten};
    let config = policy();
    let (updates, control, _status) = teletext_output_control_channel();
    let binding = TeletextOutputBinding::new(config, authored_set(), Duration::from_secs(1))
        .unwrap()
        .with_control(control);
    let mut exhausted = fixture(8);
    for packet in &mut exhausted {
        if pid(packet) == 8191 {
            packet[2] = 0xfe;
        }
    }
    let first = flatten(&exhausted);
    let now = Instant::now();
    let seed = TeletextStartupPrefix::new(first[..188 * 20].to_vec(), now, now).unwrap();
    let mut input = &first[188 * 20..];
    let mut sink = Vec::new();
    let attempt = forward_live_seeded_attempt(&mut input, &mut sink, &binding, seed, 1024 * 188)
        .await
        .unwrap();
    let LiveAttempt::Retry { mut raw, .. } = attempt else {
        panic!("startup must return the uncommitted source for retry");
    };
    assert!(sink.is_empty());
    raw.extend_from_slice(input);
    assert_eq!(raw, first);
    let next = flatten(&fixture(14));
    let seed = TeletextStartupPrefix::new(next[..188 * 20].to_vec(), now, now).unwrap();
    sink.extend_from_slice(&raw);
    let result = forward_live_seeded_attempt(
        &mut &next[188 * 20..],
        &mut sink,
        &binding,
        seed,
        1024 * 188,
    )
    .await
    .unwrap();
    assert!(matches!(
        result,
        LiveAttempt::Finished(OptionalTeletextOutput {
            rejection: None,
            ..
        })
    ));
    assert_eq!(&sink[..first.len()], first);
    assert!(sink[first.len()..]
        .chunks_exact(188)
        .any(|packet| pid(packet) == 512));
    drop(updates);
}

fn service(guide: &str) -> EncodedTeletextAuthoredService {
    let page = |page, label: &str| {
        json!({
        "address":{"page":page,"subcode":0},"kind":"full_page","language":"nld","national_option":0,
        "rows":[{"row":1,"runs":[{"column":1,"style":{"foreground":"white","background":"black",
            "height":"normal","boxed":false,"flash":false,"conceal":false},"content":{"kind":"text","text":label}}]}],
        "navigation":[]})
    };
    let input = json!({"schema_version":2,"generation":"synthetic-authored-output","language":"nld","initial_page":100,
        "pages":[page(100,"RECOVERY TV"),page(200, guide)],
        "page_enhancements":[],"magazines":[],"objects":[],"drcs":[],"mots":[],
        "mot_selections":[{"display":{"page":100,"subcode":0},"mot":null},{"display":{"page":200,"subcode":0},"mot":null}],"empty_object_pages":[]});
    encode_test_service(&input, 0)
}

fn decode_page(path: &Path, page: &str) -> String {
    let result = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-txt_page",
            page,
            "-txt_format",
            "text",
            "-txt_chop_top",
            "0",
            "-i",
        ])
        .arg(path)
        .args(["-map", "0:s:0", "-c:s", "srt", "-f", "srt", "pipe:1"])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    String::from_utf8(result.stdout).unwrap()
}

fn pid(packet: &[u8]) -> u16 {
    u16::from_be_bytes([packet[1] & 31, packet[2]])
}

fn generate_source() -> Vec<u8> {
    let generated = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=s=160x90:r=25",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000",
            "-t",
            "13",
            "-c:v",
            "mpeg2video",
            "-b:v",
            "450k",
            "-c:a",
            "mp2",
            "-b:a",
            "128k",
            "-muxrate",
            "5000000",
            "-pcr_period",
            "20",
            "-mpegts_service_id",
            "10",
            "-mpegts_start_pid",
            "300",
            "-mpegts_pmt_start_pid",
            "3337",
            "-f",
            "mpegts",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(
        generated.status.success(),
        "{}",
        String::from_utf8_lossy(&generated.stderr)
    );
    generated.stdout
}

#[tokio::test(start_paused = true)]
#[ignore = "requires FFmpeg with lavfi, MPEG-TS and libzvbi on PATH"]
async fn live_recovery_decodes_home_and_current_guide_after_programme_change_without_retuning() {
    let mut raw = generate_source();
    let packet_at = |sec: usize| sec * 5_000_000 / (188 * 8);
    let outage = packet_at(3)..packet_at(9);
    let mut cc = 0;
    for packet in raw
        .chunks_exact_mut(188)
        .skip(outage.start)
        .take(outage.len())
    {
        if pid(packet) == 8191 {
            packet[2] = 0xfe;
            packet[3] = 0x10 | cc;
            cc = (cc + 1) & 15;
        }
    }
    let mut config = policy();
    config.clock.rate_tolerance_ppm = 1000;
    config.clock.pcr_jitter_ticks = 14;
    config.clock.max_pcr_gap_packets = 300;
    config.max_buffer_packets = 8192;
    config.max_hold = Duration::from_secs(2);
    let (updates, control, _status) = teletext_output_control_channel();
    let binding = TeletextOutputBinding::new_authored(
        config,
        service("MORNING GUIDE"),
        Duration::from_secs(2),
    )
    .unwrap()
    .with_control(control);
    let successor = Arc::new(service("AFTERNOON GUIDE"));
    let sender = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(6)).await;
        updates.send_replace(Some(TeletextOutputUpdate::replace(1, successor).unwrap()));
        updates
    });
    let start = Instant::now();
    let prefix = TeletextStartupPrefix::new(raw[..188 * 200].to_vec(), start, start).unwrap();
    let mut source = &raw[188 * 200..];
    let mut sink = Vec::new();
    let result = forward_live_seeded_attempt(&mut source, &mut sink, &binding, prefix, 8192 * 188)
        .await
        .unwrap();
    assert!(matches!(
        result,
        LiveAttempt::Finished(OptionalTeletextOutput {
            rejection: None,
            ..
        })
    ));
    let _sender = sender.await.unwrap();
    assert_eq!(sink.len(), raw.len());
    for (index, (before, after)) in raw
        .chunks_exact(188)
        .zip(sink.chunks_exact(188))
        .enumerate()
    {
        if ![8191, 3337].contains(&pid(before)) {
            assert_eq!(before, after, "packet {index}");
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("capture.ts");
    std::fs::write(&path, &sink[..outage.start * 188]).unwrap();
    assert!(decode_page(&path, "200").contains("MORNING GUIDE"));
    std::fs::write(&path, &sink[packet_at(10) * 188..]).unwrap();
    assert!(decode_page(&path, "100").contains("RECOVERY TV"));
    let guide = decode_page(&path, "200");
    assert!(guide.contains("AFTERNOON GUIDE"), "{guide}");
    assert!(!guide.contains("MORNING GUIDE"));

    std::fs::write(&path, &sink).unwrap();
    let continuous_guide = decode_page(&path, "200");
    let before = continuous_guide
        .rfind("MORNING GUIDE")
        .expect("original programme");
    let after = continuous_guide
        .find("AFTERNOON GUIDE")
        .expect("new programme");
    assert!(
        before < after,
        "a continuously tuned decoder must see the handover in order"
    );
}
