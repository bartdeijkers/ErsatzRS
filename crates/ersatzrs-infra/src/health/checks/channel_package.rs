//! Check only images still owned by an imported channel (ADR 0152).
//! Never read an operator replacement path or a URL from a feed.

use super::super::{
    async_trait, sqlx_error, Db, HealthCheck, HealthCheckResult, HealthCheckStatus, Pool, Result,
};
use ersatzrs_domain::GraphicsElementConfig;
use std::path::{Path, PathBuf};

pub(crate) struct ChannelPackageHealthCheck {
    pool: Pool<Db>,
    root: PathBuf,
}

impl ChannelPackageHealthCheck {
    pub(crate) fn new(pool: Pool<Db>) -> Self {
        Self {
            pool,
            root: crate::file_system_layout::data_folder(),
        }
    }

    fn missing(&self, channel: i64) -> HealthCheckResult {
        HealthCheckResult::new(
            self.title(), HealthCheckStatus::Warning,
            "A channel package logo or graphic is missing. Check the linked channel artwork and graphics.",
            "Missing channel package artwork",
        ).with_link(format!("/channels/{channel}"))
    }
}

fn asset_path(directory: &Path, name: &str) -> Option<PathBuf> {
    let stem = name.strip_suffix(".png")?;
    let id = uuid::Uuid::try_parse(stem).ok()?;
    (id.to_string() == stem).then(|| directory.join(name))
}

async fn present(path: &Path) -> bool {
    tokio::fs::symlink_metadata(path)
        .await
        .is_ok_and(|m| m.is_file() && m.len() > 0)
}

#[async_trait]
impl HealthCheck for ChannelPackageHealthCheck {
    fn title(&self) -> &'static str {
        "Channel Packages"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let logos: Vec<(i64, String, Option<String>)> = sqlx::query_as(
            r#"SELECT p."ChannelId", p."LogoFile", a."Path" FROM "ChannelPackage" p
               LEFT JOIN "Artwork" a ON a."ChannelId" = p."ChannelId" AND a."ArtworkKind" = 2
               ORDER BY p."ChannelId""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(sqlx_error)?;
        if logos.is_empty() {
            return Ok(HealthCheckResult::not_applicable(self.title()));
        }
        let directory = self.root.join("iptv/logos");
        for (id, name, current) in logos {
            if current.as_ref().is_some_and(|path| path != &name) {
                continue;
            }
            let Some(path) = asset_path(&directory, &name) else {
                return Ok(self.missing(id));
            };
            if current.is_none() || !present(&path).await {
                return Ok(self.missing(id));
            }
        }
        let graphics: Vec<(i64, String, Option<String>)> = sqlx::query_as(
            r#"SELECT p."ChannelId", g."ImageFile", e."Config" FROM "ChannelPackage" p
               JOIN "ChannelPackageGraphic" g ON g."PackageId" = p."PackageId"
               LEFT JOIN "GraphicsElement" e ON e."Id" = g."GraphicsElementId"
               ORDER BY p."ChannelId", g."GraphicId""#,
        )
        .fetch_all(&self.pool)
        .await
        .map_err(sqlx_error)?;
        let directory = self.root.join("channel-packages");
        for (id, name, config) in graphics {
            let Some(path) = asset_path(&directory, &name) else {
                return Ok(self.missing(id));
            };
            let Some(GraphicsElementConfig::Image(image)) =
                config.and_then(|s| serde_json::from_str(&s).ok())
            else {
                return Ok(self.missing(id));
            };
            let Some(current) = image.image.filter(|s| !s.is_empty()) else {
                return Ok(self.missing(id));
            };
            if Path::new(&current) == path && !present(&path).await {
                return Ok(self.missing(id));
            }
        }
        Ok(HealthCheckResult::pass(self.title()))
    }
}

pub(crate) struct ProgrammingCheck(pub(crate) Pool<Db>);

#[async_trait]
impl HealthCheck for ProgrammingCheck {
    fn title(&self) -> &'static str {
        "Channel programming"
    }

    async fn check(&self) -> Result<HealthCheckResult> {
        let row:Option<(i64,String,Option<String>,bool,bool)> = sqlx::query_as(
            r#"SELECT j."ChannelId",j."Phase",j."Issue",EXISTS (
                SELECT 1 FROM "ChannelPackageProgramme" p WHERE p."ChannelId"=j."ChannelId"
                    AND p."Issue" IS NOT NULL) AS "Partial",
                (a."Activated" IS 1 AND a."OrderedSlots" IS NULL) AS "Unbound"
               FROM "ChannelPackageJob" j LEFT JOIN "ChannelPackagePlayout" a
                 ON a."ChannelId"=j."ChannelId"
               ORDER BY j."Phase"='failed' DESC, "Unbound" DESC, "Partial" DESC, j."Phase"='ready', j."ChannelId" LIMIT 1"#)
            .fetch_optional(&self.0).await.map_err(sqlx_error)?;
        let Some((id, phase, issue, partial, unbound)) = row else {
            return Ok(HealthCheckResult::not_applicable(self.title()));
        };
        let code = issue
            .as_deref()
            .map(|s| s.strip_prefix("replacement_").unwrap_or(s));
        let (status, message) = match (phase.as_str(), code) {
            ("failed", Some("no_playable_items" | "partial_snapshot")) => (
                HealthCheckStatus::Warning,
                "Some programmes could not be resolved. Check provider access.",
            ),
            ("failed", Some(code)) if code.starts_with("feed_") || code == "archive" => (
                HealthCheckStatus::Warning,
                "Check the package feed and provider access.",
            ),
            (phase, _) if phase == "failed" || unbound => (
                HealthCheckStatus::Warning,
                "Check managed publication and channel scheduling.",
            ),
            _ if partial => (
                HealthCheckStatus::Warning,
                "Some programmes could not be resolved. Check provider access.",
            ),
            ("ready", _) => return Ok(HealthCheckResult::pass(self.title())),
            _ => (HealthCheckStatus::Info, "Channel programming is pending."),
        };
        Ok(
            HealthCheckResult::new(self.title(), status, message, message)
                .with_link(format!("/channels?package=items-{id}#channel-package")),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Executor as _;

    #[tokio::test]
    async fn channel_package_health_warns_when_legacy_track_choices_are_ambiguous() {
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        pool.execute(r"CREATE TABLE ChannelPackageJob(ChannelId INTEGER, Phase TEXT, Issue TEXT);
            CREATE TABLE ChannelPackageProgramme(ChannelId INTEGER, Issue TEXT);
            CREATE TABLE ChannelPackagePlayout(ChannelId INTEGER, Activated INTEGER, OrderedSlots TEXT);
            INSERT INTO ChannelPackageJob VALUES (1,'ready',NULL),(2,'ready',NULL);
            INSERT INTO ChannelPackagePlayout VALUES (1,1,'[7]'),(2,1,NULL);")
            .await.unwrap();
        let check = ProgrammingCheck(pool.clone());
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::Warning
        );
        pool.execute("UPDATE ChannelPackagePlayout SET OrderedSlots='[8,9]' WHERE ChannelId=2")
            .await
            .unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
    }

    #[tokio::test]
    async fn channel_package_health_follows_links_without_probing_replacements() {
        let dir = tempfile::tempdir().unwrap();
        let pool = sqlx::SqlitePool::connect("sqlite::memory:").await.unwrap();
        pool.execute(r"CREATE TABLE ChannelPackage (PackageId TEXT, ChannelId INTEGER, LogoFile TEXT);
            CREATE TABLE Artwork (ChannelId INTEGER, ArtworkKind INTEGER, Path TEXT);
            CREATE TABLE ChannelPackageGraphic (PackageId TEXT, ImageFile TEXT, GraphicsElementId INTEGER, GraphicId TEXT);
            CREATE TABLE GraphicsElement (Id INTEGER, Config TEXT);
        ").await.unwrap();
        let check = ChannelPackageHealthCheck {
            pool: pool.clone(),
            root: dir.path().to_path_buf(),
        };
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::NotApplicable
        );
        let name = format!("{}.png", uuid::Uuid::new_v4());
        sqlx::query("INSERT INTO ChannelPackage VALUES ('news', 7, ?)")
            .bind(&name)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO Artwork VALUES (7, 2, ?)")
            .bind(&name)
            .execute(&pool)
            .await
            .unwrap();
        let warning = check.check().await.unwrap();
        assert_eq!(warning.status, HealthCheckStatus::Warning);
        assert_eq!(warning.link.unwrap().link, "/channels/7");
        assert!(!warning.message.contains(&name));
        let logos = dir.path().join("iptv/logos");
        std::fs::create_dir_all(&logos).unwrap();
        std::fs::write(logos.join(&name), b"present").unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
        pool.execute("UPDATE Artwork SET Path = 'replacement.png'")
            .await
            .unwrap();
        std::fs::remove_file(logos.join(&name)).unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);

        let images = dir.path().join("channel-packages");
        let image = images.join(&name);
        sqlx::query("INSERT INTO ChannelPackageGraphic VALUES ('news', ?, 1, 'station')")
            .bind(&name)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO GraphicsElement VALUES (1, ?)")
            .bind(serde_json::json!({"kind":"image","image":image}).to_string())
            .execute(&pool)
            .await
            .unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::Warning
        );
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(image, b"present").unwrap();
        assert_eq!(check.check().await.unwrap().status, HealthCheckStatus::Pass);
        pool.execute("DELETE FROM GraphicsElement").await.unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::Warning
        );
    }
}
