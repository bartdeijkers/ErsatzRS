//! Persisted logging-level configuration.

use std::path::PathBuf;

use ersatzrs_domain::{
    CONFIG_KEY_LOG_EVENTS_PER_FILE, CONFIG_KEY_LOG_RETAINED_FILES, CONFIG_KEY_MINIMUM_LOG_LEVEL,
    CONFIG_KEY_MINIMUM_LOG_LEVEL_HTTP, CONFIG_KEY_MINIMUM_LOG_LEVEL_SCANNING,
    CONFIG_KEY_MINIMUM_LOG_LEVEL_SCHEDULING, CONFIG_KEY_MINIMUM_LOG_LEVEL_SEARCHING,
    CONFIG_KEY_MINIMUM_LOG_LEVEL_STREAMING, DEFAULT_LOG_EVENTS_PER_FILE,
    DEFAULT_LOG_RETAINED_FILES,
};
use sqlx::{Pool, Row};

use crate::db::Db;

mod rotation;
pub use rotation::{is_log_archive, open_log_readonly, RotatingLog};

const DEFAULT_LEVEL: &str = "info";
const DEFAULT_LOG_FILE_NAME: &str = "ErsatzRS.log";

/// Server log rotation limits. The active file counts towards retention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LogRotation {
    events_per_file: u32,
    retained_files: u32,
}

impl Default for LogRotation {
    fn default() -> Self {
        Self {
            events_per_file: DEFAULT_LOG_EVENTS_PER_FILE,
            retained_files: DEFAULT_LOG_RETAINED_FILES,
        }
    }
}

/// Read both limits together, defaulting missing or invalid values independently.
///
/// # Errors
/// Returns a database error if the settings cannot be queried.
pub async fn log_rotation_from_database(pool: &Pool<Db>) -> Result<LogRotation, sqlx::Error> {
    let rows = sqlx::query(r#"SELECT "Key", "Value" FROM "ConfigElement" WHERE "Key" IN (?, ?)"#)
        .bind(CONFIG_KEY_LOG_EVENTS_PER_FILE)
        .bind(CONFIG_KEY_LOG_RETAINED_FILES)
        .fetch_all(pool)
        .await?;
    let mut limits = LogRotation::default();
    for row in rows {
        let value = row.try_get::<&str, _>("Value").ok();
        if row.try_get::<&str, _>("Key")? == CONFIG_KEY_LOG_EVENTS_PER_FILE {
            limits.events_per_file =
                ersatzrs_domain::log_rotation_limit(value, DEFAULT_LOG_EVENTS_PER_FILE);
        } else {
            limits.retained_files =
                ersatzrs_domain::log_rotation_limit(value, DEFAULT_LOG_RETAINED_FILES);
        }
    }
    Ok(limits)
}

const SUBSYSTEM_KEYS: &[(&str, &[&str])] = &[
    (
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SCANNING,
        &[
            "ersatzrs_scanner",
            "ersatzrs_infra::ffprobe",
            "ersatzrs_infra::plex",
            "ersatzrs_infra::jellyfin",
            "ersatzrs_infra::emby",
        ],
    ),
    (
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SCHEDULING,
        &[
            "ersatzrs_core::scheduling",
            "ersatzrs_core::maintenance",
            "ersatzrs_infra::maintenance",
            "ersatzrs_scheduler",
        ],
    ),
    (
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SEARCHING,
        &[
            "ersatzrs_core::search",
            "ersatzrs_web::admin::server_fns::search",
        ],
    ),
    (
        CONFIG_KEY_MINIMUM_LOG_LEVEL_STREAMING,
        &[
            "ersatzrs_ffmpeg",
            "ersatzrs_infra::hls_worker",
            "ersatzrs_web::transport::iptv",
            "ersatzrs_web::transport::dev_stream",
        ],
    ),
    (
        CONFIG_KEY_MINIMUM_LOG_LEVEL_HTTP,
        &["tower_http", "axum", "ersatzrs_web::host::router"],
    ),
];

/// Build a `tracing_subscriber::EnvFilter` directive string from `ConfigElement`.
///
/// The returned string can be passed to `EnvFilter::try_new`. `base_filter`
/// should usually be the `RUST_LOG` value or `info`.
///
/// # Errors
///
/// Returns an error when the `ConfigElement` query fails.
pub async fn logging_filter_from_database(
    pool: &Pool<Db>,
    base_filter: impl Into<String>,
) -> Result<String, sqlx::Error> {
    let mut directives = Vec::new();
    let base_filter = base_filter.into();

    if let Some(level) = load_level(pool, CONFIG_KEY_MINIMUM_LOG_LEVEL).await? {
        directives.push(level);
    }

    for (key, targets) in SUBSYSTEM_KEYS {
        let Some(level) = load_level(pool, key).await? else {
            continue;
        };
        for target in *targets {
            directives.push(format!("{target}={level}"));
        }
    }

    if directives.is_empty() {
        Ok(base_filter)
    } else if base_filter.trim().is_empty() {
        Ok(directives.join(","))
    } else {
        Ok(format!("{base_filter},{}", directives.join(",")))
    }
}

async fn load_level(pool: &Pool<Db>, key: &str) -> Result<Option<String>, sqlx::Error> {
    let row = sqlx::query(r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#)
        .bind(key)
        .fetch_optional(pool)
        .await?;

    Ok(row
        .and_then(|row| row.try_get::<String, _>("Value").ok())
        .and_then(|value| normalize_log_level(&value)))
}

fn normalize_log_level(value: &str) -> Option<String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "0" | "verbose" | "trace" => Some("trace".to_owned()),
        "1" | "debug" => Some("debug".to_owned()),
        "2" | "information" | "info" => Some("info".to_owned()),
        "3" | "warning" | "warn" => Some("warn".to_owned()),
        "4" | "error" | "5" | "fatal" | "critical" => Some("error".to_owned()),
        "off" => Some("off".to_owned()),
        _ => None,
    }
}

/// Default persisted logging value used during mediaserver bootstrap.
#[must_use]
pub fn default_logging_level() -> &'static str {
    "Information"
}

/// Default fallback directive when no environment or database level exists.
#[must_use]
pub fn default_filter() -> &'static str {
    DEFAULT_LEVEL
}

/// Application log folder below the configured application data root.
#[must_use]
pub fn default_log_dir() -> PathBuf {
    crate::file_system_layout::app_data_folder().join("logs")
}

/// Default file shown by the admin `/system/logs` page.
#[must_use]
pub fn default_log_file_path() -> PathBuf {
    default_log_dir().join(DEFAULT_LOG_FILE_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rotation_settings_use_positive_values_or_independent_defaults() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query(r#"CREATE TABLE "ConfigElement" ("Key" TEXT PRIMARY KEY, "Value" TEXT)"#)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            log_rotation_from_database(&pool).await.unwrap(),
            LogRotation::default()
        );
        for (events, files, expected_events, expected_files) in [
            (" 2 ", "0", 2, DEFAULT_LOG_RETAINED_FILES),
            ("not a number", "1", DEFAULT_LOG_EVENTS_PER_FILE, 1),
            ("5", "8", 5, 8),
        ] {
            sqlx::query(r#"REPLACE INTO "ConfigElement" VALUES (?, ?), (?, ?)"#)
                .bind(CONFIG_KEY_LOG_EVENTS_PER_FILE)
                .bind(events)
                .bind(CONFIG_KEY_LOG_RETAINED_FILES)
                .bind(files)
                .execute(&pool)
                .await
                .unwrap();
            let limits = log_rotation_from_database(&pool).await.unwrap();
            assert_eq!(limits.events_per_file, expected_events);
            assert_eq!(limits.retained_files, expected_files);
        }
    }

    #[test]
    fn normalizes_serilog_levels() {
        assert_eq!(normalize_log_level("Verbose").as_deref(), Some("trace"));
        assert_eq!(normalize_log_level("Information").as_deref(), Some("info"));
        assert_eq!(normalize_log_level("Warning").as_deref(), Some("warn"));
        assert_eq!(normalize_log_level("Fatal").as_deref(), Some("error"));
        assert_eq!(normalize_log_level("2").as_deref(), Some("info"));
        assert_eq!(normalize_log_level("nope"), None);
    }
}
