use super::super::{
    async_trait, HealthCheck, HealthCheckError, HealthCheckResult, HealthCheckStatus, Result,
};
use crate::repositories::SqliteJukeboxRepository;
use ersatzrs_core::repositories::jukebox::JukeboxMonitoring;
use ersatzrs_time::Utc;

pub(crate) struct JukeboxHealthCheck(pub(crate) SqliteJukeboxRepository);

#[async_trait]
impl HealthCheck for JukeboxHealthCheck {
    fn title(&self) -> &'static str {
        "Video-jukebox requests"
    }
    async fn check(&self) -> Result<HealthCheckResult> {
        let metrics = self
            .0
            .metrics(Utc::now())
            .await
            .map_err(|e| HealthCheckError::Database(e.to_string()))?;
        let repository = &self.0;
        let needs_worker = metrics.configured_channels > 0
            && sqlx::query_scalar::<_, bool>(
                r#"SELECT EXISTS(SELECT 1 FROM "JukeboxChannel" j
               JOIN "Channel" c ON c."Id"=j."ChannelId" WHERE c."StreamingEngine"=1)"#,
            )
            .fetch_one(&repository.0)
            .await
            .map_err(|e| HealthCheckError::Database(e.to_string()))?;
        let missing_worker = needs_worker
            && crate::next_engine::indexed_runtime::validate_jukebox_worker()
                .await
                .is_err();
        let invalid_cooldowns = crate::jukebox_cooldowns::invalid_producer_settings(&repository.0)
            .await
            .map_err(|e| HealthCheckError::Database(e.to_string()))?;
        let issues = invalid_cooldowns
            + metrics.invalid_grants
            + metrics.unavailable_viewer_channels
            + metrics.unavailable_media
            + metrics.stalled_claims
            + metrics.failed_handoffs_last_day
            + i64::from(missing_worker);
        let status = if issues > 0 {
            HealthCheckStatus::Warning
        } else if metrics.configured_channels == 0 {
            HealthCheckStatus::NotApplicable
        } else {
            HealthCheckStatus::Pass
        };
        let mut message = format!(
            "{} configured channels, {} waiting requests. Invalid channel grants: {}. Unavailable viewer channels: {}. Unavailable requested videos: {}. Stalled claims: {}. Failed handoffs in the last 24 hours: {}.",
            metrics.configured_channels, metrics.queue_depth, metrics.invalid_grants, metrics.unavailable_viewer_channels,
            metrics.unavailable_media, metrics.stalled_claims, metrics.failed_handoffs_last_day
        );
        if invalid_cooldowns > 0 {
            use std::fmt::Write as _;
            let _ = write!(message, " Invalid jukebox cooldown settings: {invalid_cooldowns}. Open Add-ons and correct the video or artist interval. Affected settings use the built-in default.");
        }
        if missing_worker {
            message.push_str(" A configured Next channel requires a worker with version 1 jukebox playback observations.");
        }
        Ok(HealthCheckResult::new(
            self.title(),
            status,
            message,
            format!("{issues} jukebox issues"),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::Executor;

    #[tokio::test]
    async fn jukebox_cooldown_health_reports_only_invalid_active_producer_settings() {
        let pool = crate::db::init("sqlite::memory:").await.unwrap();
        let check = JukeboxHealthCheck(SqliteJukeboxRepository(pool.clone()));
        let manifest = serde_json::json!({"capabilities":[{"id":"jukebox.viewer.v1"}],"settings":[
            {"key":"VIDEO_COOLDOWN_MINUTES","kind":"integer","default":"90"},
            {"key":"ARTIST_COOLDOWN_MINUTES","kind":"integer","default":"0"}
        ]});
        sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt)
             VALUES ('viewer','0.1.1',1,'digest','content',?,'fixture','2026-12-02','2026-12-02')")
            .bind(manifest.to_string()).execute(&pool).await.unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::NotApplicable
        );
        pool.execute("INSERT INTO AddonSetting(AddonId,Key,Value) VALUES ('viewer','ARTIST_COOLDOWN_MINUTES','-1')").await.unwrap();
        let result = check.check().await.unwrap();
        assert_eq!(result.status, HealthCheckStatus::Warning);
        assert!(result
            .message
            .contains("Invalid jukebox cooldown settings: 1"));
        pool.execute("UPDATE AddonInstallation SET Enabled=0")
            .await
            .unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::NotApplicable
        );
        pool.execute("UPDATE AddonInstallation SET Enabled=1, ManifestJson=json_set(ManifestJson, '$.capabilities[0].id','addon.check.v1')").await.unwrap();
        assert_eq!(
            check.check().await.unwrap().status,
            HealthCheckStatus::NotApplicable
        );
    }
}
