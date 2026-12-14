use sqlx::migrate::Migrator;
#[cfg(test)]
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

use ersatzrs_domain::{
    HardwareAccelerationKind, CONFIG_KEY_FFMPEG_ACTIVE_TRANSCODE_LIMIT,
    CONFIG_KEY_FFMPEG_EXTRACT_EMBEDDED_SUBTITLES,
    CONFIG_KEY_FFMPEG_FALLBACK_SUBTITLE_LANGUAGE_CODE, CONFIG_KEY_FFMPEG_HLS_DIRECT_OUTPUT_FORMAT,
    CONFIG_KEY_FFMPEG_INITIAL_SEGMENT_COUNT, CONFIG_KEY_FFMPEG_PREFERRED_LANGUAGE_CODE,
    CONFIG_KEY_FFMPEG_PREFERRED_SUBTITLE_LANGUAGE_CODE,
    CONFIG_KEY_FFMPEG_PROBE_FOR_INTERLACED_FRAMES, CONFIG_KEY_FFMPEG_SAVE_REPORTS,
    CONFIG_KEY_FFMPEG_SEGMENTER_TIMEOUT, CONFIG_KEY_FFMPEG_USE_EMBEDDED_SUBTITLES,
    CONFIG_KEY_FFMPEG_WORK_AHEAD_SEGMENTERS, CONFIG_KEY_LIBRARY_REFRESH_INTERVAL,
    CONFIG_KEY_MINIMUM_LOG_LEVEL, CONFIG_KEY_MINIMUM_LOG_LEVEL_HTTP,
    CONFIG_KEY_MINIMUM_LOG_LEVEL_SCANNING, CONFIG_KEY_MINIMUM_LOG_LEVEL_SCHEDULING,
    CONFIG_KEY_MINIMUM_LOG_LEVEL_SEARCHING, CONFIG_KEY_MINIMUM_LOG_LEVEL_STREAMING,
    CONFIG_KEY_PAGES_IS_DARK_MODE, CONFIG_KEY_PAGES_LANGUAGE, CONFIG_KEY_PLAYOUT_DAYS_TO_BUILD,
    CONFIG_KEY_PLAYOUT_SCRIPTED_SCHEDULE_TIMEOUT_SECONDS, CONFIG_KEY_PLAYOUT_SKIP_MISSING_ITEMS,
    CONFIG_KEY_XMLTV_BLOCK_BEHAVIOR, CONFIG_KEY_XMLTV_DAYS_TO_BUILD, CONFIG_KEY_XMLTV_TIME_ZONE,
};

use sqlx::sqlite::{
    SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteQueryResult, SqliteRow,
    SqliteSynchronous,
};
use sqlx::{ConnectOptions, Sqlite, SqlitePool};

pub type Db = Sqlite;

pub type DbPool = SqlitePool;

pub type DbRow = SqliteRow;

pub type DbQueryResult = SqliteQueryResult;

pub fn assert_sql_safe(sql: impl AsRef<str>) -> sqlx::AssertSqlSafe<String> {
    sqlx::AssertSqlSafe(sql.as_ref().to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseBackend {
    Sqlite,
}

pub const DATABASE_URL_ENV_VAR: &str = "DATABASE_URL";
pub const DEFAULT_SQLITE_DIR_NAME: &str = ".ersatzrs";
pub const DEFAULT_SQLITE_FILE_NAME: &str = "ErsatzRS.db";
pub(crate) const SQLITE_BUSY_TIMEOUT_MS: u32 = 30_000;
const SQLITE_ONLY_DATABASE_URL_DIAGNOSTIC: &str = "MySQL and MariaDB database URLs are no longer supported. ErsatzRS is permanently SQLite-only; migrate the database to SQLite before starting this version.";

const DEFAULT_SYSTEM_PLAYLIST_GROUP_NAME: &str = "Add-on Lists";
const DEFAULT_FFMPEG_PROFILE_NAME: &str = "1920x1080 x264 ac3 6ch";
/// Mirrors the `Channel."Group"` schema default so repository writes can apply
/// it explicitly instead of relying on `REPLACE INTO` rewriting a NULL bind.
pub const DEFAULT_CHANNEL_GROUP: &str = "ErsatzRS";
const CONFIG_KEY_FFMPEG_DEFAULT_PROFILE_ID: &str = "ffmpeg.default_profile_id";
const CONFIG_KEY_FFMPEG_DEFAULT_RESOLUTION_ID: &str = "ffmpeg.default_resolution_id";
const CONFIG_KEY_FFMPEG_DEFAULT_MPEG_TS_SCRIPT: &str = "ffmpeg.default_mpegts_script";

const ADR0017_DEFAULT_PROFILE_NAMES: [&str; 5] = [
    "1280x720 x264 ac3 6ch",
    DEFAULT_FFMPEG_PROFILE_NAME,
    "1920x1080 x265 10-bit hdr ac3 6ch",
    "3840x2160 x265 ac3 6ch",
    "3840x2160 x265 10-bit hdr ac3 6ch",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DefaultFfmpegProfileSeed {
    name: &'static str,
    width: i32,
    height: i32,
    video_format: i32,
    video_profile: &'static str,
    bit_depth: i32,
    video_bitrate: i32,
    video_buffer_size: i32,
    /// ADR 0064 `OutputDynamicRange`: 0 = `SdrBt709`, 1 = `Hdr10Bt2020Pq`.
    /// Only the two ADR 0017 profiles named `hdr` seed as HDR10; the rest stay
    /// SDR so a fresh database matches what the profile name promises.
    output_dynamic_range: i32,
}

const ADR0017_DEFAULT_PROFILES: [DefaultFfmpegProfileSeed; 5] = [
    DefaultFfmpegProfileSeed {
        name: "1280x720 x264 ac3 6ch",
        width: 1280,
        height: 720,
        video_format: 1,
        video_profile: "high",
        bit_depth: 0,
        video_bitrate: 4000,
        video_buffer_size: 8000,
        output_dynamic_range: 0,
    },
    DefaultFfmpegProfileSeed {
        name: DEFAULT_FFMPEG_PROFILE_NAME,
        width: 1920,
        height: 1080,
        video_format: 1,
        video_profile: "high",
        bit_depth: 0,
        video_bitrate: 8000,
        video_buffer_size: 16000,
        output_dynamic_range: 0,
    },
    DefaultFfmpegProfileSeed {
        name: "1920x1080 x265 10-bit hdr ac3 6ch",
        width: 1920,
        height: 1080,
        video_format: 2,
        video_profile: "main10",
        bit_depth: 1,
        video_bitrate: 10000,
        video_buffer_size: 20000,
        output_dynamic_range: 1,
    },
    DefaultFfmpegProfileSeed {
        name: "3840x2160 x265 ac3 6ch",
        width: 3840,
        height: 2160,
        video_format: 2,
        video_profile: "main",
        bit_depth: 0,
        video_bitrate: 22500,
        video_buffer_size: 45000,
        output_dynamic_range: 0,
    },
    DefaultFfmpegProfileSeed {
        name: "3840x2160 x265 10-bit hdr ac3 6ch",
        width: 3840,
        height: 2160,
        video_format: 2,
        video_profile: "main10",
        bit_depth: 1,
        video_bitrate: 30000,
        video_buffer_size: 60000,
        output_dynamic_range: 1,
    },
];

static SQLITE_MIGRATOR: Migrator = sqlx::migrate!("../../migrations");

#[derive(Debug, Error)]
pub enum DatabaseUrlError {
    #[error("DATABASE_URL must be valid UTF-8")]
    NonUtf8EnvVar,
    #[error("unable to determine the current user's home directory")]
    HomeDirectoryUnavailable,
    #[error("failed to create sqlite data directory at {path}")]
    CreateSqliteDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

#[derive(Debug)]
pub struct StartupDatabase {
    pub database_url: String,
    pub database_backend: DatabaseBackend,
    pub pool: DbPool,
}

#[derive(Debug)]
pub struct MediaServerStartupDatabase {
    pub database_url: String,
    pub database_backend: DatabaseBackend,
    pub pool: DbPool,
    pub schema_status: DatabaseSchemaStatus,
    pub seeded_default_ffmpeg_profiles: bool,
}

#[derive(Debug, Error)]
pub enum DatabaseBootstrapError {
    #[error(transparent)]
    DatabaseUrl(#[from] DatabaseUrlError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DatabaseSchemaStatus {
    pub dirty_version: Option<i64>,
    pub unknown_migrations: Vec<i64>,
    pub mismatched_migrations: Vec<i64>,
}

impl DatabaseSchemaStatus {
    #[must_use]
    pub fn failure_count(&self) -> u32 {
        u32::from(self.dirty_version.is_some())
            + u32::from(!self.unknown_migrations.is_empty())
            + u32::from(!self.mismatched_migrations.is_empty())
    }

    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.failure_count() == 0
    }
}

/// Resolve the startup database URL through startup configuration and otherwise
/// default `SQLite` to `~/.ersatzrs/ErsatzRS.db`.
///
/// # Errors
///
/// Returns an error when the configured database URL is not valid UTF-8, the
/// current user's home directory cannot be determined, or the default `SQLite`
/// data directory cannot be created.
pub fn resolve_database_url() -> Result<String, DatabaseUrlError> {
    let config = crate::startup_config::StartupConfig::load();
    resolve_database_url_from_config(config)
}

#[cfg(test)]
fn resolve_database_url_from_parts(
    database_url: Option<OsString>,
    home_dir: Option<PathBuf>,
) -> Result<String, DatabaseUrlError> {
    resolve_database_url_from_config(crate::startup_config::StartupConfig {
        database_url,
        home_dir,
    })
}

fn resolve_database_url_from_config(
    config: crate::startup_config::StartupConfig,
) -> Result<String, DatabaseUrlError> {
    if let Some(database_url) = config.database_url {
        return database_url
            .into_string()
            .map_err(|_| DatabaseUrlError::NonUtf8EnvVar);
    }

    let home_dir = config
        .home_dir
        .ok_or(DatabaseUrlError::HomeDirectoryUnavailable)?;
    let sqlite_dir = default_sqlite_data_dir(&home_dir);
    std::fs::create_dir_all(&sqlite_dir).map_err(|source| {
        DatabaseUrlError::CreateSqliteDirectory {
            path: sqlite_dir.clone(),
            source,
        }
    })?;

    Ok(default_sqlite_database_url(
        &sqlite_dir.join(DEFAULT_SQLITE_FILE_NAME),
    ))
}

fn default_sqlite_data_dir(home_dir: &Path) -> PathBuf {
    home_dir.join(DEFAULT_SQLITE_DIR_NAME)
}

fn default_sqlite_database_url(path: &Path) -> String {
    format!("sqlite:{}", path.display())
}

#[must_use]
pub fn database_backend(_database_url: &str) -> DatabaseBackend {
    DatabaseBackend::Sqlite
}

fn database_url_uses_removed_backend(database_url: &str) -> bool {
    database_url.split_once(':').is_some_and(|(scheme, _)| {
        matches!(scheme.to_ascii_lowercase().as_str(), "mysql" | "mariadb")
    })
}

fn reject_removed_database_backend(database_url: &str) -> Result<(), sqlx::Error> {
    if database_url_uses_removed_backend(database_url) {
        return Err(sqlx::Error::Configuration(
            SQLITE_ONLY_DATABASE_URL_DIAGNOSTIC.into(),
        ));
    }

    Ok(())
}

/// Open a database pool and run all pending migrations.
///
/// # Errors
///
/// Returns an error if the URL selects a removed database backend, the database
/// cannot be opened, or migrations fail.
pub async fn init(database_url: &str) -> Result<DbPool, sqlx::Error> {
    let database_backend = database_backend(database_url);
    let pool = connect_database(database_url, database_backend).await?;
    run_migrations(&pool, database_backend).await?;
    Ok(pool)
}

/// Resolve the startup database URL, detect the backend, and open the pooled
/// connection with migrations applied.
///
/// # Errors
///
/// Returns an error when the startup database URL cannot be resolved, the
/// backend is unsupported, or migrations fail.
pub async fn open_startup_database() -> Result<StartupDatabase, DatabaseBootstrapError> {
    let database_url = resolve_database_url()?;
    let database_backend = database_backend(&database_url);
    let pool = init(&database_url).await?;

    Ok(StartupDatabase {
        database_url,
        database_backend,
        pool,
    })
}

/// Apply the media server defaults after migrations. Unlike ErsatzTV's
/// `DbInitializer.cs` (lines 122–133), startup never creates channels (ADR 0149).
///
/// # Errors
///
/// Returns an error when startup database resolution, migrations, or default
/// data initialization fail.
pub async fn bootstrap_media_server_database(
) -> Result<MediaServerStartupDatabase, DatabaseBootstrapError> {
    bootstrap_media_server_database_from_url(resolve_database_url()?).await
}

async fn bootstrap_media_server_database_from_url(
    database_url: String,
) -> Result<MediaServerStartupDatabase, DatabaseBootstrapError> {
    let database_backend = database_backend(&database_url);
    let pool = connect_database(&database_url, database_backend).await?;
    let schema_status = inspect_database_schema(&pool, database_backend).await?;
    let mut seeded_default_ffmpeg_profiles = false;

    if schema_status.is_ready() {
        run_migrations(&pool, database_backend).await?;
        seeded_default_ffmpeg_profiles = initialize_media_server_database(&pool).await?;
    }

    Ok(MediaServerStartupDatabase {
        database_url,
        database_backend,
        pool,
        schema_status,
        seeded_default_ffmpeg_profiles,
    })
}

fn sqlite_connect_options(database_url: &str) -> Result<SqliteConnectOptions, sqlx::Error> {
    Ok(database_url
        .parse::<SqliteConnectOptions>()?
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(Duration::from_millis(u64::from(SQLITE_BUSY_TIMEOUT_MS)))
        .journal_mode(SqliteJournalMode::Wal)
        .synchronous(SqliteSynchronous::Normal)
        .disable_statement_logging())
}

async fn connect_sqlite(database_url: &str) -> Result<DbPool, sqlx::Error> {
    SqlitePoolOptions::new()
        .connect_with(sqlite_connect_options(database_url)?)
        .await
}

async fn connect_database(
    database_url: &str,
    database_backend: DatabaseBackend,
) -> Result<DbPool, sqlx::Error> {
    reject_removed_database_backend(database_url)?;
    match database_backend {
        DatabaseBackend::Sqlite => connect_sqlite(database_url).await,
    }
}

async fn run_migrations(
    pool: &DbPool,
    database_backend: DatabaseBackend,
) -> Result<(), sqlx::Error> {
    // SQLx commits each migration independently. Persist the first-start decision
    // before migration 0001 so process death or a scanner-first start can retry.
    let mut first_start = false;
    if !migrations_table_exists(pool, database_backend).await? {
        let mut tx = begin_write(pool).await?;
        let empty: bool = sqlx::query_scalar(
            "SELECT NOT EXISTS (SELECT 1 FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*')",
        )
        .fetch_one(&mut *tx)
        .await?;
        if empty {
            first_start = true;
            sqlx::query(r#"CREATE TABLE "OfficialAddonFirstStart" ("Id" INTEGER PRIMARY KEY)"#)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
    }
    migrator_for_backend(database_backend).run(pool).await?;
    // Never infer a clean install from a missing setting or an empty channel list.
    // Scanner-first startup uses this same path. An interrupted migration fails
    // closed for this optional prompt without changing the add-on source policy.
    if first_start {
        ensure_config_value(
            pool,
            ersatzrs_domain::CONFIG_KEY_FIRST_CHANNEL_SETUP,
            "welcome",
        )
        .await?;
    }
    Ok(())
}

/// Inspect the migrations metadata table for downgrade or partially applied
/// schema problems.
///
/// # Errors
///
/// Returns an error when the migrations metadata cannot be read.
pub async fn inspect_database_schema(
    pool: &DbPool,
    database_backend: DatabaseBackend,
) -> Result<DatabaseSchemaStatus, sqlx::Error> {
    if !migrations_table_exists(pool, database_backend).await? {
        return Ok(DatabaseSchemaStatus::default());
    }

    let applied_rows = sqlx::query_as::<_, (i64, i64, Vec<u8>)>(
        r"SELECT version, CASE WHEN success THEN 1 ELSE 0 END AS success, checksum FROM _sqlx_migrations ORDER BY version",
    )
    .fetch_all(pool)
    .await?;

    let known_migrations = migrator_for_backend(database_backend)
        .iter()
        .map(|migration| (migration.version, migration.checksum.as_ref().to_vec()))
        .collect::<std::collections::HashMap<_, _>>();

    let dirty_version = applied_rows
        .iter()
        .find_map(|(version, success, _checksum)| (*success == 0).then_some(*version));
    let unknown_migrations = applied_rows
        .iter()
        .map(|(version, _success, _checksum)| *version)
        .filter(|version| !known_migrations.contains_key(version))
        .collect();
    let mismatched_migrations = applied_rows
        .into_iter()
        .filter_map(|(version, _success, checksum)| {
            known_migrations
                .get(&version)
                .filter(|known_checksum| known_checksum.as_slice() != checksum.as_slice())
                .map(|_known_checksum| version)
        })
        .collect();

    Ok(DatabaseSchemaStatus {
        dirty_version,
        unknown_migrations,
        mismatched_migrations,
    })
}

async fn migrations_table_exists(
    pool: &DbPool,
    database_backend: DatabaseBackend,
) -> Result<bool, sqlx::Error> {
    let DatabaseBackend::Sqlite = database_backend;
    let exists: i64 = sqlx::query_scalar(
        r"SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'",
    )
    .fetch_one(pool)
    .await?;

    Ok(exists > 0)
}

fn migrator_for_backend(database_backend: DatabaseBackend) -> &'static Migrator {
    let DatabaseBackend::Sqlite = database_backend;
    &SQLITE_MIGRATOR
}

#[must_use]
#[allow(clippy::needless_pass_by_value)]
pub fn last_insert_id(result: DbQueryResult) -> i64 {
    result.last_insert_rowid()
}

/// Begin a transaction that is going to write.
///
/// `SQLite` starts an ordinary transaction in deferred mode, which takes a read
/// snapshot on its first statement and only tries to acquire the write lock
/// later. If any other connection commits in between, that upgrade fails
/// immediately with `SQLITE_BUSY` and `busy_timeout` does not apply, because
/// waiting could never resolve it — the transaction has to be abandoned and
/// retried. A transaction that reads before it writes is therefore unreliable
/// under concurrency, which is exactly the shape of most write paths here.
///
/// Starting the transaction as `BEGIN IMMEDIATE` takes the write lock up
/// front, where `busy_timeout` does apply, so concurrent writers queue instead
/// of failing. Use this for any transaction that writes; keep the plain
/// `begin()` for read-only transactions so they stay concurrent.
///
/// # Errors
///
/// Returns an error when the transaction cannot be started.
pub async fn begin_write(pool: &DbPool) -> Result<sqlx::Transaction<'static, Db>, sqlx::Error> {
    pool.begin_with("BEGIN IMMEDIATE").await
}

#[allow(clippy::unused_async)]
pub(crate) async fn inserted_id(
    transaction: &mut sqlx::Transaction<'_, Db>,
    result: DbQueryResult,
) -> Result<i64, sqlx::Error> {
    let _ = transaction;
    Ok(result.last_insert_rowid())
}

#[must_use]
pub fn random_order_expression(database_backend: DatabaseBackend) -> &'static str {
    let DatabaseBackend::Sqlite = database_backend;
    "RANDOM()"
}

/// Lazily create a `SQLite` pool for tests and server-function contexts that do
/// not need migrations.
///
/// # Errors
///
/// Returns an error when the `SQLite` URL cannot be parsed by the selected
/// database driver.
pub fn lazy_sqlite_pool(database_url: &str) -> Result<DbPool, sqlx::Error> {
    Ok(SqlitePoolOptions::new().connect_lazy_with(sqlite_connect_options(database_url)?))
}

async fn initialize_media_server_database(pool: &DbPool) -> Result<bool, sqlx::Error> {
    ensure_system_playlist_group(pool).await?;

    let default_resolution_id = ensure_default_resolution(pool).await?;
    ensure_config_value(
        pool,
        CONFIG_KEY_FFMPEG_DEFAULT_RESOLUTION_ID,
        &default_resolution_id.to_string(),
    )
    .await?;

    let (default_profile_id, seeded_default_ffmpeg_profiles) =
        ensure_default_ffmpeg_profile(pool).await?;
    ensure_config_value(
        pool,
        CONFIG_KEY_FFMPEG_DEFAULT_PROFILE_ID,
        &default_profile_id.to_string(),
    )
    .await?;

    for (key, value) in [
        (CONFIG_KEY_FFMPEG_SAVE_REPORTS, "False"),
        (CONFIG_KEY_FFMPEG_PREFERRED_LANGUAGE_CODE, "eng"),
        (CONFIG_KEY_FFMPEG_PREFERRED_SUBTITLE_LANGUAGE_CODE, ""),
        (CONFIG_KEY_FFMPEG_FALLBACK_SUBTITLE_LANGUAGE_CODE, ""),
        (CONFIG_KEY_FFMPEG_USE_EMBEDDED_SUBTITLES, "True"),
        (CONFIG_KEY_FFMPEG_EXTRACT_EMBEDDED_SUBTITLES, "False"),
        (CONFIG_KEY_FFMPEG_PROBE_FOR_INTERLACED_FRAMES, "False"),
        (CONFIG_KEY_FFMPEG_SEGMENTER_TIMEOUT, "60"),
        (CONFIG_KEY_FFMPEG_WORK_AHEAD_SEGMENTERS, "1"),
        (CONFIG_KEY_FFMPEG_ACTIVE_TRANSCODE_LIMIT, "2"),
        (CONFIG_KEY_FFMPEG_INITIAL_SEGMENT_COUNT, "1"),
        (CONFIG_KEY_FFMPEG_HLS_DIRECT_OUTPUT_FORMAT, "2"),
        (CONFIG_KEY_FFMPEG_DEFAULT_MPEG_TS_SCRIPT, "default"),
        (CONFIG_KEY_PAGES_IS_DARK_MODE, "True"),
        (CONFIG_KEY_PAGES_LANGUAGE, "en-us"),
        (CONFIG_KEY_LIBRARY_REFRESH_INTERVAL, "6"),
        (CONFIG_KEY_PLAYOUT_DAYS_TO_BUILD, "2"),
        (CONFIG_KEY_PLAYOUT_SKIP_MISSING_ITEMS, "False"),
        (CONFIG_KEY_PLAYOUT_SCRIPTED_SCHEDULE_TIMEOUT_SECONDS, "30"),
        (CONFIG_KEY_XMLTV_DAYS_TO_BUILD, "2"),
        (CONFIG_KEY_XMLTV_TIME_ZONE, "Local"),
        (CONFIG_KEY_XMLTV_BLOCK_BEHAVIOR, "SplitTimeEvenly"),
    ] {
        ensure_config_value(pool, key, value).await?;
    }

    for key in [
        CONFIG_KEY_MINIMUM_LOG_LEVEL,
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SCANNING,
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SCHEDULING,
        CONFIG_KEY_MINIMUM_LOG_LEVEL_SEARCHING,
        CONFIG_KEY_MINIMUM_LOG_LEVEL_STREAMING,
        CONFIG_KEY_MINIMUM_LOG_LEVEL_HTTP,
    ] {
        ensure_config_value(pool, key, crate::logging::default_logging_level()).await?;
    }

    Ok(seeded_default_ffmpeg_profiles)
}

async fn ensure_system_playlist_group(pool: &DbPool) -> Result<i64, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "PlaylistGroup" WHERE "IsSystem" = 1 ORDER BY "Id" LIMIT 1"#,
    )
    .fetch_optional(pool)
    .await?
    {
        return Ok(id);
    }

    sqlx::query(r#"INSERT INTO "PlaylistGroup" ("Name", "IsSystem") VALUES (?, 1)"#)
        .bind(DEFAULT_SYSTEM_PLAYLIST_GROUP_NAME)
        .execute(pool)
        .await?;

    sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "PlaylistGroup" WHERE "IsSystem" = 1 ORDER BY "Id" LIMIT 1"#,
    )
    .fetch_one(pool)
    .await
}

async fn ensure_default_resolution(pool: &DbPool) -> Result<i64, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "Resolution"
           WHERE "Width" = 1920 AND "Height" = 1080
           ORDER BY "Id"
           LIMIT 1"#,
    )
    .fetch_optional(pool)
    .await?
    {
        return Ok(id);
    }

    let count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Resolution""#)
        .fetch_one(pool)
        .await?;

    if count == 0 {
        for (id, name, width, height) in [
            (1_i64, "720x480", 720_i32, 480_i32),
            (2_i64, "1280x720", 1280_i32, 720_i32),
            (3_i64, "1920x1080", 1920_i32, 1080_i32),
            (4_i64, "3840x2160", 3840_i32, 2160_i32),
        ] {
            sqlx::query(
                r#"INSERT INTO "Resolution" ("Id", "Name", "IsCustom", "Width", "Height")
                   VALUES (?, ?, 0, ?, ?)"#,
            )
            .bind(id)
            .bind(name)
            .bind(width)
            .bind(height)
            .execute(pool)
            .await?;
        }
    } else {
        sqlx::query(
            r#"INSERT INTO "Resolution" ("Name", "IsCustom", "Width", "Height")
               VALUES ('1920x1080', 0, 1920, 1080)"#,
        )
        .execute(pool)
        .await?;
    }

    sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "Resolution"
           WHERE "Width" = 1920 AND "Height" = 1080
           ORDER BY "Id"
           LIMIT 1"#,
    )
    .fetch_one(pool)
    .await
}

async fn ensure_resolution(
    pool: &DbPool,
    name: &str,
    width: i32,
    height: i32,
) -> Result<i64, sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "Resolution"
           WHERE "Width" = ? AND "Height" = ?
           ORDER BY "Id"
           LIMIT 1"#,
    )
    .bind(width)
    .bind(height)
    .fetch_optional(pool)
    .await?
    {
        return Ok(id);
    }

    sqlx::query(
        r#"INSERT INTO "Resolution" ("Name", "IsCustom", "Width", "Height")
           VALUES (?, 0, ?, ?)"#,
    )
    .bind(name)
    .bind(width)
    .bind(height)
    .execute(pool)
    .await?;

    sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "Resolution"
           WHERE "Width" = ? AND "Height" = ?
           ORDER BY "Id"
           LIMIT 1"#,
    )
    .bind(width)
    .bind(height)
    .fetch_one(pool)
    .await
}

async fn ensure_default_ffmpeg_profile(pool: &DbPool) -> Result<(i64, bool), sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "FFmpegProfile" WHERE "Name" = ? ORDER BY "Id" LIMIT 1"#,
    )
    .bind(DEFAULT_FFMPEG_PROFILE_NAME)
    .fetch_optional(pool)
    .await?
    {
        return Ok((id, false));
    }

    let profile_count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "FFmpegProfile""#)
        .fetch_one(pool)
        .await?;

    if profile_count > 0 {
        let id = sqlx::query_scalar::<_, i64>(
            r#"SELECT "Id" FROM "FFmpegProfile" ORDER BY "Id" LIMIT 1"#,
        )
        .fetch_one(pool)
        .await?;
        return Ok((id, false));
    }

    for profile in ADR0017_DEFAULT_PROFILES {
        let resolution_id =
            ensure_resolution(pool, profile.name, profile.width, profile.height).await?;
        insert_default_ffmpeg_profile(pool, profile, resolution_id, HardwareAccelerationKind::None)
            .await?;
    }

    let id = sqlx::query_scalar::<_, i64>(
        r#"SELECT "Id" FROM "FFmpegProfile" WHERE "Name" = ? ORDER BY "Id" LIMIT 1"#,
    )
    .bind(DEFAULT_FFMPEG_PROFILE_NAME)
    .fetch_one(pool)
    .await?;

    Ok((id, true))
}

async fn insert_default_ffmpeg_profile(
    pool: &DbPool,
    profile: DefaultFfmpegProfileSeed,
    resolution_id: i64,
    hardware_acceleration: HardwareAccelerationKind,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        r#"INSERT INTO "FFmpegProfile" (
            "AudioBitrate", "AudioBufferSize", "AudioChannels", "AudioFormat",
            "AudioSampleRate", "BitDepth", "DeinterlaceVideo", "HardwareAcceleration",
            "Name", "NormalizeFramerate", "NormalizeLoudnessMode",
            "QsvExtraHardwareFrames", "ResolutionId", "ScalingBehavior", "ThreadCount",
            "VaapiDevice", "VaapiDriver", "VideoBitrate", "VideoBufferSize",
            "VideoFormat", "VideoProfile", "VideoPreset", "VideoTune", "AllowBFrames",
            "VaapiDisplay", "TonemapAlgorithm", "TargetLoudness", "PadMode",
            "TranscodeAudio", "NormalizeColors", "TranscodeVideo", "OutputDynamicRange"
           ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
    )
    .bind(640_i32)
    .bind(640_i32)
    .bind(6_i32)
    .bind(2_i32)
    .bind(48_i32)
    .bind(profile.bit_depth)
    .bind(1_i32)
    .bind(hardware_acceleration as i32)
    .bind(profile.name)
    .bind(0_i32)
    .bind(0_i32)
    .bind(64_i32)
    .bind(resolution_id)
    .bind(0_i32)
    .bind(0_i32)
    .bind(Option::<&str>::None)
    .bind(0_i32)
    .bind(profile.video_bitrate)
    .bind(profile.video_buffer_size)
    .bind(profile.video_format)
    .bind(profile.video_profile)
    .bind("veryfast")
    .bind(Option::<&str>::None)
    // AllowBFrames: on by default, as upstream FFmpegProfile.New (048be561).
    .bind(1_i32)
    .bind(Option::<&str>::None)
    .bind(0_i32)
    .bind(Option::<f64>::None)
    .bind(1_i32)
    .bind(1_i32)
    .bind(1_i32)
    .bind(1_i32)
    .bind(profile.output_dynamic_range)
    .execute(pool)
    .await?;

    Ok(())
}

/// Apply the startup-detected encoder choice to freshly seeded ADR 0017
/// profiles.
///
/// The caller must only invoke this for the same startup that inserted the
/// default profiles. Existing databases are intentionally left alone.
///
/// # Errors
///
/// Returns an error when the update query fails.
pub async fn apply_default_ffmpeg_profile_hardware_acceleration(
    pool: &DbPool,
    acceleration: HardwareAccelerationKind,
) -> Result<(), sqlx::Error> {
    let acceleration = acceleration as i32;
    let (video_preset, video_tune) = default_profile_video_options_for_acceleration(acceleration);
    for name in ADR0017_DEFAULT_PROFILE_NAMES {
        sqlx::query(
            r#"UPDATE "FFmpegProfile"
               SET "HardwareAcceleration" = ?, "VideoPreset" = ?, "VideoTune" = ?
               WHERE "Name" = ?"#,
        )
        .bind(acceleration)
        .bind(video_preset)
        .bind(video_tune)
        .bind(name)
        .execute(pool)
        .await?;
    }

    Ok(())
}

/// Seed-time encoder preset and tune for a detected acceleration (ADR 0017 v5).
///
/// These are *fresh-database* values only. The `llhp`/`llhq` compatibility
/// mapping in [ADR 0063](../../../docs/adr/0063-ffmpeg-9-runtime-and-profile-options.md)
/// exists to preserve already-saved profiles bit-exactly and deliberately does
/// **not** apply here: it produced `p7` + `ll`, which is the slowest NVENC
/// preset paired with the low-latency tune. ErsatzRS serves 4-second HLS
/// segments, so encoder latency is never the constraint, and `ll` trades away
/// compression efficiency to buy latency that the segmenter does not spend.
const fn default_profile_video_options_for_acceleration(
    acceleration: i32,
) -> (Option<&'static str>, Option<&'static str>) {
    match acceleration {
        // Software (libx264/libx265). `veryfast` keeps a software-only host
        // realtime, including the 2160p seeds.
        0 => (Some("veryfast"), None),
        // QSV target usage. `veryfast` is TU7 — the fastest, lowest-quality
        // setting on a fixed-function encoder where TU4 costs almost nothing.
        1 => (Some("medium"), None),
        // NVENC. `p5` ("slow, good quality") is one step above FFmpeg 9's own
        // `p4` default and stays realtime at 2160p10 on Turing and newer;
        // `hq` is FFmpeg 9's default tune.
        2 => (Some("p5"), Some("hq")),
        _ => (None, None),
    }
}

async fn ensure_config_value(pool: &DbPool, key: &str, value: &str) -> Result<(), sqlx::Error> {
    let exists =
        sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(key)
            .fetch_one(pool)
            .await?;

    if exists == 0 {
        sqlx::query(r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)"#)
            .bind(key)
            .bind(value)
            .execute(pool)
            .await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        apply_default_ffmpeg_profile_hardware_acceleration,
        bootstrap_media_server_database_from_url, connect_database, database_backend, init,
        initialize_media_server_database, inspect_database_schema, lazy_sqlite_pool,
        resolve_database_url_from_parts, DatabaseBackend, DatabaseUrlError, DbRow,
        DEFAULT_SQLITE_DIR_NAME, DEFAULT_SQLITE_FILE_NAME, SQLITE_BUSY_TIMEOUT_MS,
    };
    use ersatzrs_domain::HardwareAccelerationKind;
    use sqlx::Row;
    use std::ffi::OsString;

    #[derive(Clone, Copy)]
    struct ExpectedProfile<'a> {
        name: &'a str,
        width: i32,
        height: i32,
        video_format: i32,
        video_profile: &'a str,
        bit_depth: i32,
        bitrate: i32,
        buffer_size: i32,
    }

    #[test]
    fn sqlite_urls_map_to_sqlite_backend() {
        assert_eq!(
            database_backend("sqlite://ersatzrs.db"),
            DatabaseBackend::Sqlite
        );
    }

    #[tokio::test]
    async fn fresh_sqlite_schema_contains_uniform_metadata_facets() {
        let pool = init("sqlite::memory:").await.expect("migrate fresh schema");
        let ffmpeg_columns = sqlx::query(r#"PRAGMA table_info("FFmpegProfile")"#)
            .fetch_all(&pool)
            .await
            .expect("ffmpeg profile table info")
            .into_iter()
            .map(|row| row.get::<String, _>("name"))
            .collect::<Vec<_>>();
        assert!(ffmpeg_columns.iter().any(|column| column == "VideoTune"));
        for table in [
            "EpisodeMetadata",
            "MusicVideoMetadata",
            "SongMetadata",
            "ImageMetadata",
        ] {
            let sql = format!(r#"PRAGMA table_info("{table}")"#);
            let columns = sqlx::query(super::assert_sql_safe(sql))
                .fetch_all(&pool)
                .await
                .expect("table info")
                .into_iter()
                .map(|row| row.get::<String, _>("name"))
                .collect::<Vec<_>>();
            assert!(columns.iter().any(|column| column == "ContentRating"));
        }
        for table in ["MusicLabel", "MetadataLanguage"] {
            let exists: i64 = sqlx::query_scalar(
                r"SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?",
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .expect("table exists");
            assert_eq!(exists, 1, "missing {table}");
            let indexes: i64 = sqlx::query_scalar(
                r"SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND tbl_name = ?",
            )
            .bind(table)
            .fetch_one(&pool)
            .await
            .expect("index count");
            assert!(indexes >= 10, "expected owner indexes for {table}");
        }
    }

    #[tokio::test]
    async fn existing_sqlite_profiles_upgrade_to_ffmpeg_9_options() {
        const FFMPEG_9_PROFILE_VERSION: i64 = 202_608_051_900;
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("connect upgrade database");
        let previous = sqlx::migrate::Migrator::with_migrations(
            super::SQLITE_MIGRATOR
                .iter()
                .filter(|migration| migration.version < FFMPEG_9_PROFILE_VERSION)
                .cloned()
                .collect(),
        );
        previous.run(&pool).await.expect("migrate previous schema");
        sqlx::query(r#"INSERT INTO "Resolution" ("Id", "Name", "Width", "Height") VALUES (801, 'test', 1920, 1080)"#)
            .execute(&pool)
            .await
            .expect("seed resolution");
        for (id, preset) in [(802_i64, "llhp"), (803, "LLHQ"), (804, "veryfast")] {
            sqlx::query(
                r#"INSERT INTO "FFmpegProfile" (
                    "Id", "Name", "ThreadCount", "TranscodeVideo", "TranscodeAudio",
                    "ResolutionId", "ScalingBehavior", "VideoFormat", "AudioFormat",
                    "VideoBitrate", "VideoBufferSize", "AudioBitrate", "AudioBufferSize",
                    "NormalizeLoudnessMode", "AudioChannels", "AudioSampleRate",
                    "HardwareAcceleration", "QsvExtraHardwareFrames", "VaapiDriver",
                    "TonemapAlgorithm", "AllowBFrames", "BitDepth", "NormalizeFramerate",
                    "NormalizeColors", "DeinterlaceVideo", "PadMode", "VideoPreset"
                ) VALUES (?, ?, 0, 1, 1, 801, 0, 1, 1, 4000, 8000, 192, 384,
                    0, 2, 48, 2, 64, 0, 0, 0, 0, 1, 1, 1, 0, ?)"#,
            )
            .bind(id)
            .bind(format!("profile-{id}"))
            .bind(preset)
            .execute(&pool)
            .await
            .expect("seed legacy profile");
        }

        super::SQLITE_MIGRATOR
            .run(&pool)
            .await
            .expect("apply FFmpeg 9 profile migration");
        let rows =
            sqlx::query(r#"SELECT "VideoPreset", "VideoTune" FROM "FFmpegProfile" ORDER BY "Id""#)
                .fetch_all(&pool)
                .await
                .expect("load migrated profiles");
        assert_eq!(rows[0].get::<String, _>("VideoPreset"), "p1");
        assert_eq!(rows[0].get::<String, _>("VideoTune"), "ll");
        assert_eq!(rows[1].get::<String, _>("VideoPreset"), "p7");
        assert_eq!(rows[1].get::<String, _>("VideoTune"), "ll");
        assert_eq!(rows[2].get::<String, _>("VideoPreset"), "veryfast");
        assert_eq!(rows[2].get::<Option<String>, _>("VideoTune"), None);
    }

    #[tokio::test]
    async fn existing_sqlite_profiles_allow_b_frames_after_upgrade() {
        // Upstream 048be561 enables Allow B-Frames on every existing profile.
        const ALLOW_B_FRAMES_VERSION: i64 = 202_612_142_330;
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("connect upgrade database");
        let previous = sqlx::migrate::Migrator::with_migrations(
            super::SQLITE_MIGRATOR
                .iter()
                .filter(|migration| migration.version < ALLOW_B_FRAMES_VERSION)
                .cloned()
                .collect(),
        );
        previous.run(&pool).await.expect("migrate previous schema");
        sqlx::query(r#"INSERT INTO "Resolution" ("Id", "Name", "Width", "Height") VALUES (811, 'test', 1920, 1080)"#)
            .execute(&pool)
            .await
            .expect("seed resolution");
        for (id, allow_b_frames) in [(812_i64, 0_i32), (813, 1)] {
            sqlx::query(
                r#"INSERT INTO "FFmpegProfile" (
                    "Id", "Name", "ThreadCount", "TranscodeVideo", "TranscodeAudio",
                    "ResolutionId", "ScalingBehavior", "VideoFormat", "AudioFormat",
                    "VideoBitrate", "VideoBufferSize", "AudioBitrate", "AudioBufferSize",
                    "NormalizeLoudnessMode", "AudioChannels", "AudioSampleRate",
                    "HardwareAcceleration", "QsvExtraHardwareFrames", "VaapiDriver",
                    "TonemapAlgorithm", "AllowBFrames", "BitDepth", "NormalizeFramerate",
                    "NormalizeColors", "DeinterlaceVideo", "PadMode", "VideoPreset"
                ) VALUES (?, ?, 0, 1, 1, 811, 0, 1, 1, 4000, 8000, 192, 384,
                    0, 2, 48, 0, 64, 0, 0, ?, 0, 1, 1, 1, 0, 'veryfast')"#,
            )
            .bind(id)
            .bind(format!("profile-{id}"))
            .bind(allow_b_frames)
            .execute(&pool)
            .await
            .expect("seed existing profile");
        }

        super::SQLITE_MIGRATOR
            .run(&pool)
            .await
            .expect("apply Allow B-Frames migration");
        let allowed: Vec<i64> =
            sqlx::query_scalar(r#"SELECT "AllowBFrames" FROM "FFmpegProfile" ORDER BY "Id""#)
                .fetch_all(&pool)
                .await
                .expect("load migrated profiles");
        assert_eq!(allowed, vec![1, 1]);
    }

    #[tokio::test]
    async fn existing_sqlite_profiles_default_to_sdr_output_dynamic_range() {
        // ADR 0064: the migration is additive and must not change what an
        // existing channel already streams. Every pre-existing row, including
        // one named `hdr`, keeps the SDR behavior the pipeline produced before
        // the contract existed.
        const OUTPUT_DYNAMIC_RANGE_VERSION: i64 = 202_608_071_200;
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("connect upgrade database");
        let previous = sqlx::migrate::Migrator::with_migrations(
            super::SQLITE_MIGRATOR
                .iter()
                .filter(|migration| migration.version < OUTPUT_DYNAMIC_RANGE_VERSION)
                .cloned()
                .collect(),
        );
        previous.run(&pool).await.expect("migrate previous schema");
        sqlx::query(r#"INSERT INTO "Resolution" ("Id", "Name", "Width", "Height") VALUES (901, 'test', 1920, 1080)"#)
            .execute(&pool)
            .await
            .expect("seed resolution");
        for (id, name) in [
            (902_i64, "1920x1080 x265 10-bit hdr ac3 6ch"),
            (903, "plain sdr profile"),
        ] {
            sqlx::query(
                r#"INSERT INTO "FFmpegProfile" (
                    "Id", "Name", "ThreadCount", "TranscodeVideo", "TranscodeAudio",
                    "ResolutionId", "ScalingBehavior", "VideoFormat", "AudioFormat",
                    "VideoBitrate", "VideoBufferSize", "AudioBitrate", "AudioBufferSize",
                    "NormalizeLoudnessMode", "AudioChannels", "AudioSampleRate",
                    "HardwareAcceleration", "QsvExtraHardwareFrames", "VaapiDriver",
                    "TonemapAlgorithm", "AllowBFrames", "BitDepth", "NormalizeFramerate",
                    "NormalizeColors", "DeinterlaceVideo", "PadMode", "VideoPreset"
                ) VALUES (?, ?, 0, 1, 1, 901, 0, 2, 1, 10000, 20000, 192, 384,
                    0, 2, 48, 0, 64, 0, 0, 0, 1, 1, 1, 1, 0, 'veryfast')"#,
            )
            .bind(id)
            .bind(name)
            .execute(&pool)
            .await
            .expect("seed legacy profile");
        }

        super::SQLITE_MIGRATOR
            .run(&pool)
            .await
            .expect("apply output dynamic range migration");

        let rows = sqlx::query(
            r#"SELECT "Name", "OutputDynamicRange" FROM "FFmpegProfile" ORDER BY "Id""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load migrated profiles");
        assert_eq!(rows.len(), 2);
        for row in &rows {
            assert_eq!(
                row.get::<i32, _>("OutputDynamicRange"),
                0,
                "existing profile {} must stay SdrBt709",
                row.get::<String, _>("Name")
            );
        }
    }

    #[tokio::test]
    async fn fresh_database_seeds_only_the_adr_0017_hdr_profiles_as_hdr10() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("connect fresh database");
        super::SQLITE_MIGRATOR
            .run(&pool)
            .await
            .expect("migrate fresh schema");
        super::ensure_default_ffmpeg_profile(&pool)
            .await
            .expect("seed default profiles");

        let rows = sqlx::query(
            r#"SELECT "Name", "OutputDynamicRange" FROM "FFmpegProfile" ORDER BY "Id""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load seeded profiles");

        let hdr10: Vec<String> = rows
            .iter()
            .filter(|row| row.get::<i32, _>("OutputDynamicRange") == 1)
            .map(|row| row.get::<String, _>("Name"))
            .collect();

        assert_eq!(
            hdr10,
            vec![
                "1920x1080 x265 10-bit hdr ac3 6ch".to_owned(),
                "3840x2160 x265 10-bit hdr ac3 6ch".to_owned(),
            ],
            "only the two ADR 0017 profiles named `hdr` seed as HDR10"
        );
    }

    #[tokio::test]
    async fn existing_sqlite_schema_upgrades_to_uniform_metadata_facets() {
        const UNIFORM_FACETS_VERSION: i64 = 202_608_051_200;
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("connect upgrade database");
        let previous = sqlx::migrate::Migrator::with_migrations(
            super::SQLITE_MIGRATOR
                .iter()
                .filter(|migration| migration.version < UNIFORM_FACETS_VERSION)
                .cloned()
                .collect(),
        );
        previous.run(&pool).await.expect("migrate previous schema");
        sqlx::query(r#"INSERT INTO "MediaSource" ("Id") VALUES (901)"#)
            .execute(&pool)
            .await
            .expect("seed media source");
        sqlx::query(r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (901)"#)
            .execute(&pool)
            .await
            .expect("seed local source");
        sqlx::query(
            r#"INSERT INTO "Library" ("Id", "MediaKind", "MediaSourceId", "Name")
               VALUES (902, 2, 901, 'Television'), (903, 1, 901, 'Movies')"#,
        )
        .execute(&pool)
        .await
        .expect("seed libraries");
        sqlx::query(r#"INSERT INTO "LocalLibrary" ("Id") VALUES (902), (903)"#)
            .execute(&pool)
            .await
            .expect("seed local libraries");
        sqlx::query(
            r#"INSERT INTO "LibraryPath" ("Id", "Path", "LibraryId")
               VALUES (904, '/tv', 902), (905, '/movies', 903)"#,
        )
        .execute(&pool)
        .await
        .expect("seed library paths");
        sqlx::query(
            r#"INSERT INTO "LibraryFolder" ("Id", "Etag", "LibraryPathId", "Path")
               VALUES (906, 'stale-tv', 904, '/tv/show'),
                      (907, 'keep-movie', 905, '/movies/title')"#,
        )
        .execute(&pool)
        .await
        .expect("seed library folders");
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                r"SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'MusicLabel'",
            )
            .fetch_one(&pool)
            .await
            .expect("query pre-upgrade schema"),
            0
        );

        super::SQLITE_MIGRATOR
            .run(&pool)
            .await
            .expect("apply uniform-facets migration");
        assert_eq!(
            sqlx::query_scalar::<_, i64>(
                r"SELECT COUNT(*) FROM sqlite_master
                   WHERE type = 'table' AND name IN ('MusicLabel', 'MetadataLanguage')",
            )
            .fetch_one(&pool)
            .await
            .expect("query upgraded schema"),
            2
        );
        assert_eq!(
            sqlx::query_scalar::<_, Option<String>>(
                r#"SELECT "Etag" FROM "LibraryFolder" WHERE "Id" = 906"#,
            )
            .fetch_one(&pool)
            .await
            .expect("query television folder ETag"),
            None
        );
        assert_eq!(
            sqlx::query_scalar::<_, Option<String>>(
                r#"SELECT "Etag" FROM "LibraryFolder" WHERE "Id" = 907"#,
            )
            .fetch_one(&pool)
            .await
            .expect("query movie folder ETag"),
            Some("keep-movie".to_owned())
        );
    }

    #[test]
    fn resolve_database_url_prefers_env_override() {
        let resolved = resolve_database_url_from_parts(
            Some(OsString::from("sqlite:///data/ersatzrs.db")),
            None,
        )
        .expect("use env override");

        assert_eq!(resolved, "sqlite:///data/ersatzrs.db");
    }

    #[test]
    fn resolve_database_url_preserves_docker_sqlite_override() {
        let resolved = resolve_database_url_from_parts(
            Some(OsString::from("sqlite:///data/.ersatzrs/ErsatzRS.db")),
            None,
        )
        .expect("use docker database url override");

        assert_eq!(resolved, "sqlite:///data/.ersatzrs/ErsatzRS.db");
        assert_eq!(database_backend(&resolved), DatabaseBackend::Sqlite);
    }

    #[test]
    fn resolve_database_url_defaults_to_hidden_home_dir() {
        let home_dir =
            std::env::temp_dir().join(format!("ersatzrs-db-home-{}", uuid::Uuid::new_v4()));
        let resolved = resolve_database_url_from_parts(None, Some(home_dir.clone()))
            .expect("resolve default sqlite url");

        assert_eq!(
            resolved,
            format!(
                "sqlite:{}",
                home_dir
                    .join(DEFAULT_SQLITE_DIR_NAME)
                    .join(DEFAULT_SQLITE_FILE_NAME)
                    .display()
            )
        );
        assert!(home_dir.join(DEFAULT_SQLITE_DIR_NAME).is_dir());

        std::fs::remove_dir_all(home_dir).expect("clean up test home dir");
    }

    #[test]
    fn resolve_database_url_requires_home_dir_without_override() {
        let error =
            resolve_database_url_from_parts(None, None).expect_err("missing home dir should fail");

        assert!(matches!(error, DatabaseUrlError::HomeDirectoryUnavailable));
    }

    #[test]
    fn resolve_database_url_rejects_non_utf8_env_override() {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;

            let error = resolve_database_url_from_parts(Some(OsString::from_vec(vec![0xff])), None)
                .expect_err("non-utf8 env var should fail");

            assert!(matches!(error, DatabaseUrlError::NonUtf8EnvVar));
        }
    }

    #[tokio::test]
    async fn media_server_initializer_seeds_upstream_defaults() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        let seeded = initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");
        assert!(seeded);

        let resolution_count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Resolution""#)
            .fetch_one(&pool)
            .await
            .expect("load resolution count");
        let profiles = sqlx::query(
            r#"SELECT p."Name", r."Width", r."Height", p."VideoFormat", p."VideoProfile",
                      p."BitDepth", p."VideoBitrate", p."VideoBufferSize",
                      p."AudioFormat", p."AudioBitrate", p."AudioBufferSize",
                      p."AudioChannels", p."AudioSampleRate", p."VideoPreset",
                      p."AllowBFrames", p."DeinterlaceVideo", p."NormalizeFramerate",
                      p."HardwareAcceleration"
               FROM "FFmpegProfile" p
               JOIN "Resolution" r ON r."Id" = p."ResolutionId"
               ORDER BY p."Id""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load default profiles");
        let default_profile_id: i64 = sqlx::query_scalar(
            r#"SELECT "Id" FROM "FFmpegProfile" WHERE "Name" = '1920x1080 x264 ac3 6ch'"#,
        )
        .fetch_one(&pool)
        .await
        .expect("load default profile id");
        let group_name: String = sqlx::query_scalar(
            r#"SELECT "Name" FROM "PlaylistGroup" WHERE "IsSystem" = 1 ORDER BY "Id" LIMIT 1"#,
        )
        .fetch_one(&pool)
        .await
        .expect("load system playlist group");
        let config_rows = sqlx::query(
            r#"SELECT "Key", "Value" FROM "ConfigElement"
               WHERE "Key" IN (
                   'ffmpeg.default_profile_id',
                   'ffmpeg.default_resolution_id',
                   'log.minimum_level',
                   'log.minimum_level.scanning',
                   'log.minimum_level.scheduling',
                   'log.minimum_level.searching',
                   'log.minimum_level.streaming',
                   'log.minimum_level.http',
                   'ffmpeg.save_reports',
                   'ffmpeg.preferred_language_code',
                   'ffmpeg.preferred_subtitle_language_code',
                   'ffmpeg.fallback_subtitle_language_code',
                   'ffmpeg.use_embedded_subtitles',
                   'ffmpeg.extract_embedded_subtitles',
                   'ffmpeg.probe_for_interlaced_frames',
                   'ffmpeg.segmenter.timeout_seconds',
                   'ffmpeg.segmenter.work_ahead_limit',
                   'ffmpeg.segmenter.active_transcode_limit',
                   'ffmpeg.segmenter.initial_segment_count',
                   'ffmpeg.hls_direct.output_format',
                   'ffmpeg.default_mpegts_script',
                   'pages.is_dark_mode',
                   'pages.language',
                   'scanner.library_refresh_interval',
                   'playout.days_to_build',
                   'playout.skip_missing_items',
                   'playout.scripted_schedule_timeout_seconds',
                   'xmltv.days_to_build',
                   'xmltv.time_zone',
                   'xmltv.block_behavior'
               )
               ORDER BY "Key""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load config rows");

        assert_eq!(resolution_count, 4);
        assert_default_ffmpeg_profiles(&profiles);
        assert_eq!(group_name, "Add-on Lists");
        let config_rows: std::collections::HashMap<String, String> = config_rows
            .into_iter()
            .map(|row| {
                (
                    row.try_get("Key").expect("config key"),
                    row.try_get::<Option<String>, _>("Value")
                        .expect("config value")
                        .expect("config value present"),
                )
            })
            .collect();

        assert_default_config_rows(&config_rows, default_profile_id);
    }

    fn assert_default_ffmpeg_profiles(profiles: &[DbRow]) {
        assert_eq!(profiles.len(), 5);
        assert_profile_row(
            &profiles[0],
            ExpectedProfile {
                name: "1280x720 x264 ac3 6ch",
                width: 1280,
                height: 720,
                video_format: 1,
                video_profile: "high",
                bit_depth: 0,
                bitrate: 4000,
                buffer_size: 8000,
            },
        );
        assert_profile_row(
            &profiles[1],
            ExpectedProfile {
                name: "1920x1080 x264 ac3 6ch",
                width: 1920,
                height: 1080,
                video_format: 1,
                video_profile: "high",
                bit_depth: 0,
                bitrate: 8000,
                buffer_size: 16000,
            },
        );
        assert_profile_row(
            &profiles[2],
            ExpectedProfile {
                name: "1920x1080 x265 10-bit hdr ac3 6ch",
                width: 1920,
                height: 1080,
                video_format: 2,
                video_profile: "main10",
                bit_depth: 1,
                bitrate: 10000,
                buffer_size: 20000,
            },
        );
        assert_profile_row(
            &profiles[3],
            ExpectedProfile {
                name: "3840x2160 x265 ac3 6ch",
                width: 3840,
                height: 2160,
                video_format: 2,
                video_profile: "main",
                bit_depth: 0,
                bitrate: 22500,
                buffer_size: 45000,
            },
        );
        assert_profile_row(
            &profiles[4],
            ExpectedProfile {
                name: "3840x2160 x265 10-bit hdr ac3 6ch",
                width: 3840,
                height: 2160,
                video_format: 2,
                video_profile: "main10",
                bit_depth: 1,
                bitrate: 30000,
                buffer_size: 60000,
            },
        );

        for row in profiles {
            assert_shared_profile_defaults(row);
        }
    }

    fn assert_profile_row(row: &DbRow, expected: ExpectedProfile<'_>) {
        assert_eq!(
            row.try_get::<String, _>("Name").expect("name"),
            expected.name
        );
        assert_eq!(
            row.try_get::<i32, _>("Width").expect("width"),
            expected.width
        );
        assert_eq!(
            row.try_get::<i32, _>("Height").expect("height"),
            expected.height
        );
        assert_eq!(
            row.try_get::<i32, _>("VideoFormat").expect("video format"),
            expected.video_format
        );
        assert_eq!(
            row.try_get::<String, _>("VideoProfile")
                .expect("video profile"),
            expected.video_profile
        );
        assert_eq!(
            row.try_get::<i32, _>("BitDepth").expect("bit depth"),
            expected.bit_depth
        );
        assert_eq!(
            row.try_get::<i32, _>("VideoBitrate")
                .expect("video bitrate"),
            expected.bitrate
        );
        assert_eq!(
            row.try_get::<i32, _>("VideoBufferSize")
                .expect("video buffer"),
            expected.buffer_size
        );
    }

    fn assert_shared_profile_defaults(row: &DbRow) {
        assert_eq!(row.try_get::<i32, _>("AudioFormat").expect("audio"), 2);
        assert_eq!(
            row.try_get::<i32, _>("AudioBitrate")
                .expect("audio bitrate"),
            640
        );
        assert_eq!(
            row.try_get::<i32, _>("AudioBufferSize")
                .expect("audio buffer"),
            640
        );
        assert_eq!(
            row.try_get::<i32, _>("AudioChannels")
                .expect("audio channels"),
            6
        );
        assert_eq!(
            row.try_get::<i32, _>("AudioSampleRate")
                .expect("sample rate"),
            48
        );
        assert_eq!(
            row.try_get::<String, _>("VideoPreset")
                .expect("video preset"),
            "veryfast"
        );
        assert_eq!(row.try_get::<i32, _>("AllowBFrames").expect("bframes"), 1);
        assert_eq!(
            row.try_get::<i32, _>("DeinterlaceVideo")
                .expect("deinterlace"),
            1
        );
        assert_eq!(
            row.try_get::<i32, _>("NormalizeFramerate")
                .expect("framerate"),
            0
        );
        assert_eq!(
            row.try_get::<i32, _>("HardwareAcceleration")
                .expect("hardware acceleration"),
            0
        );
    }

    fn assert_default_config_rows(
        config_rows: &std::collections::HashMap<String, String>,
        default_profile_id: i64,
    ) {
        assert_eq!(config_rows.len(), 30);
        assert_eq!(
            config_rows["ffmpeg.default_profile_id"],
            default_profile_id.to_string()
        );
        assert_eq!(config_rows["ffmpeg.preferred_language_code"], "eng");
        assert_eq!(config_rows["ffmpeg.preferred_subtitle_language_code"], "");
        assert_eq!(config_rows["ffmpeg.fallback_subtitle_language_code"], "");
        assert_eq!(config_rows["ffmpeg.use_embedded_subtitles"], "True");
        assert_eq!(config_rows["ffmpeg.extract_embedded_subtitles"], "False");
        assert_eq!(config_rows["ffmpeg.probe_for_interlaced_frames"], "False");
        assert_eq!(config_rows["ffmpeg.segmenter.timeout_seconds"], "60");
        assert_eq!(config_rows["ffmpeg.segmenter.work_ahead_limit"], "1");
        assert_eq!(config_rows["ffmpeg.segmenter.active_transcode_limit"], "2");
        assert_eq!(config_rows["ffmpeg.segmenter.initial_segment_count"], "1");
        assert_eq!(config_rows["ffmpeg.hls_direct.output_format"], "2");
        assert_eq!(config_rows["ffmpeg.default_mpegts_script"], "default");
        assert_eq!(config_rows["pages.is_dark_mode"], "True");
        assert_eq!(config_rows["pages.language"], "en-us");
        assert_eq!(config_rows["scanner.library_refresh_interval"], "6");
        assert_eq!(config_rows["playout.days_to_build"], "2");
        assert_eq!(config_rows["playout.skip_missing_items"], "False");
        assert_eq!(
            config_rows["playout.scripted_schedule_timeout_seconds"],
            "30"
        );
        assert_eq!(config_rows["xmltv.days_to_build"], "2");
        assert_eq!(config_rows["xmltv.time_zone"], "Local");
        assert_eq!(config_rows["xmltv.block_behavior"], "SplitTimeEvenly");
    }

    #[tokio::test]
    async fn onboarding_is_seeded_only_once_on_a_genuinely_empty_database() {
        let directory = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", directory.path().join("setup.db").display());
        let key = ersatzrs_domain::CONFIG_KEY_FIRST_CHANNEL_SETUP;
        // A scanner can initialize the schema before the first web startup.
        let pool = init(&url).await.unwrap();
        let read = || {
            sqlx::query_scalar::<_, String>(
                r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#,
            )
            .bind(key)
        };
        assert_eq!(read().fetch_one(&pool).await.unwrap(), "welcome");
        sqlx::query(r#"UPDATE "ConfigElement" SET "Value" = 'paused' WHERE "Key" = ?"#)
            .bind(key)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let pool = init(&url).await.unwrap();
        initialize_media_server_database(&pool).await.unwrap();
        assert_eq!(read().fetch_one(&pool).await.unwrap(), "paused");
        // An existing installation can have no playout and no wizard key.
        sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(key)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let pool = init(&url).await.unwrap();
        initialize_media_server_database(&pool).await.unwrap();
        assert!(read().fetch_optional(&pool).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn first_channel_requires_explicit_creation_and_native_survives_reopen() {
        use ersatzrs_core::repositories::ChannelRepository;

        let directory = tempfile::tempdir().unwrap();
        let url = format!("sqlite:{}", directory.path().join("defaults.db").display());
        let pool = init(&url).await.unwrap();
        initialize_media_server_database(&pool).await.unwrap();
        let channel = crate::repositories::make_repositories(pool.clone()).channel;
        let editor = channel.get_editor_state(None).await.unwrap().unwrap();
        assert_eq!(editor.form.number, "1");
        assert_eq!(editor.form.group, "ErsatzRS");
        let saved = channel.save_editor_form(editor.form).await.unwrap();
        assert!(saved.is_success(), "{:?}", saved.validation_errors);
        let initial: (i64, String, i64, i64, i64) = sqlx::query_as(
            r#"SELECT "Id","UniqueId","StreamingEngine","StreamingMode","FFmpegProfileId" FROM "Channel""#,
        ).fetch_one(&pool).await.unwrap();
        assert_eq!((initial.2, initial.3), (1, 5));
        sqlx::query(r#"UPDATE "Channel" SET "StreamingEngine"=0 WHERE "Id"=?"#)
            .bind(initial.0)
            .execute(&pool)
            .await
            .unwrap();
        pool.close().await;
        let pool = init(&url).await.unwrap();
        assert!(!initialize_media_server_database(&pool).await.unwrap());
        let retained: (i64, String, i64, i64, i64) = sqlx::query_as(
            r#"SELECT "Id","UniqueId","StreamingEngine","StreamingMode","FFmpegProfileId" FROM "Channel""#,
        ).fetch_one(&pool).await.unwrap();
        assert_eq!(retained, (initial.0, initial.1, 0, initial.3, initial.4));

        // Removing the final channel is also a durable operator choice.
        crate::repositories::make_repositories(pool.clone())
            .channel
            .delete(saved.id)
            .await
            .unwrap();
        pool.close().await;
        let pool = init(&url).await.unwrap();
        initialize_media_server_database(&pool).await.unwrap();
        let count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Channel""#)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
        pool.close().await;
    }

    #[tokio::test]
    async fn media_server_initializer_is_idempotent() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        let first_seeded = initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");
        let second_seeded = initialize_media_server_database(&pool)
            .await
            .expect("repeat mediaserver defaults");
        assert!(first_seeded);
        assert!(!second_seeded);

        let resolution_count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Resolution""#)
            .fetch_one(&pool)
            .await
            .expect("load resolution count");
        let profile_count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "FFmpegProfile""#)
            .fetch_one(&pool)
            .await
            .expect("load profile count");
        let channel_count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Channel""#)
            .fetch_one(&pool)
            .await
            .expect("load channel count");
        let system_group_count: i64 =
            sqlx::query_scalar(r#"SELECT COUNT(*) FROM "PlaylistGroup" WHERE "IsSystem" = 1"#)
                .fetch_one(&pool)
                .await
                .expect("load system group count");

        assert_eq!(resolution_count, 4);
        assert_eq!(profile_count, 5);
        assert_eq!(channel_count, 0);
        assert_eq!(system_group_count, 1);
    }

    #[tokio::test]
    async fn transcode_audio_column_is_available_after_migrations() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");

        let transcode_audio: i32 =
            sqlx::query_scalar(r#"SELECT "TranscodeAudio" FROM "FFmpegProfile" WHERE "Id" = 1"#)
                .fetch_one(&pool)
                .await
                .expect("load seeded transcode-audio setting");
        assert_eq!(transcode_audio, 1);

        let columns = sqlx::query(r#"PRAGMA table_info("FFmpegProfile")"#)
            .fetch_all(&pool)
            .await
            .expect("inspect ffmpeg-profile columns");
        let column_names = columns
            .iter()
            .map(|row| row.try_get::<String, _>("name").expect("column name"))
            .collect::<Vec<_>>();
        assert!(column_names.iter().any(|name| name == "TranscodeAudio"));
        assert!(!column_names.iter().any(|name| name == "NormalizeAudio"));
    }

    #[tokio::test]
    async fn transcode_video_column_is_available_after_migrations() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");

        let transcode_video: i32 =
            sqlx::query_scalar(r#"SELECT "TranscodeVideo" FROM "FFmpegProfile" WHERE "Id" = 1"#)
                .fetch_one(&pool)
                .await
                .expect("load seeded transcode-video setting");
        assert_eq!(transcode_video, 1);

        let columns = sqlx::query(r#"PRAGMA table_info("FFmpegProfile")"#)
            .fetch_all(&pool)
            .await
            .expect("inspect ffmpeg-profile columns");
        let column_names = columns
            .iter()
            .map(|row| row.try_get::<String, _>("name").expect("column name"))
            .collect::<Vec<_>>();
        assert!(column_names.iter().any(|name| name == "TranscodeVideo"));
        assert!(!column_names.iter().any(|name| name == "NormalizeVideo"));
    }

    #[tokio::test]
    async fn default_ffmpeg_profile_hardware_update_targets_seeded_profiles() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        let seeded = initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");
        assert!(seeded);

        apply_default_ffmpeg_profile_hardware_acceleration(&pool, HardwareAccelerationKind::Nvenc)
            .await
            .expect("apply hardware acceleration");

        let rows = sqlx::query(
            r#"SELECT "HardwareAcceleration", "VideoPreset", "VideoTune"
               FROM "FFmpegProfile"
               ORDER BY "Id""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load hardware rows");

        for row in rows {
            assert_eq!(
                row.try_get::<i32, _>("HardwareAcceleration")
                    .expect("hardware acceleration"),
                2
            );
            // ADR 0017 v5: the fresh NVENC seed is `p5` + `hq`, not the
            // `p7` + `ll` that ADR 0063's legacy `llhq` migration produces for
            // already-saved profiles.
            assert_eq!(
                row.try_get::<Option<String>, _>("VideoPreset")
                    .expect("video preset"),
                Some("p5".to_owned())
            );
            assert_eq!(
                row.try_get::<Option<String>, _>("VideoTune")
                    .expect("video tune"),
                Some("hq".to_owned())
            );
        }
    }

    #[tokio::test]
    async fn default_ffmpeg_profile_qsv_seed_uses_balanced_target_usage() {
        // ADR 0017 v5: `veryfast` is QSV target usage 7 — the fastest and
        // lowest-quality setting on a fixed-function encoder. The fresh seed
        // uses `medium` (TU4) instead, and QSV takes no tune.
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        let seeded = initialize_media_server_database(&pool)
            .await
            .expect("seed mediaserver defaults");
        assert!(seeded);

        apply_default_ffmpeg_profile_hardware_acceleration(&pool, HardwareAccelerationKind::Qsv)
            .await
            .expect("apply hardware acceleration");

        let rows = sqlx::query(
            r#"SELECT "HardwareAcceleration", "VideoPreset", "VideoTune"
               FROM "FFmpegProfile"
               ORDER BY "Id""#,
        )
        .fetch_all(&pool)
        .await
        .expect("load hardware rows");

        assert_eq!(rows.len(), 5);
        for row in rows {
            assert_eq!(
                row.try_get::<i32, _>("HardwareAcceleration")
                    .expect("hardware acceleration"),
                1
            );
            assert_eq!(
                row.try_get::<Option<String>, _>("VideoPreset")
                    .expect("video preset"),
                Some("medium".to_owned())
            );
            assert_eq!(
                row.try_get::<Option<String>, _>("VideoTune")
                    .expect("video tune"),
                None
            );
        }
    }

    #[tokio::test]
    async fn schema_inspection_reports_unknown_migrations() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        sqlx::query(
            r"INSERT INTO _sqlx_migrations
                (version, description, installed_on, success, checksum, execution_time)
               VALUES (9999, 'future migration', CURRENT_TIMESTAMP, 1, X'01', 0)",
        )
        .execute(&pool)
        .await
        .expect("insert future migration row");

        let schema = inspect_database_schema(&pool, DatabaseBackend::Sqlite)
            .await
            .expect("inspect schema");

        assert_eq!(schema.dirty_version, None);
        assert_eq!(schema.unknown_migrations, vec![9999]);
        assert!(schema.mismatched_migrations.is_empty());
        assert!(!schema.is_ready());
    }

    #[tokio::test]
    async fn schema_inspection_reports_dirty_migrations() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        sqlx::query(
            r"INSERT INTO _sqlx_migrations
                (version, description, installed_on, success, checksum, execution_time)
               VALUES (9998, 'dirty migration', CURRENT_TIMESTAMP, 0, X'02', 0)",
        )
        .execute(&pool)
        .await
        .expect("insert dirty migration row");

        let schema = inspect_database_schema(&pool, DatabaseBackend::Sqlite)
            .await
            .expect("inspect schema");

        assert_eq!(schema.dirty_version, Some(9998));
        assert!(schema.unknown_migrations.contains(&9998));
        assert!(schema.mismatched_migrations.is_empty());
        assert!(!schema.is_ready());
    }

    #[tokio::test]
    async fn schema_inspection_reports_mismatched_migrations() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        sqlx::query(r"UPDATE _sqlx_migrations SET checksum = X'03' WHERE version = 1")
            .execute(&pool)
            .await
            .expect("update checksum");

        let schema = inspect_database_schema(&pool, DatabaseBackend::Sqlite)
            .await
            .expect("inspect schema");

        assert_eq!(schema.dirty_version, None);
        assert!(schema.unknown_migrations.is_empty());
        assert_eq!(schema.mismatched_migrations, vec![1]);
        assert!(!schema.is_ready());
    }

    #[tokio::test]
    async fn schema_inspection_is_clean_when_migrations_table_is_missing() {
        let database_url = temp_sqlite_database_url();
        let pool = connect_database(&database_url, DatabaseBackend::Sqlite)
            .await
            .expect("connect database without migrations");

        let schema = inspect_database_schema(&pool, DatabaseBackend::Sqlite)
            .await
            .expect("inspect schema");

        assert_eq!(schema, super::DatabaseSchemaStatus::default());
    }

    #[tokio::test]
    async fn mediaserver_bootstrap_skips_migrations_when_schema_is_invalid() {
        let database_path = std::env::temp_dir().join(format!(
            "ersatzrs-bootstrap-invalid-{}.db",
            uuid::Uuid::new_v4()
        ));
        let database_url = format!("sqlite:{}", database_path.display());
        let pool = connect_database(&database_url, DatabaseBackend::Sqlite)
            .await
            .expect("connect database without migrations");

        sqlx::query(
            r"CREATE TABLE _sqlx_migrations (
                version BIGINT PRIMARY KEY,
                description TEXT NOT NULL,
                installed_on TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP,
                success BOOLEAN NOT NULL,
                checksum BLOB NOT NULL,
                execution_time BIGINT NOT NULL
            )",
        )
        .execute(&pool)
        .await
        .expect("create migrations table");
        sqlx::query(
            r"INSERT INTO _sqlx_migrations
                (version, description, installed_on, success, checksum, execution_time)
               VALUES (9999, 'future migration', CURRENT_TIMESTAMP, 1, X'01', 0)",
        )
        .execute(&pool)
        .await
        .expect("insert future migration row");
        drop(pool);

        let startup = bootstrap_media_server_database_from_url(database_url)
            .await
            .expect("bootstrap mediaserver database");

        assert_eq!(startup.schema_status.unknown_migrations, vec![9999]);

        let resolution_table_count: i64 = sqlx::query_scalar(
            r"SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'Resolution'",
        )
        .fetch_one(&startup.pool)
        .await
        .expect("check for resolution table");

        assert_eq!(resolution_table_count, 0);
        assert!(!startup.schema_status.is_ready());
    }

    #[tokio::test]
    async fn sqlite_pool_applies_connection_defaults_and_migration() {
        let database_url = temp_sqlite_database_url();
        let pool = init(&database_url).await.expect("initialize database");

        assert_sqlite_connection_defaults(&pool).await;

        let migration_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM _sqlx_migrations WHERE version = 202607181016",
        )
        .fetch_one(&pool)
        .await
        .expect("load SQLite defaults migration");
        assert_eq!(migration_count, 1);
    }

    #[tokio::test]
    async fn lazy_sqlite_pool_applies_defaults_to_every_connection() {
        let database_url = temp_sqlite_database_url();
        let pool = lazy_sqlite_pool(&database_url).expect("create lazy SQLite pool");

        assert_sqlite_connection_defaults(&pool).await;
    }

    async fn assert_sqlite_connection_defaults(pool: &super::DbPool) {
        let mut first = pool.acquire().await.expect("acquire first connection");
        let mut second = pool.acquire().await.expect("acquire second connection");

        for connection in [&mut first, &mut second] {
            let foreign_keys: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
                .fetch_one(&mut **connection)
                .await
                .expect("load foreign_keys");
            let busy_timeout: i64 = sqlx::query_scalar("PRAGMA busy_timeout")
                .fetch_one(&mut **connection)
                .await
                .expect("load busy_timeout");
            let journal_mode: String = sqlx::query_scalar("PRAGMA journal_mode")
                .fetch_one(&mut **connection)
                .await
                .expect("load journal_mode");
            let synchronous: i64 = sqlx::query_scalar("PRAGMA synchronous")
                .fetch_one(&mut **connection)
                .await
                .expect("load synchronous");

            assert_eq!(foreign_keys, 1);
            assert_eq!(busy_timeout, i64::from(SQLITE_BUSY_TIMEOUT_MS));
            assert_eq!(journal_mode.to_ascii_lowercase(), "wal");
            assert_eq!(synchronous, 1);
        }
    }

    fn temp_sqlite_database_url() -> String {
        let temp_dir =
            std::env::temp_dir().join(format!("ersatzrs-bootstrap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir).expect("create temp dir");
        format!("sqlite:{}", temp_dir.join("ErsatzRS.db").display())
    }

    #[tokio::test]
    async fn removed_database_urls_fail_with_permanent_sqlite_only_diagnostic() {
        for database_url in [
            "mysql://root@localhost:3306/ersatzrs",
            "mariadb://root@localhost:3306/ersatzrs",
        ] {
            let error = init(database_url)
                .await
                .expect_err("removed database backend must fail");
            assert!(error
                .to_string()
                .ends_with(super::SQLITE_ONLY_DATABASE_URL_DIAGNOSTIC));

            let error = bootstrap_media_server_database_from_url(database_url.to_owned())
                .await
                .expect_err("media-server startup must reject removed database backend");
            assert!(error
                .to_string()
                .ends_with(super::SQLITE_ONLY_DATABASE_URL_DIAGNOSTIC));
        }
    }
}

#[cfg(test)]
#[path = "db_effective_teletext_migration_tests.rs"]
mod effective_teletext_migration_tests;
