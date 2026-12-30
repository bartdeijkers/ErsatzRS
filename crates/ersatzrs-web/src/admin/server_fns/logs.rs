use leptos::prelude::*;
use serde::{Deserialize, Serialize};

const LOGS_PAGE_SIZE_KEY: &str = "pages.logs.page_size";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AdminLogEntry {
    pub timestamp: String,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AdminLogSortField {
    #[default]
    Timestamp,
    Level,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdminLogSnapshot {
    pub total_count: usize,
    pub page: u32,
    pub page_size: usize,
    pub entries: Vec<AdminLogEntry>,
}

#[server(prefix = "/admin-api")]
pub async fn get_logs_page_size() -> Result<u32, ServerFnError> {
    use crate::host::state::AppState;

    let state = expect_context::<AppState>();
    let saved = state
        .application
        .get_i32_setting(LOGS_PAGE_SIZE_KEY, 10)
        .await
        .map_err(ServerFnError::new)?;
    Ok(u32::try_from(saved).ok().unwrap_or(10))
}

#[server(prefix = "/admin-api")]
pub async fn load_recent_log_entries(
    filter: String,
    page: u32,
    page_size: u32,
    sort_field: AdminLogSortField,
    sort_descending: Option<bool>,
) -> Result<AdminLogSnapshot, ServerFnError> {
    use crate::host::state::AppState;
    let state = expect_context::<AppState>();
    let settings = state.application.ports().admin_settings();
    let display =
        ersatzrs_app::commands::remember_page_size(LOGS_PAGE_SIZE_KEY, page_size, settings)
            .await
            .map_err(ServerFnError::new)?;

    let snapshot = tokio::task::spawn_blocking(move || {
        let active = ersatzrs_infra::logging::default_log_file_path();
        let log_file = viewer_log_path(&active)?;
        // A rotation can rename the selected file before we open it. Resolve
        // once more only on a missing file, then read the same open handle.
        let result = ersatzrs_infra::logging::open_log_readonly(&log_file)
            .or_else(|error| {
                if error.kind() != std::io::ErrorKind::NotFound {
                    return Err(error);
                }
                let path = viewer_log_path(&active).ok_or(error)?;
                ersatzrs_infra::logging::open_log_readonly(&path)
            })
            .and_then(|file| {
                read_log_page(
                    std::io::BufReader::new(file),
                    &filter,
                    page,
                    page_size,
                    sort_field,
                    sort_descending,
                )
            });
        Some(result.unwrap_or_default())
    })
    .await
    .map_err(ServerFnError::new)?;
    let Some((total_count, entries)) = snapshot else {
        return Ok(AdminLogSnapshot {
            page,
            page_size: usize::try_from(page_size).unwrap_or(usize::MAX),
            ..AdminLogSnapshot::default()
        });
    };

    let (language, notation) = if let Some(display) = display {
        use crate::admin::datetime::{ClockFormat, DateOrder, DateTimePreferences};
        (
            crate::admin::i18n::UiLanguage::from_config(&display.language),
            DateTimePreferences {
                date: DateOrder::from_config(&display.date_format),
                clock: ClockFormat::from_config(&display.time_format),
            },
        )
    } else {
        (
            crate::admin::server_fns::settings::load_ui_language_for_api(settings).await?,
            crate::admin::datetime::load_date_time_preferences(settings).await?,
        )
    };
    // Page size zero selects every entry. Keep even that conversion off
    // the async executor, and resolve local time only for the selected rows.
    let entries = tokio::task::spawn_blocking(move || {
        entries
            .into_iter()
            .map(|entry| AdminLogEntry {
                timestamp: crate::admin::datetime::format_date_time(
                    &entry.timestamp.with_timezone(&ersatzrs_time::Local),
                    language,
                    notation,
                ),
                level: entry.level.to_owned(),
                message: entry.message,
            })
            .collect()
    })
    .await
    .map_err(ServerFnError::new)?;

    Ok(AdminLogSnapshot {
        total_count,
        page,
        page_size: usize::try_from(page_size).unwrap_or(usize::MAX),
        entries,
    })
}

#[cfg(feature = "ssr")]
fn viewer_log_path(active: &std::path::Path) -> Option<std::path::PathBuf> {
    if active.symlink_metadata().is_ok_and(|meta| meta.is_file()) {
        return Some(active.to_owned());
    }
    // A restart or rotation may temporarily leave only archived logs. Keep
    // legacy log directories readable without ever opening the rotation state.
    std::fs::read_dir(active.parent()?)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("log"))
        })
        .max_by_key(|path| (ersatzrs_infra::logging::is_log_archive(path), path.clone()))
}

#[derive(Debug, Clone)]
struct ParsedEntry {
    timestamp: ersatzrs_time::DateTime<ersatzrs_time::FixedOffset>,
    level: &'static str,
    message: String,
}

// The filter is already trimmed and lowercased. Bound the work per window
// for repeated prefixes, and preserve Unicode's full lowercase mappings.
fn matches_filter(level: &str, message: &str, filter: &str) -> bool {
    if filter.is_empty() {
        return true;
    }
    let contains = |text: &str| {
        if filter.len() <= 16 && filter.is_ascii() && text.is_ascii() {
            text.as_bytes()
                .windows(filter.len())
                .any(|part| part.eq_ignore_ascii_case(filter.as_bytes()))
        } else {
            text.to_lowercase().contains(filter)
        }
    };
    contains(level) || contains(message)
}

fn parse_serilog_line(line: &str, filter: &str) -> Option<ParsedEntry> {
    let open = line.find('[')?;
    let close = line[open..].find(']')? + open;
    let level = match &line[open + 1..close] {
        "DBG" => "Debug",
        "INF" => "Information",
        "WRN" => "Warning",
        "ERR" => "Error",
        "FTL" => "Fatal",
        _ => return None,
    };
    let message = line[close + 1..].trim();
    if !matches_filter(level, message, filter) {
        return None;
    }
    let timestamp = line[..open].trim();
    let timestamp = ersatzrs_time::DateTime::parse_from_str(timestamp, "%Y-%m-%d %H:%M:%S%.f %z")
        .or_else(|_| ersatzrs_time::DateTime::parse_from_rfc3339(timestamp))
        .ok()?;
    Some(ParsedEntry {
        timestamp,
        level,
        message: message.to_owned(),
    })
}

fn parse_tracing_line(line: &str, filter: &str) -> Option<ParsedEntry> {
    let timestamp_end = line.find(char::is_whitespace)?;
    let timestamp = line[..timestamp_end].trim();
    let rest = line[timestamp_end..].trim_start();
    let level_end = rest.find(char::is_whitespace)?;
    let level = match &rest[..level_end] {
        "DEBUG" => "Debug",
        "INFO" => "Information",
        "WARN" => "Warning",
        "ERROR" => "Error",
        _ => return None,
    };
    let message = rest[level_end..].trim();
    if !matches_filter(level, message, filter) {
        return None;
    }
    let timestamp = ersatzrs_time::DateTime::parse_from_rfc3339(timestamp).ok()?;
    Some(ParsedEntry {
        timestamp,
        level,
        message: message.to_owned(),
    })
}

fn read_log_page(
    mut reader: impl std::io::BufRead,
    filter: &str,
    page: u32,
    page_size: u32,
    sort_field: AdminLogSortField,
    sort_descending: Option<bool>,
) -> std::io::Result<(usize, Vec<ParsedEntry>)> {
    let filter = filter.trim().to_lowercase();
    let mut line = String::new();
    let entries = std::iter::from_fn(|| loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return None,
            Err(error) => return Some(Err(error)),
            Ok(_) => {
                // Match str::lines exactly, including its treatment of CRLF.
                let text = line.lines().next().unwrap_or_default();
                // A tracing message may itself contain a Serilog level marker.
                if let Some(entry) =
                    parse_serilog_line(text, &filter).or_else(|| parse_tracing_line(text, &filter))
                {
                    return Some(Ok(entry));
                }
            }
        }
    });
    select_log_page(entries, page, page_size, sort_field, sort_descending)
}

fn select_log_page(
    entries: impl IntoIterator<Item = std::io::Result<ParsedEntry>>,
    page: u32,
    page_size: u32,
    sort_field: AdminLogSortField,
    sort_descending: Option<bool>,
) -> std::io::Result<(usize, Vec<ParsedEntry>)> {
    let start = usize::try_from(u64::from(page) * u64::from(page_size)).unwrap_or(usize::MAX);
    let limit = if page_size == 0 {
        usize::MAX
    } else {
        start.saturating_add(usize::try_from(page_size).unwrap_or(usize::MAX))
    };
    // Include input position so selection and sorting both preserve file order on ties.
    let compare = |(i, a): &(usize, ParsedEntry), (j, b): &(usize, ParsedEntry)| {
        match (sort_field, sort_descending) {
            (AdminLogSortField::Level, Some(descending)) => {
                let rank = level_rank(a.level).cmp(&level_rank(b.level));
                (if descending { rank.reverse() } else { rank })
                    .then_with(|| b.timestamp.cmp(&a.timestamp))
            }
            (_, Some(false)) => a.timestamp.cmp(&b.timestamp),
            _ => b.timestamp.cmp(&a.timestamp),
        }
        .then_with(|| i.cmp(j))
    };

    let mut count = 0;
    let mut best = Vec::new();
    for entry in entries {
        let entry = entry?;
        best.push((count, entry));
        count += 1;
        // Discard the worse half in batches. Never reserve from an unchecked page number.
        if best.len() == limit.saturating_mul(2) {
            best.select_nth_unstable_by(limit, compare);
            best.truncate(limit);
        }
    }
    best.sort_unstable_by(compare);
    let page = best
        .into_iter()
        .skip(start)
        .take(limit.saturating_sub(start))
        .map(|(_, entry)| entry)
        .collect();
    Ok((count, page))
}

fn level_rank(level: &str) -> u8 {
    match level {
        "Verbose" | "Trace" => 0,
        "Debug" => 1,
        "Information" => 2,
        "Warning" => 3,
        "Error" => 4,
        "Fatal" => 5,
        _ => 6,
    }
}

#[cfg(test)]
#[path = "log_page_tests.rs"]
mod log_page_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_time::{FixedOffset, TimeZone};

    fn sort_filter_page_entries(
        entries: Vec<ParsedEntry>,
        filter: &str,
        page: u32,
        page_size: u32,
        sort_field: AdminLogSortField,
        descending: Option<bool>,
    ) -> (usize, Vec<ParsedEntry>) {
        let filter = filter.trim().to_lowercase();
        select_log_page(
            entries
                .into_iter()
                .filter(|entry| matches_filter(entry.level, &entry.message, &filter))
                .map(Ok),
            page,
            page_size,
            sort_field,
            descending,
        )
        .unwrap()
    }

    fn entry(second: u32, level: &'static str, message: &str) -> ParsedEntry {
        ParsedEntry {
            timestamp: FixedOffset::east_opt(0)
                .unwrap()
                .with_ymd_and_hms(2026, 6, 17, 12, 0, second)
                .unwrap(),
            level,
            message: message.to_owned(),
        }
    }

    #[test]
    fn logs_default_to_timestamp_descending() {
        let (_, page) = sort_filter_page_entries(
            vec![
                entry(1, "Information", "first"),
                entry(3, "Warning", "third"),
                entry(2, "Error", "second"),
            ],
            "",
            0,
            10,
            AdminLogSortField::Timestamp,
            None,
        );

        let messages = page
            .into_iter()
            .map(|entry| entry.message)
            .collect::<Vec<_>>();
        assert_eq!(messages, ["third", "second", "first"]);
    }

    #[test]
    fn logs_sort_level_with_timestamp_tiebreaker_and_page() {
        let (total, page) = sort_filter_page_entries(
            vec![
                entry(1, "Information", "info-old"),
                entry(4, "Information", "info-new"),
                entry(3, "Error", "error"),
                entry(2, "Debug", "debug"),
            ],
            "",
            1,
            2,
            AdminLogSortField::Level,
            Some(false),
        );

        let messages = page
            .into_iter()
            .map(|entry| entry.message)
            .collect::<Vec<_>>();
        assert_eq!(total, 4);
        assert_eq!(messages, ["info-old", "error"]);
    }

    #[test]
    fn logs_filter_level_and_message_case_insensitive() {
        let (total, page) = sort_filter_page_entries(
            vec![
                entry(1, "Information", "started"),
                entry(2, "Warning", "Missing file"),
                entry(3, "Error", "failed"),
            ],
            "warn",
            0,
            10,
            AdminLogSortField::Timestamp,
            None,
        );

        assert_eq!(total, 1);
        assert_eq!(page[0].message, "Missing file");
    }

    #[test]
    fn logs_all_rows_ignore_the_old_page_and_preserve_filter_and_sort() {
        let (total, page) = sort_filter_page_entries(
            vec![
                entry(1, "Information", "match old"),
                entry(2, "Warning", "unrelated"),
                entry(3, "Error", "match new"),
            ],
            "match",
            9,
            0,
            AdminLogSortField::Timestamp,
            Some(false),
        );
        assert_eq!(total, 2);
        assert_eq!(
            page.into_iter()
                .map(|entry| entry.message)
                .collect::<Vec<_>>(),
            ["match old", "match new"]
        );
    }
}
