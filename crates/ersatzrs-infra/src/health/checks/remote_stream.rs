use super::super::{
    async_trait, sqlx_error, Db, HealthCheck, HealthCheckError, HealthCheckResult,
    HealthCheckStatus, Pool, Result, Row,
};
use crate::db::DbRow;
use crate::remote_stream::{
    decode_persisted_liveness, resolve_remote_stream, RemoteStreamDefinition,
};
use crate::repositories::common::encode_enum;
use ersatzrs_addon_contract::{validate_addon_id, AddonManifest};
use ersatzrs_domain::{AddonMediaListItemAvailability, RemoteStreamLiveness};
use semver::Version;
use std::collections::BTreeMap;
use std::path::Path;

pub(crate) struct RemoteStreamHealthCheck {
    pool: Pool<Db>,
}

pub(crate) struct RemoteStreamScheduleHealthCheck {
    pool: Pool<Db>,
}

pub(crate) struct RemoteStreamAddonReadinessHealthCheck {
    pool: Pool<Db>,
}

impl RemoteStreamHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self { pool }
    }
}

impl RemoteStreamScheduleHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self { pool }
    }
}

impl RemoteStreamAddonReadinessHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self { pool }
    }
}

#[async_trait]
impl HealthCheck for RemoteStreamAddonReadinessHealthCheck {
    fn title(&self) -> &'static str {
        "Remote Stream add-on readiness"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let rows = remote_stream_rows(&self.pool).await?;
        let host_version = Version::parse(env!("CARGO_PKG_VERSION")).ok();
        let unavailable = rows
            .iter()
            .filter(|row| {
                row.try_get::<Option<String>, _>("AddonId")
                    .ok()
                    .flatten()
                    .is_some()
                    && !remote_stream_addon_is_ready(row, host_version.as_ref())
            })
            .map(remote_stream_title)
            .collect::<Vec<_>>();

        if unavailable.is_empty() {
            return Ok(HealthCheckResult::pass(self.title()));
        }

        Ok(HealthCheckResult::new(
            self.title(),
            HealthCheckStatus::Fail,
            format!(
                "{} Remote Streams use a missing, disabled, or incompatible add-on: {}",
                unavailable.len(),
                unavailable
                    .into_iter()
                    .take(5)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "One or more Remote Stream add-ons are not ready",
        )
        .with_link("/addons"))
    }
}

#[async_trait]
impl HealthCheck for RemoteStreamScheduleHealthCheck {
    fn title(&self) -> &'static str {
        "Remote Stream schedule compatibility"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let rows = sqlx::query(
            r#"SELECT p."Id" AS "PlayoutId", c."Name" AS "ChannelName", pbs."Message"
               FROM "PlayoutBuildStatus" pbs
               JOIN "Playout" p ON p."Id" = pbs."PlayoutId"
               JOIN "Channel" c ON c."Id" = p."ChannelId"
               WHERE pbs."Success" = 0
               ORDER BY c."Name", p."Id""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(sqlx_error)?;

        let incompatible = rows
            .into_iter()
            .filter_map(|row| {
                let message = row.try_get::<Option<String>, _>("Message").ok().flatten()?;
                let remote_stream_id = message
                    .strip_prefix("live Remote Stream ")?
                    .strip_suffix(" requires Classic Flood mode with a deterministic boundary")?;
                let playout_id = row.try_get::<i64, _>("PlayoutId").unwrap_or_default();
                let channel = row
                    .try_get::<Option<String>, _>("ChannelName")
                    .ok()
                    .flatten()
                    .filter(|name| !name.trim().is_empty())
                    .unwrap_or_else(|| format!("Playout {playout_id}"));
                Some(format!("{channel} (Remote Stream {remote_stream_id})"))
            })
            .collect::<Vec<_>>();

        if incompatible.is_empty() {
            return Ok(HealthCheckResult::pass(self.title()));
        }

        Ok(HealthCheckResult::new(
            self.title(),
            HealthCheckStatus::Fail,
            format!(
                "{} playouts contain a live Remote Stream outside Classic Flood: {}",
                incompatible.len(),
                incompatible
                    .into_iter()
                    .take(5)
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            "One or more live Remote Streams use an incompatible schedule placement",
        )
        .with_link("/playouts"))
    }
}

#[async_trait]
impl HealthCheck for RemoteStreamHealthCheck {
    fn title(&self) -> &'static str {
        "Remote Streams"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let rows = remote_stream_rows(&self.pool).await?;

        if rows.is_empty() {
            return Ok(HealthCheckResult::not_applicable(self.title()));
        }

        let replacements = published_replacements(&self.pool).await?;
        let mut failures = StreamFailures::default();
        let mut unknown = Vec::new();
        let mut warnings = Vec::new();
        // Rows with playback files sort first. Count each stream once even
        // when several versions or list entries refer to it.
        let mut reported = std::collections::BTreeSet::new();
        for row in rows {
            let id = row.try_get::<i64, _>("Id").map_err(sqlx_error)?;
            if !reported.insert(id) {
                continue;
            }
            let title = remote_stream_title(&row);
            let definition = remote_stream_definition(&row)
                .filter(|definition| remote_stream_source_is_valid(&row, definition));
            let published: i64 = row.try_get("PublishedItems").map_err(sqlx_error)?;
            let missing_file = published > 0
                && row
                    .try_get::<Option<String>, _>("Path")
                    .map_err(sqlx_error)?
                    .is_none();
            let missing_duration = definition.as_ref().is_some_and(|definition| {
                definition.liveness == Some(RemoteStreamLiveness::Finite)
                    && !remote_stream_has_duration(&row, definition)
            });
            let covered = if missing_file || missing_duration {
                replacement_coverage(
                    &self.pool,
                    published,
                    replacements.get(&id).map_or_default(Vec::as_slice),
                )
                .await?
            } else {
                ReplacementCoverage::default()
            };
            let missing_link = missing_file && !covered.playable;
            if definition.is_none() || missing_link {
                failures.record(&title, definition.is_none(), missing_link);
            } else if missing_duration && !covered.has_duration {
                warnings.push(title);
            } else if definition.is_some_and(|d| d.liveness == Some(RemoteStreamLiveness::Unknown))
            {
                unknown.push(title);
            }
        }

        if let Some(result) = failures.result(self.title()) {
            return Ok(result);
        }
        if !warnings.is_empty() {
            return Ok(HealthCheckResult::new(
                self.title(),
                HealthCheckStatus::Warning,
                format!(
                    "{} on-demand Remote Streams have no usable duration: {}",
                    warnings.len(),
                    warnings.into_iter().take(5).collect::<Vec<_>>().join(", ")
                ),
                "One or more Remote Streams have no usable duration",
            )
            .with_link("/media/remote/streams"));
        }
        if !unknown.is_empty() {
            return Ok(HealthCheckResult::new(
                self.title(),
                HealthCheckStatus::Warning,
                format!(
                    "{} Remote Streams need playback behavior review: {}",
                    unknown.len(),
                    unknown.into_iter().take(5).collect::<Vec<_>>().join(", ")
                ),
                "One or more Remote Streams have unknown playback behavior",
            )
            .with_link("/media/remote/streams"));
        }
        Ok(HealthCheckResult::pass(self.title()))
    }
}

#[derive(Default)]
struct StreamFailures {
    invalid: usize,
    missing: usize,
    examples: Vec<String>,
}

impl StreamFailures {
    fn record(&mut self, title: &str, invalid: bool, missing: bool) {
        // Keep both categories represented even if the first five share a fault.
        if self.examples.len() == 5
            && ((invalid && self.invalid == 0) || (missing && self.missing == 0))
        {
            self.examples.pop();
        }
        self.invalid += usize::from(invalid);
        self.missing += usize::from(missing);
        if self.examples.len() < 5 {
            let issue = if invalid && missing {
                "invalid definition and missing link"
            } else if invalid {
                "invalid definition"
            } else {
                "missing link"
            };
            self.examples.push(format!("{title} ({issue})"));
        }
    }

    fn result(self, title: &str) -> Option<HealthCheckResult> {
        let brief = match (self.invalid, self.missing) {
            (0, 0) => return None,
            (_, 0) => "One or more Remote Stream definitions are invalid",
            (0, _) => "Published Remote Streams are missing playback file links",
            _ => "Remote Streams have invalid definitions and missing playback file links",
        };
        let mut messages = Vec::new();
        if self.invalid == 1 {
            messages.push("1 Remote Stream definition is invalid.".to_owned());
        } else if self.invalid > 0 {
            messages.push(format!(
                "{} Remote Stream definitions are invalid.",
                self.invalid
            ));
        }
        if self.missing == 1 {
            messages.push("1 published Remote Stream has no playback file link.".to_owned());
        } else if self.missing > 0 {
            messages.push(format!(
                "{} published Remote Streams have no playback file link.",
                self.missing
            ));
        }
        if self.missing > 0 {
            messages.push("Verify the source and rescan the affected add-on libraries.".to_owned());
        }
        messages.push(self.examples.join(", "));
        let link = if self.missing > 0 {
            "/media/addon-lists"
        } else {
            "/media/remote/streams"
        };
        Some(
            HealthCheckResult::new(title, HealthCheckStatus::Fail, messages.join(" "), brief)
                .with_link(link),
        )
    }
}

#[derive(sqlx::FromRow)]
#[sqlx(rename_all = "PascalCase")]
struct Replacement {
    stream_id: i64,
    addon_media_list_id: i64,
    addon_media_list_item_id: i64,
    media_item_id: i64,
    media_version_id: i64,
    duration: Option<String>,
}

async fn published_replacements(pool: &Pool<Db>) -> Result<BTreeMap<i64, Vec<Replacement>>> {
    let rows = sqlx::query_as::<_, Replacement>(
        r#"SELECT item."MediaItemId" AS "StreamId", item."AddonMediaListId", r."AddonMediaListItemId",
                  r."MediaItemId", r."MediaVersionId", mv."Duration"
           FROM "AddonMediaListItemReplacement" r
           -- Drive this lookup from the sparse mappings, not every list entry.
           CROSS JOIN "AddonMediaListItem" item ON item."Id" = r."AddonMediaListItemId"
           JOIN "RemoteStream" rs ON rs."Id" = item."MediaItemId"
           LEFT JOIN "MediaVersion" mv ON mv."Id" = r."MediaVersionId"
           WHERE item."Published" = 1 AND item."PublishedAvailability" = ?"#,
    )
    .bind(encode_enum(AddonMediaListItemAvailability::Unavailable))
    .fetch_all(pool).await.map_err(sqlx_error)?;
    let mut by_stream = BTreeMap::<i64, Vec<Replacement>>::new();
    for row in rows {
        by_stream.entry(row.stream_id).or_default().push(row);
    }
    Ok(by_stream)
}

#[derive(Default)]
struct ReplacementCoverage {
    playable: bool,
    has_duration: bool,
}

// Mirror playlist_selection: a prepared copy still uses the provider item.
// Only an active Local replacement for every published reference can cover
// a missing stream link. Validate the exact version just as scheduling does.
async fn replacement_coverage(
    pool: &Pool<Db>,
    published: i64,
    candidates: &[Replacement],
) -> Result<ReplacementCoverage> {
    if published == 0 || i64::try_from(candidates.len()) != Ok(published) {
        return Ok(ReplacementCoverage::default());
    }
    for r in candidates {
        if crate::addon_media_list_playback::has_published_local_media(
            pool,
            r.addon_media_list_id,
            r.addon_media_list_item_id,
        )
        .await
        .map_err(|error| HealthCheckError::Database(error.to_string()))?
            || crate::repositories::load_replacement_candidate(
                pool,
                r.media_item_id,
                r.media_version_id,
            )
            .await
            .map_err(|error| HealthCheckError::Database(error.to_string()))?
            .is_none()
        {
            return Ok(ReplacementCoverage::default());
        }
    }
    Ok(ReplacementCoverage {
        playable: true,
        has_duration: candidates
            .iter()
            .all(|r| r.duration.as_deref().is_some_and(usable_duration)),
    })
}

async fn remote_stream_rows(pool: &Pool<Db>) -> Result<Vec<DbRow>> {
    sqlx::query(
        r#"SELECT rs."Id", rs."Url", rs."AddonId", rs."Script", rs."Duration",
                  rs."FallbackQuery", rs."Liveness", rs."IsLive",
                  rsm."Title", mf."Path", mv."Duration" AS "ProbedDuration",
                  ai."Enabled" AS "AddonEnabled", ai."ManifestJson" AS "AddonManifestJson",
                  (SELECT COUNT(*) FROM "AddonMediaListItem" item
                   WHERE item."MediaItemId" = rs."Id" AND item."Published" = 1) AS "PublishedItems"
           FROM "RemoteStream" rs
           LEFT JOIN "RemoteStreamMetadata" rsm ON rsm."RemoteStreamId" = rs."Id"
           LEFT JOIN "MediaVersion" mv ON mv."RemoteStreamId" = rs."Id"
           LEFT JOIN "MediaFile" mf ON mf."MediaVersionId" = mv."Id"
           LEFT JOIN "AddonInstallation" ai ON ai."AddonId" = rs."AddonId"
           -- Prefer a playable version when a stream has multiple versions.
           ORDER BY rs."Id", mf."Path" IS NULL, mv."Id""#,
    )
    .fetch_all(pool)
    .await
    .map_err(sqlx_error)
}

fn remote_stream_title(row: &DbRow) -> String {
    let id = row.try_get::<i64, _>("Id").unwrap_or_default();
    row.try_get::<Option<String>, _>("Title")
        .ok()
        .flatten()
        .filter(|title| !title.trim().is_empty())
        .unwrap_or_else(|| format!("Remote stream {id}"))
}

fn remote_stream_definition(row: &DbRow) -> Option<RemoteStreamDefinition> {
    let legacy_is_live = row.try_get::<i64, _>("IsLive").ok()? != 0;
    let liveness =
        decode_persisted_liveness(row.try_get::<i64, _>("Liveness").ok()?, legacy_is_live).ok()?;
    Some(RemoteStreamDefinition {
        url: row.try_get("Url").ok().flatten(),
        addon: row.try_get("AddonId").ok().flatten(),
        duration: row.try_get("Duration").ok().flatten(),
        fallback_query: row.try_get("FallbackQuery").ok().flatten(),
        liveness: Some(liveness),
        is_live: legacy_is_live,
        ..RemoteStreamDefinition::default()
    })
}

fn remote_stream_source_is_valid(row: &DbRow, definition: &RemoteStreamDefinition) -> bool {
    if row
        .try_get::<Option<String>, _>("Script")
        .ok()
        .flatten()
        .is_some()
    {
        return false;
    }
    let Some(addon_id) = definition.addon.as_deref() else {
        let mut source_definition = definition.clone();
        if source_definition.liveness == Some(RemoteStreamLiveness::Unknown) {
            source_definition.liveness = Some(RemoteStreamLiveness::Finite);
        }
        return resolve_remote_stream(&source_definition, Path::new("remote-stream.yml")).is_ok();
    };
    let has_url = definition
        .url
        .as_deref()
        .is_some_and(|url| !url.trim().is_empty());
    has_url && validate_addon_id(addon_id).is_ok()
}

fn remote_stream_addon_is_ready(row: &DbRow, host_version: Option<&Version>) -> bool {
    let Some(addon_id) = row.try_get::<Option<String>, _>("AddonId").ok().flatten() else {
        return true;
    };
    validate_addon_id(&addon_id).is_ok()
        && row
            .try_get::<Option<i64>, _>("AddonEnabled")
            .ok()
            .flatten()
            .is_some_and(|enabled| enabled != 0)
        && row
            .try_get::<Option<String>, _>("AddonManifestJson")
            .ok()
            .flatten()
            .and_then(|json| serde_json::from_str::<AddonManifest>(&json).ok())
            .is_some_and(|manifest| {
                manifest.validate().is_ok()
                    && manifest.id == addon_id
                    && manifest.has_remote_stream_play_capability()
                    && host_version.is_some_and(|version| manifest.host_version.matches(version))
            })
}

fn remote_stream_has_duration(row: &DbRow, definition: &RemoteStreamDefinition) -> bool {
    let probed_duration = row
        .try_get::<Option<String>, _>("ProbedDuration")
        .ok()
        .flatten();
    definition
        .duration
        .as_deref()
        .into_iter()
        .chain(probed_duration.as_deref())
        .any(usable_duration)
}

fn usable_duration(duration: &str) -> bool {
    let duration = duration.trim();
    !duration.is_empty() && duration != "00:00:00" && !duration.starts_with("00:00:00.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    async fn health_pool() -> Pool<Db> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("pool");
        for statement in [
            r#"CREATE TABLE "RemoteStream" (
                "Id" INTEGER, "Url" TEXT, "AddonId" TEXT, "Script" TEXT,
                "Duration" TEXT, "FallbackQuery" TEXT, "Liveness" INTEGER, "IsLive" INTEGER
            )"#,
            r#"CREATE TABLE "RemoteStreamMetadata" ("RemoteStreamId" INTEGER, "Title" TEXT)"#,
            r#"CREATE TABLE "MediaVersion" (
                "Id" INTEGER, "RemoteStreamId" INTEGER, "Duration" TEXT
            )"#,
            r#"CREATE TABLE "MediaFile" ("MediaVersionId" INTEGER, "Path" TEXT)"#,
            r#"CREATE TABLE "AddonInstallation" (
                "AddonId" TEXT, "Enabled" INTEGER, "ManifestJson" TEXT
            )"#,
            r#"CREATE TABLE "AddonMediaListItem" ("Id" INTEGER, "MediaItemId" INTEGER, "Published" INTEGER DEFAULT 1, "PublishedAvailability" INTEGER DEFAULT 0, "AddonMediaListId" INTEGER DEFAULT 1)"#,
            r#"CREATE TABLE "AddonMediaListItemReplacement" (
                "AddonMediaListItemId" INTEGER, "MediaVersionId" INTEGER, "MediaItemId" INTEGER
            )"#,
        ] {
            sqlx::query(statement)
                .execute(&pool)
                .await
                .expect("fixture statement");
        }
        pool
    }

    #[tokio::test]
    async fn published_stream_needs_one_playable_version_even_with_a_duration() {
        let pool = health_pool().await;
        sqlx::raw_sql(
            r#"INSERT INTO "RemoteStream" ("Id", "Url", "Duration", "Liveness", "IsLive")
                   VALUES (1, 'https://example.test/one', '00:10:00', 1, 0);
               INSERT INTO "AddonMediaListItem" ("Id", "MediaItemId", "Published")
                   VALUES (1, 1, 0);"#,
        )
        .execute(&pool)
        .await
        .expect("unpublished stream");
        let check = RemoteStreamHealthCheck::new(pool.clone());
        assert_eq!(
            check.check().await.expect("stream health").status,
            HealthCheckStatus::Pass
        );
        sqlx::query(r#"UPDATE "AddonMediaListItem" SET "Published" = 1"#)
            .execute(&pool)
            .await
            .expect("publish");
        let failure = check.check().await.expect("missing link");
        assert_eq!(failure.status, HealthCheckStatus::Fail);
        assert!(failure.message.contains("playback file link"));
        sqlx::raw_sql(
            r#"INSERT INTO "MediaVersion" ("Id", "RemoteStreamId") VALUES (2, 1), (3, 1);
               INSERT INTO "MediaFile" ("MediaVersionId", "Path") VALUES (3, 'generated.yml');"#,
        )
        .execute(&pool)
        .await
        .expect("add a playable version");
        assert_eq!(
            check.check().await.expect("stream health").status,
            HealthCheckStatus::Pass
        );
    }

    #[tokio::test]
    async fn liveness_and_duration_have_distinct_health_findings() {
        let pool = health_pool().await;
        sqlx::query(
            r#"INSERT INTO "RemoteStream"
                   ("Id", "Url", "AddonId", "Script", "Duration", "FallbackQuery", "Liveness", "IsLive")
               VALUES (1, 'https://example.test/one', NULL, NULL, NULL, NULL, 1, 0)"#,
        )
        .execute(&pool)
        .await
        .expect("finite stream");

        let check = RemoteStreamHealthCheck::new(pool.clone());
        let finite = check.check().await.expect("finite health result");
        assert_eq!(finite.status, HealthCheckStatus::Warning, "{finite:?}");
        assert_eq!(
            finite.brief_message,
            "One or more Remote Streams have no usable duration"
        );

        sqlx::query(r#"UPDATE "RemoteStream" SET "Liveness" = 0 WHERE "Id" = 1"#)
            .execute(&pool)
            .await
            .expect("unknown stream");
        let unknown = check.check().await.expect("unknown health result");
        assert_eq!(unknown.status, HealthCheckStatus::Warning, "{unknown:?}");
        assert_eq!(
            unknown.brief_message,
            "One or more Remote Streams have unknown playback behavior"
        );
    }

    #[tokio::test]
    async fn addon_readiness_is_separate_from_stream_structure() {
        let pool = health_pool().await;
        sqlx::query(
            r#"INSERT INTO "RemoteStream"
                   ("Id", "Url", "AddonId", "Script", "Duration", "FallbackQuery", "Liveness", "IsLive")
               VALUES (1, 'https://example.test/live', 'org.ersatzrs.addon.fixture',
                       NULL, NULL, NULL, 2, 1)"#,
        )
        .execute(&pool)
        .await
        .expect("add-on stream");

        let structural = RemoteStreamHealthCheck::new(pool.clone())
            .check()
            .await
            .expect("structural health result");
        assert_eq!(structural.status, HealthCheckStatus::Pass, "{structural:?}");

        let readiness_check = RemoteStreamAddonReadinessHealthCheck::new(pool.clone());
        let unavailable = readiness_check
            .check()
            .await
            .expect("unavailable add-on result");
        assert_eq!(
            unavailable.status,
            HealthCheckStatus::Fail,
            "{unavailable:?}"
        );
        assert_eq!(
            unavailable.brief_message,
            "One or more Remote Stream add-ons are not ready"
        );

        let manifest = serde_json::json!({
            "manifest_version": 1,
            "id": "org.ersatzrs.addon.fixture",
            "version": "1.0.0",
            "name": {"en-US": "Fixture"},
            "summary": {"en-US": "Fixture Remote Stream add-on"},
            "license": "Zlib",
            "source_url": "https://example.test/source",
            "host_version": "*",
            "capabilities": [
                {"id": "addon.check.v1"},
                {"id": "remote-stream.list.v1"},
                {"id": "remote-stream.play.v1"}
            ],
            "entrypoints": {"any": {"path": "addon.sh", "kind": "posix_shell"}},
            "permissions": {},
            "settings": [],
            "panels": []
        });
        sqlx::query(
            r#"INSERT INTO "AddonInstallation" ("AddonId", "Enabled", "ManifestJson")
               VALUES ('org.ersatzrs.addon.fixture', 1, ?)"#,
        )
        .bind(manifest.to_string())
        .execute(&pool)
        .await
        .expect("ready add-on");

        let ready = readiness_check.check().await.expect("ready add-on result");
        assert_eq!(ready.status, HealthCheckStatus::Pass, "{ready:?}");
    }

    async fn replacement_pool() -> Pool<Db> {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
        sqlx::raw_sql(r#"
            INSERT INTO "AddonInstallation" ("AddonId","Version","PackageSha256","ContentSha256",
                "ManifestJson","InstallPath","InstalledAt","UpdatedAt")
                VALUES ('org.example.fixture','1.0.0','pkg','content','{}','fixture','2026-09-05','2026-09-05');
            INSERT INTO "AddonMediaList" ("Id","AddonId","ProviderId","SourceUrl","Name")
                VALUES (1,'org.example.fixture','list','https://example.test/list','List'),
                       (2,'org.example.fixture','other','https://example.test/other','Other');
            INSERT INTO "MediaSource" ("Id") VALUES (900);
            INSERT INTO "LocalMediaSource" ("Id") VALUES (900);
            INSERT INTO "Library" ("Id","Name","MediaKind","MediaSourceId") VALUES (900,'Local',1,900);
            INSERT INTO "LibraryPath" ("Id","LibraryId","Path") VALUES (900,900,'fixture-local');
            INSERT INTO "MediaItem" ("Id","LibraryPathId","State") VALUES (900,900,0),(1,900,0);
            INSERT INTO "RemoteStream" ("Id","Url","Liveness","IsLive")
                VALUES (1,'https://example.test/one',1,0);
            INSERT INTO "AddonMediaListItem" ("Id","AddonMediaListId","ProviderId","Kind","Rank",
                "DisplayTitle","Title","MediaItemId","Published","PublishedAvailability","Availability")
                VALUES (5,1,'provider',4,1,'One','One',1,1,1,0),
                       (6,2,'provider',4,1,'One','One',1,0,0,0);
            INSERT INTO "Movie" ("Id") VALUES (900);
            INSERT INTO "MediaVersion" ("Id","MovieId","Duration","DateAdded","DateUpdated","Height","Width","VideoScanKind")
                VALUES (901,900,'00:27:39','2026-09-05 00:00:00','2026-09-05 00:00:00',1080,1920,0);
            INSERT INTO "MediaFile" ("MediaVersionId","Path","PathHash") VALUES (901,'fixture-local/replacement.mkv','local');
            INSERT INTO "MediaStream" ("MediaVersionId","Index","MediaStreamKind","Channels","Default","Forced","AttachedPic")
                VALUES (901,0,1,0,1,0,0);
            INSERT INTO "AddonMediaListItemReplacement" ("AddonMediaListItemId","MediaItemId","MediaVersionId","CreatedAt","UpdatedAt")
                VALUES (5,900,901,'2026-09-05 00:00:00','2026-09-05 00:00:00');
        "#).execute(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn every_published_reference_needs_a_usable_replacement_to_hide_a_missing_link() {
        let pool = replacement_pool().await;
        let check = RemoteStreamHealthCheck::new(pool.clone());
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
        sqlx::query(r#"UPDATE "AddonMediaListItem" SET "Published"=1 WHERE "Id"=6"#)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Fail);
        sqlx::raw_sql(
            r#"UPDATE "AddonMediaListItem" SET "Published"=0 WHERE "Id"=6;
            UPDATE "MediaItem" SET "State"=1 WHERE "Id"=900;"#,
        )
        .execute(&pool)
        .await
        .unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Fail);
    }

    #[tokio::test]
    async fn only_an_active_replacement_can_cover_a_missing_link_or_duration() {
        let pool = replacement_pool().await;
        let check = RemoteStreamHealthCheck::new(pool.clone());
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
        for availability in [0, 2] {
            sqlx::query(
                r#"UPDATE "AddonMediaListItem" SET "PublishedAvailability"=?, "Availability"=1"#,
            )
            .bind(availability)
            .execute(&pool)
            .await
            .unwrap();
            let failure = check.check().await.unwrap();
            assert_eq!(failure.status, HealthCheckStatus::Fail, "{failure:?}");
            assert!(failure.message.contains("playback file link"));
        }
        sqlx::raw_sql(r#"
            INSERT INTO "MediaVersion" ("Id","RemoteStreamId","Duration","DateAdded","DateUpdated","Height","Width","VideoScanKind")
                VALUES (10,1,'00:00:00','2026-09-05 00:00:00','2026-09-05 00:00:00',0,0,0);
            INSERT INTO "MediaFile" ("MediaVersionId","Path","PathHash") VALUES (10,'stream.yml','remote');
        "#).execute(&pool).await.unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::Warning
        );
        sqlx::query(r#"UPDATE "AddonMediaListItem" SET "PublishedAvailability"=1"#)
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
    }

    #[tokio::test]
    async fn mixed_failures_report_both_counts_and_at_most_five_streams() {
        let pool = health_pool().await;
        sqlx::raw_sql(r#"
            WITH RECURSIVE ids(id) AS (VALUES(1) UNION ALL SELECT id+1 FROM ids WHERE id<7)
            INSERT INTO "RemoteStream" ("Id","Url","Liveness","IsLive")
                SELECT id, CASE WHEN id < 3 THEN NULL ELSE 'https://example.test/one' END, 1, 0 FROM ids;
            INSERT INTO "RemoteStreamMetadata" ("RemoteStreamId","Title") VALUES (1,'Invalid only'),(2,'Both issues');
            INSERT INTO "AddonMediaListItem" ("Id","MediaItemId") SELECT "Id","Id" FROM "RemoteStream" WHERE "Id">1;
            INSERT INTO "MediaVersion" ("Id","RemoteStreamId") VALUES (11,2),(12,2);
        "#).execute(&pool).await.unwrap();
        let result = RemoteStreamHealthCheck::new(pool).check().await.unwrap();
        assert_eq!(result.status, HealthCheckStatus::Fail);
        assert!(
            result.message.contains("2 Remote Stream definitions"),
            "{result:?}"
        );
        assert!(
            result.message.contains("6 published Remote Stream"),
            "{result:?}"
        );
        assert!(result.message.contains("Invalid only"));
        assert_eq!(result.message.matches("Both issues").count(), 1);
        assert!(result.message.contains("Remote stream 3"));
        assert_eq!(result.message.matches("Remote stream ").count(), 3);
        assert!(result.message.contains("rescan"));
    }

    #[tokio::test]
    async fn incompatible_live_source_schedule_has_a_separate_health_finding() {
        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("pool");
        for statement in [
            r#"CREATE TABLE "Channel" ("Id" INTEGER, "Name" TEXT)"#,
            r#"CREATE TABLE "Playout" ("Id" INTEGER, "ChannelId" INTEGER)"#,
            r#"CREATE TABLE "PlayoutBuildStatus" (
                "PlayoutId" INTEGER, "Success" INTEGER, "Message" TEXT
            )"#,
            r#"INSERT INTO "Channel" ("Id", "Name") VALUES
                (1, 'Live channel'), (2, 'Other channel')"#,
            r#"INSERT INTO "Playout" ("Id", "ChannelId") VALUES (10, 1), (20, 2)"#,
            r#"INSERT INTO "PlayoutBuildStatus" ("PlayoutId", "Success", "Message") VALUES
                (10, 0, 'live Remote Stream 42 requires Classic Flood mode with a deterministic boundary'),
                (20, 0, 'unrelated playout failure')"#,
        ] {
            sqlx::query(statement)
                .execute(&pool)
                .await
                .expect("fixture statement");
        }

        let result = RemoteStreamScheduleHealthCheck::new(pool)
            .check()
            .await
            .expect("schedule compatibility check");
        assert_eq!(result.status, HealthCheckStatus::Fail, "{result:?}");
        assert!(result.message.contains("Live channel"), "{result:?}");
        assert!(result.message.contains("Remote Stream 42"), "{result:?}");
        assert!(!result.message.contains("Other channel"), "{result:?}");
        assert_eq!(
            result.link.as_ref().map(|link| link.link.as_str()),
            Some("/playouts")
        );
    }
}
