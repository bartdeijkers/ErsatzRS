use super::{read_log_page, AdminLogSortField};
use std::cmp::Reverse;
use std::fmt::Write;

#[test]
fn filtered_pages_match_a_stable_full_sort_across_both_log_formats() {
    use AdminLogSortField::{Level, Timestamp};

    let mut log = String::from("invalid line\n");
    let mut matches = Vec::new();
    for i in 0_u32..60 {
        let second = i % 3;
        let warning = i.is_multiple_of(2);
        let message = format!("CAFÉ {i}");
        if warning {
            writeln!(log, "2026-06-17 12:00:0{second}.000 +0000 [WRN] {message}").unwrap();
        } else {
            writeln!(log, "2026-06-17T12:00:0{second}Z INFO {message}").unwrap();
        }
        writeln!(log, "2026-06-17T12:00:09Z ERROR unrelated").unwrap();
        matches.push((second, warning, message));
    }

    for (field, descending) in [
        (Level, None),
        (Timestamp, Some(false)),
        (Timestamp, Some(true)),
        (Level, Some(false)),
        (Level, Some(true)),
    ] {
        let mut expected = matches.clone();
        match (field, descending) {
            (Timestamp, Some(false)) => expected.sort_by_key(|row| row.0),
            (Level, Some(false)) => expected.sort_by_key(|row| (row.1, Reverse(row.0))),
            (Level, Some(true)) => expected.sort_by_key(|row| (Reverse(row.1), Reverse(row.0))),
            _ => expected.sort_by_key(|row| Reverse(row.0)),
        }
        for page in [0, 1, 8, 9] {
            let (total, entries) =
                read_log_page(log.as_bytes(), " café ", page, 7, field, descending).unwrap();
            assert_eq!(total, expected.len());
            let start = usize::try_from(page * 7).unwrap();
            assert_eq!(
                entries.iter().map(|e| &e.message).collect::<Vec<_>>(),
                expected
                    .iter()
                    .skip(start)
                    .take(7)
                    .map(|row| &row.2)
                    .collect::<Vec<_>>(),
                "{field:?} {descending:?} page {page}"
            );
        }
    }
}

#[test]
fn extreme_pages_preserve_the_filtered_total_and_zero_size_returns_all() {
    let log = b"2026-06-17T12:00:01Z INFO first\n2026-06-17T12:00:02Z WARN last";
    for (page, size, count) in [(u32::MAX, u32::MAX, 0), (0, u32::MAX, 1), (u32::MAX, 0, 1)] {
        let (total, entries) =
            read_log_page(&log[..], "warn", page, size, AdminLogSortField::Level, None).unwrap();
        assert_eq!((total, entries.len()), (1, count));
    }
}

#[test]
fn invalid_utf8_after_a_full_page_is_an_error() {
    let log = b"2026-06-17T12:00:01Z INFO valid\n\xff";
    let result = read_log_page(&log[..], "", 0, 1, AdminLogSortField::Timestamp, None);
    assert_eq!(result.unwrap_err().kind(), std::io::ErrorKind::InvalidData);
}

#[test]
fn tracing_level_requires_a_separator_before_the_line_ending() {
    let log =
        b"2026-06-17T12:00:01Z INFO\n2026-06-17T12:00:02Z INFO\r\n2026-06-17T12:00:03Z INFO \n";
    let (total, entries) =
        read_log_page(&log[..], "", 0, 10, AdminLogSortField::Timestamp, None).unwrap();
    assert_eq!(total, 1);
    assert!(entries[0].message.is_empty());
}

#[test]
fn log_page_sorts_instants_before_local_display_across_a_clock_change() {
    let log = b"2026-10-25T02:30:00+02:00 INFO first\n2026-10-25T00:30:00Z INFO tied\n2026-10-25 02:15:00.000 +0100 [INF] last";
    let (_, page) = read_log_page(&log[..], "", 0, 0, AdminLogSortField::Timestamp, None).unwrap();
    let messages: Vec<_> = page.iter().map(|entry| entry.message.as_str()).collect();
    assert_eq!(messages, ["last", "first", "tied"]);
    assert_eq!(
        page[1].timestamp.with_timezone(&ersatzrs_time::Local),
        page[2].timestamp.with_timezone(&ersatzrs_time::Local)
    );
}

#[cfg(feature = "ssr")]
#[test]
fn viewer_prefers_active_then_newest_archive_and_ignores_rotation_state() {
    let dir = tempfile::tempdir().unwrap();
    let active = dir.path().join("ErsatzRS.log");
    std::fs::write(dir.path().join(".ErsatzRS.rotation"), b"state").unwrap();
    assert_eq!(super::viewer_log_path(&active), None);
    let legacy = dir.path().join("Z.log");
    std::fs::write(&legacy, []).unwrap();
    assert_eq!(super::viewer_log_path(&active), Some(legacy));
    for n in [12, 9] {
        std::fs::write(dir.path().join(format!("ErsatzRS.{n:020}.log")), []).unwrap();
    }
    assert_eq!(
        super::viewer_log_path(&active),
        Some(dir.path().join("ErsatzRS.00000000000000000012.log"))
    );
    std::fs::write(&active, []).unwrap();
    assert_eq!(super::viewer_log_path(&active), Some(active));
}
