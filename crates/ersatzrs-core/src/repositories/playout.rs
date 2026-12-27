use async_trait::async_trait;
use ersatzrs_domain::{
    EntityId, Playout, PlayoutBuildStatus, PlayoutGap, PlayoutHistory, PlayoutItem,
    PlayoutProgramScheduleAnchor, PlayoutScheduleItemFillGroupIndex,
};
use ersatzrs_time::{DateTime, Utc};

use super::Result;
use crate::scheduling::SchedulingResult;

/// Active media on the requested channel's clock, after projecting any mirror
/// offset. External schedules do not have a persisted item or file identity.
pub struct ActivePlayback {
    pub playout_item_id: i64,
    pub jukebox_request_id: Option<i64>,
    pub media_path: String,
    pub media_item_id: i64,
    pub media_version_id: i64,
    pub media_file_id: i64,
    pub content_duration: std::time::Duration,
    pub in_point: std::time::Duration,
    pub out_point: std::time::Duration,
    pub playout_start: DateTime<Utc>,
    pub playout_finish: DateTime<Utc>,
    pub disable_watermarks: bool,
    pub preferred_audio_language_code: Option<String>,
    pub preferred_audio_title: Option<String>,
    pub preferred_subtitle_language_code: Option<String>,
    pub subtitle_mode: Option<ersatzrs_domain::ChannelSubtitleMode>,
    pub has_pinned_stream_selection: bool,
    pub video_stream_index: Option<i32>,
    pub audio_stream_index: Option<i32>,
    pub subtitle_stream_index: Option<i32>,
    pub remote: Option<ActiveRemoteStream>,
}

/// Declared source before publication selection or runtime add-on resolution.
/// Keep URLs and fallback queries out of diagnostic representations.
pub struct ActiveRemoteStream {
    pub id: EntityId,
    pub url: Option<String>,
    pub addon: Option<String>,
    pub duration: Option<String>,
    pub fallback_query: Option<String>,
    pub liveness: ersatzrs_domain::RemoteStreamLiveness,
    pub is_live: bool,
}

/// Persisted source-comparison or refresh work, including delayed retries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayoutPendingWork {
    #[default]
    None,
    Pending,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutListAdminRow {
    pub id: EntityId,
    pub channel_number: String,
    pub channel_name: String,
    pub schedule_kind: i32,
    pub schedule_name: String,
    pub schedule_file: String,
    pub daily_rebuild_minutes: Option<i32>,
    pub build_success: Option<bool>,
    pub build_message: Option<String>,
    /// Last successful attempt, retained when a subsequent attempt fails.
    pub last_successful_build: Option<DateTime<Utc>>,
    /// Observed Scripted selection changes, or the accepted External JSON revision.
    pub source_revision: Option<i64>,
    pub refresh_work: PlayoutPendingWork,
    pub source_work: PlayoutPendingWork,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutDetailAdminItem {
    pub title: String,
    pub start: String,
    pub finish: String,
    pub scheduling_context: Option<String>,
    pub filler_kind: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutCreateChannelAdmin {
    pub id: EntityId,
    pub number: String,
    pub name: String,
    pub playout_count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutCreateScheduleAdmin {
    pub id: EntityId,
    pub name: String,
    pub item_count: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutCreateAdmin {
    pub channel_id: EntityId,
    pub schedule_kind: i32,
    pub program_schedule_id: Option<EntityId>,
    pub schedule_file: String,
    pub seed: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutDecoGroupAdmin {
    pub id: EntityId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutDecoAdmin {
    pub id: EntityId,
    pub group_id: EntityId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutKindEditorAdmin {
    pub id: EntityId,
    pub schedule_kind: i32,
    pub channel_number: String,
    pub channel_name: String,
    pub channel_playout_mode: i32,
    pub schedule_file: String,
    pub default_deco_id: Option<EntityId>,
    pub deco_groups: Vec<PlayoutDecoGroupAdmin>,
    pub decos: Vec<PlayoutDecoAdmin>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutNestedOptionAdmin {
    pub id: EntityId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutNestedChildOptionAdmin {
    pub id: EntityId,
    pub group_id: EntityId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutDateFilterAdmin {
    pub limit_to_date_range: bool,
    pub start_month: i32,
    pub start_day: i32,
    pub start_year: Option<i32>,
    pub end_month: i32,
    pub end_day: i32,
    pub end_year: Option<i32>,
    pub days_of_week: Vec<i32>,
    pub days_of_month: Vec<i32>,
    pub months_of_year: Vec<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutAlternateScheduleItemAdmin {
    pub id: EntityId,
    pub index: i32,
    pub program_schedule_id: EntityId,
    pub program_schedule_name: String,
    pub date_filter: PlayoutDateFilterAdmin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutAlternateSchedulesAdmin {
    pub playout_id: EntityId,
    pub channel_number: String,
    pub channel_name: String,
    pub schedules: Vec<PlayoutNestedOptionAdmin>,
    pub items: Vec<PlayoutAlternateScheduleItemAdmin>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutTemplateItemAdmin {
    pub id: EntityId,
    pub index: i32,
    pub template_group_id: EntityId,
    pub template_id: EntityId,
    pub template_name: String,
    pub deco_template_group_id: Option<EntityId>,
    pub deco_template_id: Option<EntityId>,
    pub deco_template_name: Option<String>,
    pub date_filter: PlayoutDateFilterAdmin,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayoutTemplatesAdmin {
    pub playout_id: EntityId,
    pub channel_number: String,
    pub channel_name: String,
    pub template_groups: Vec<PlayoutNestedOptionAdmin>,
    pub templates: Vec<PlayoutNestedChildOptionAdmin>,
    pub deco_template_groups: Vec<PlayoutNestedOptionAdmin>,
    pub deco_templates: Vec<PlayoutNestedChildOptionAdmin>,
    pub items: Vec<PlayoutTemplateItemAdmin>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SequentialPlayoutAdmin {
    pub id: EntityId,
    pub channel_number: String,
    pub channel_name: String,
    pub yaml_content: String,
}

#[async_trait]
pub trait PlayoutRepository: Send + Sync {
    /// Check a scripted playout against the host's runtime and file configuration.
    ///
    /// # Errors
    /// Returns a path-free diagnostic when the host cannot use this script.
    fn validate_scripted_schedule(
        &self,
        command: &crate::scheduling::ScriptedScheduleCommand,
    ) -> std::result::Result<(), &'static str>;

    /// Resolve an exact channel number to its playout for a machine reset.
    async fn id_for_channel_number(&self, number: &str) -> Result<Option<EntityId>>;

    /// Resolve the item containing the target instant (inclusive start,
    /// exclusive finish). Missing media is distinct from malformed state.
    async fn active_playback(
        &self,
        channel_id: EntityId,
        now: DateTime<Utc>,
    ) -> Result<Option<ActivePlayback>>;

    async fn get_with_anchor(&self, id: EntityId) -> Result<Playout>;
    /// Load the authoritative scheduler kind for a bounded admin action.
    /// Storage adapters should avoid loading the entire published timeline.
    async fn schedule_kind_admin(
        &self,
        id: EntityId,
    ) -> Result<ersatzrs_domain::PlayoutScheduleKind> {
        Ok(self.get_with_anchor(id).await?.schedule_kind)
    }
    async fn items_in_range(
        &self,
        playout_id: EntityId,
        start: DateTime<Utc>,
        finish: DateTime<Utc>,
    ) -> Result<Vec<PlayoutItem>>;
    /// Read half-open published Scripted overrides for the actual output channel.
    /// This never inherits a mirror's source playout or replays a script. Invalid
    /// active snapshots must fail closed, rather than masquerade as no override.
    async fn published_teletext_intervals_at(
        &self,
        _channel_id: EntityId,
        _when: DateTime<Utc>,
    ) -> Result<Vec<ersatzrs_domain::TeletextOverrideInterval>> {
        Err(super::RepositoryError::unavailable(
            "published teletext intervals",
            "published teletext interval reads are unsupported",
        ))
    }
    async fn replace_runtime_state(
        &self,
        playout: &Playout,
        gaps: &[PlayoutGap],
        history: &[PlayoutHistory],
        program_schedule_anchors: &[PlayoutProgramScheduleAnchor],
        fill_group_indices: &[PlayoutScheduleItemFillGroupIndex],
    ) -> Result<()>;
    /// Persist the outcome of a single playout build in one transaction.
    ///
    /// Respects `result.clear_items` (Reset deletes all existing rows; Classic
    /// Refresh can retain the already-built prefix through `retain_through`)
    /// vs. Continue semantics (delete only the ids listed in
    /// `result.items_to_remove` / `result.history_to_remove`, then append).
    ///
    /// # Errors
    ///
    /// Returns an error when any database operation inside the transaction
    /// fails.
    async fn apply_build_result(
        &self,
        result: &SchedulingResult,
        playout: &Playout,
        max_playout_offset: ersatzrs_time::Duration,
    ) -> Result<()>;
    async fn upsert_item(&self, item: &PlayoutItem) -> Result<()>;
    async fn delete_items_before(&self, playout_id: EntityId, cutoff: DateTime<Utc>) -> Result<()>;
    async fn upsert_build_status(&self, status: &PlayoutBuildStatus) -> Result<()>;
    async fn list_admin(
        &self,
        query: &str,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<PlayoutListAdminRow>>;
    async fn count_admin(&self) -> Result<u64>;
    async fn count_failed_builds_admin(&self) -> Result<u32>;
    async fn list_detail_admin(
        &self,
        playout_id: EntityId,
        show_filler: bool,
        now: DateTime<Utc>,
        offset: i64,
        limit: i64,
    ) -> Result<Vec<PlayoutDetailAdminItem>>;
    async fn count_detail_admin(
        &self,
        playout_id: EntityId,
        show_filler: bool,
        now: DateTime<Utc>,
    ) -> Result<u64>;
    async fn list_create_channels_admin(&self) -> Result<Vec<PlayoutCreateChannelAdmin>>;
    async fn list_create_schedules_admin(&self) -> Result<Vec<PlayoutCreateScheduleAdmin>>;
    async fn create_admin(&self, playout: &PlayoutCreateAdmin) -> Result<EntityId>;
    async fn delete_admin(&self, id: EntityId) -> Result<()>;
    async fn list_id_kinds_admin(&self) -> Result<Vec<(EntityId, i32)>>;
    async fn save_daily_reset_admin(
        &self,
        id: EntityId,
        daily_rebuild_minutes: Option<i32>,
    ) -> Result<()>;
    async fn save_schedule_file_admin(
        &self,
        id: EntityId,
        schedule_kind: i32,
        schedule_file: &str,
    ) -> Result<()>;
    async fn get_kind_editor_admin(
        &self,
        id: EntityId,
        schedule_kind: i32,
    ) -> Result<Option<PlayoutKindEditorAdmin>>;
    async fn deco_exists_admin(&self, id: EntityId) -> Result<bool>;
    async fn save_default_deco_admin(&self, id: EntityId, deco_id: Option<EntityId>) -> Result<()>;
    async fn get_alternate_schedules_admin(
        &self,
        id: EntityId,
    ) -> Result<Option<PlayoutAlternateSchedulesAdmin>>;
    async fn save_alternate_schedules_admin(
        &self,
        id: EntityId,
        items: &[PlayoutAlternateScheduleItemAdmin],
    ) -> Result<()>;
    async fn has_items_admin(&self, id: EntityId) -> Result<bool>;
    async fn get_templates_admin(&self, id: EntityId) -> Result<Option<PlayoutTemplatesAdmin>>;
    async fn save_templates_admin(
        &self,
        id: EntityId,
        items: &[PlayoutTemplateItemAdmin],
    ) -> Result<()>;
    async fn erase_items_admin(&self, id: EntityId) -> Result<()>;
    async fn get_sequential_admin(&self, id: EntityId) -> Result<Option<SequentialPlayoutAdmin>>;
    async fn erase_items_and_history_admin(&self, id: EntityId) -> Result<()>;
    async fn enrich_scheduling_context_admin(&self, serialized: &str) -> Result<String>;
}
