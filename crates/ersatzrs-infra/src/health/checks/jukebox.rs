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
        let issues = metrics.invalid_grants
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
