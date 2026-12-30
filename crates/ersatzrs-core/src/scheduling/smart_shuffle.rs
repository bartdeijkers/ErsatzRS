use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_domain::EntityId;
use ersatzrs_time::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

const POLICY_VERSION: u32 = 1;
const STATE_VERSION: u32 = 1;

#[must_use]
pub fn legacy_program_schedule_cooldown_config_key(schedule_id: EntityId) -> String {
    format!("scheduling.cooldown.program_schedule.{schedule_id}")
}

#[must_use]
pub fn legacy_playout_cooldown_config_key(playout_id: EntityId) -> String {
    format!("scheduling.cooldown.playout.{playout_id}")
}

#[must_use]
pub fn program_schedule_item_smart_shuffle_config_key(item_id: EntityId) -> String {
    format!("scheduling.smart_shuffle.program_schedule_item.{item_id}")
}

#[must_use]
pub fn block_item_smart_shuffle_config_key(item_id: EntityId) -> String {
    format!("scheduling.smart_shuffle.block_item.{item_id}")
}

/// Scope used to isolate active Smart Shuffle tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingSmartShuffleScope {
    #[default]
    Playout,
    ScheduleItem,
    ContentSource,
}

/// Constraint behavior used when every deterministic candidate is blocked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingSmartShuffleMode {
    #[default]
    Soft,
}

/// Admin-facing presets. `Custom` leaves all explicit policy fields intact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingSmartShufflePreset {
    #[default]
    Off,
    Light,
    Balanced,
    Custom,
}

/// Similarity facet emitted for one scheduling candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SchedulingSmartShuffleRuleKind {
    Artist,
    AlbumArtist,
    Show,
    Season,
    ContentParent,
    Collection,
    Tag,
    Genre,
    Studio,
    ContentRating,
    Language,
    MusicLabel,
    Filter,
}

/// One ordered similarity rule from ADR 0019.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulingSmartShuffleRule {
    pub id: String,
    pub kind: SchedulingSmartShuffleRuleKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search: Option<String>,
}

/// Versioned, disabled-by-default Smart Shuffle policy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulingSmartShufflePolicy {
    #[serde(default = "policy_version")]
    pub version: u32,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub preset: SchedulingSmartShufflePreset,
    #[serde(default)]
    pub scope: SchedulingSmartShuffleScope,
    #[serde(default)]
    pub mode: SchedulingSmartShuffleMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_items: Option<u32>,
    /// Spacing after the whole scheduling unit finishes, formatted as HH:MM:SS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_duration: Option<String>,
    #[serde(default)]
    pub include_filler: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<SchedulingSmartShuffleRule>,
}

impl Default for SchedulingSmartShufflePolicy {
    fn default() -> Self {
        Self {
            version: POLICY_VERSION,
            enabled: false,
            preset: SchedulingSmartShufflePreset::Off,
            scope: SchedulingSmartShuffleScope::Playout,
            mode: SchedulingSmartShuffleMode::Soft,
            after_items: None,
            after_duration: None,
            include_filler: false,
            rules: Vec::new(),
        }
    }
}

impl SchedulingSmartShufflePolicy {
    #[must_use]
    pub fn is_disabled(&self) -> bool {
        *self == Self::default()
    }

    /// Return the effective policy for an admin preset.
    #[must_use]
    pub fn for_preset(preset: SchedulingSmartShufflePreset) -> Self {
        let common_rules = || {
            vec![
                rule("artist", SchedulingSmartShuffleRuleKind::Artist),
                rule("show", SchedulingSmartShuffleRuleKind::Show),
                rule(
                    "content_parent",
                    SchedulingSmartShuffleRuleKind::ContentParent,
                ),
            ]
        };
        match preset {
            SchedulingSmartShufflePreset::Off => Self::default(),
            SchedulingSmartShufflePreset::Light => Self {
                enabled: true,
                preset,
                after_items: Some(2),
                rules: common_rules(),
                ..Self::default()
            },
            SchedulingSmartShufflePreset::Balanced => Self {
                enabled: true,
                preset,
                after_items: Some(4),
                after_duration: Some("00:30:00".to_owned()),
                rules: common_rules()
                    .into_iter()
                    .chain([
                        rule("season", SchedulingSmartShuffleRuleKind::Season),
                        rule("collection", SchedulingSmartShuffleRuleKind::Collection),
                        rule("tag", SchedulingSmartShuffleRuleKind::Tag),
                    ])
                    .collect(),
                ..Self::default()
            },
            SchedulingSmartShufflePreset::Custom => Self {
                enabled: true,
                preset,
                ..Self::default()
            },
        }
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.enabled
            && (!self.rules.is_empty())
            && (self.after_items.is_some() || self.after_duration_value().is_some())
    }

    #[must_use]
    pub fn after_duration_value(&self) -> Option<Duration> {
        self.after_duration
            .as_deref()
            .and_then(parse_policy_duration)
            .filter(|duration| *duration > Duration::zero())
    }

    #[must_use]
    pub fn scope_key(
        &self,
        playout_id: EntityId,
        schedule_item: Option<EntityId>,
        content_source: Option<&str>,
    ) -> String {
        match self.scope {
            SchedulingSmartShuffleScope::Playout => format!("playout:{playout_id}"),
            SchedulingSmartShuffleScope::ScheduleItem => schedule_item.map_or_else(
                || format!("playout:{playout_id}"),
                |id| format!("schedule_item:{id}"),
            ),
            SchedulingSmartShuffleScope::ContentSource => content_source.map_or_else(
                || format!("playout:{playout_id}"),
                |key| format!("content_source:{key}"),
            ),
        }
    }
}

fn policy_version() -> u32 {
    POLICY_VERSION
}

fn rule(id: &str, kind: SchedulingSmartShuffleRuleKind) -> SchedulingSmartShuffleRule {
    SchedulingSmartShuffleRule {
        id: id.to_owned(),
        kind,
        search: None,
    }
}

fn parse_policy_duration(value: &str) -> Option<Duration> {
    let parts = value
        .trim()
        .split(':')
        .map(str::parse::<i64>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    match parts.as_slice() {
        [seconds] => Some(Duration::seconds(*seconds)),
        [minutes, seconds] if *seconds < 60 => {
            Some(Duration::minutes(*minutes) + Duration::seconds(*seconds))
        }
        [hours, minutes, seconds] if *minutes < 60 && *seconds < 60 => Some(
            Duration::hours(*hours) + Duration::minutes(*minutes) + Duration::seconds(*seconds),
        ),
        _ => None,
    }
}

/// One candidate in the scheduler's existing deterministic base order.
#[derive(Debug, Clone, Copy)]
pub struct SchedulingSmartShuffleCandidate<'a> {
    pub media_item_id: EntityId,
    pub tags: &'a BTreeSet<String>,
}

/// An indivisible scheduling unit. Tags are the union of all child tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedulingSmartShuffleUnit {
    pub media_item_ids: Vec<EntityId>,
    pub tags: BTreeSet<String>,
    pub duration: Duration,
}

/// Playback capability and filler participation for one recorded unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulingSmartShuffleRecordContext {
    pub playback_order_randomized: bool,
    pub is_filler: bool,
}

impl SchedulingSmartShuffleRecordContext {
    #[must_use]
    pub const fn new(playback_order_randomized: bool, is_filler: bool) -> Self {
        Self {
            playback_order_randomized,
            is_filler,
        }
    }
}

impl SchedulingSmartShuffleUnit {
    #[must_use]
    pub fn single(media_item_id: EntityId, tags: BTreeSet<String>, duration: Duration) -> Self {
        Self {
            media_item_ids: vec![media_item_id],
            tags,
            duration,
        }
    }

    #[must_use]
    pub fn grouped(children: impl IntoIterator<Item = Self>) -> Self {
        let mut media_item_ids = Vec::new();
        let mut tags = BTreeSet::new();
        let mut duration = Duration::zero();
        for child in children {
            media_item_ids.extend(child.media_item_ids);
            tags.extend(child.tags);
            duration += child.duration;
        }
        Self {
            media_item_ids,
            tags,
            duration,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SchedulingSmartShuffleEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_after_items: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    release_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
struct SchedulingSmartShuffleBucket {
    completed_items: u64,
    active: BTreeMap<String, SchedulingSmartShuffleEntry>,
}

/// Versioned runtime state persisted in `PlayoutAnchor.Context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SchedulingSmartShuffleState {
    #[serde(default = "state_version")]
    pub version: u32,
    #[serde(default)]
    buckets: BTreeMap<String, SchedulingSmartShuffleBucket>,
}

impl Default for SchedulingSmartShuffleState {
    fn default() -> Self {
        Self {
            version: STATE_VERSION,
            buckets: BTreeMap::new(),
        }
    }
}

impl SchedulingSmartShuffleState {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.buckets.is_empty()
    }

    pub(crate) fn normalize_timestamps(
        &mut self,
        normalize: impl Fn(DateTime<Utc>) -> DateTime<Utc> + Copy,
    ) {
        for bucket in self.buckets.values_mut() {
            for entry in bucket.active.values_mut() {
                entry.release_at = entry.release_at.map(normalize);
            }
        }
    }

    /// Select from the supplied base order without random rejection.
    #[must_use]
    pub fn select_candidate(
        &self,
        policy: &SchedulingSmartShufflePolicy,
        scope_key: &str,
        scheduled_at: DateTime<Utc>,
        candidates: &[SchedulingSmartShuffleCandidate<'_>],
    ) -> Option<usize> {
        if candidates.is_empty() {
            return None;
        }
        self.select_candidate_iter(policy, scope_key, scheduled_at, candidates.iter().copied())
    }

    pub(super) fn select_candidate_iter<'a>(
        &self,
        policy: &SchedulingSmartShufflePolicy,
        scope_key: &str,
        scheduled_at: DateTime<Utc>,
        mut candidates: impl Iterator<Item = SchedulingSmartShuffleCandidate<'a>>,
    ) -> Option<usize> {
        if !policy.is_active() {
            return candidates.next().map(|_| 0);
        }

        let empty_bucket = SchedulingSmartShuffleBucket::default();
        let bucket = self.buckets.get(scope_key).unwrap_or(&empty_bucket);
        let mut fallback = None;
        for (base_rank, candidate) in candidates.enumerate() {
            let score = candidate_score(bucket, scheduled_at, base_rank, &candidate);
            // Unblocked candidates have no release penalties, so base rank
            // always favors the first one in the existing playback order.
            if score.blocked_tags == 0 {
                return Some(base_rank);
            }
            if fallback.is_none_or(|best| score < best) {
                fallback = Some(score);
            }
        }
        let score = fallback?;
        tracing::warn!(
            scope = scope_key,
            media_item_id = score.media_item_id,
            blocked_tags = score.blocked_tags,
            "all Smart Shuffle candidates were blocked; selected deterministic soft fallback"
        );
        Some(score.base_rank)
    }

    /// Advance shared playout spacing and activate tags for a randomized unit.
    pub fn record_unit(
        &mut self,
        policy: &SchedulingSmartShufflePolicy,
        playout_id: EntityId,
        scope_key: &str,
        scheduled_at: DateTime<Utc>,
        unit: &SchedulingSmartShuffleUnit,
        context: SchedulingSmartShuffleRecordContext,
    ) {
        let playout_scope_key = format!("playout:{playout_id}");
        let advanced_playout =
            !context.is_filler && self.advance_existing_bucket(&playout_scope_key, scheduled_at);

        if !context.playback_order_randomized
            || !policy.is_active()
            || (context.is_filler && !policy.include_filler)
        {
            return;
        }

        let bucket = self.buckets.entry(scope_key.to_owned()).or_default();
        if scope_key != playout_scope_key || !advanced_playout {
            Self::advance_bucket(bucket, scheduled_at);
        }

        let finish = scheduled_at + unit.duration;
        for tag in &unit.tags {
            bucket.active.insert(
                tag.clone(),
                SchedulingSmartShuffleEntry {
                    release_after_items: policy
                        .after_items
                        .map(|count| bucket.completed_items.saturating_add(u64::from(count))),
                    release_at: policy
                        .after_duration_value()
                        .map(|duration| finish + duration),
                },
            );
        }
    }

    fn advance_existing_bucket(&mut self, scope_key: &str, scheduled_at: DateTime<Utc>) -> bool {
        let Some(bucket) = self.buckets.get_mut(scope_key) else {
            return false;
        };
        Self::advance_bucket(bucket, scheduled_at);
        true
    }

    fn advance_bucket(bucket: &mut SchedulingSmartShuffleBucket, scheduled_at: DateTime<Utc>) {
        bucket.completed_items = bucket.completed_items.saturating_add(1);
        bucket.active.retain(|_, entry| {
            entry
                .release_after_items
                .is_some_and(|release| bucket.completed_items < release)
                || entry
                    .release_at
                    .is_some_and(|release| scheduled_at < release)
        });
    }
}

fn state_version() -> u32 {
    STATE_VERSION
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CandidateScore {
    blocked_tags: usize,
    latest_release_at: Option<DateTime<Utc>>,
    largest_item_distance: u64,
    base_rank: usize,
    media_item_id: EntityId,
}

impl Ord for CandidateScore {
    fn cmp(&self, other: &Self) -> Ordering {
        self.blocked_tags
            .cmp(&other.blocked_tags)
            .then(self.latest_release_at.cmp(&other.latest_release_at))
            .then(self.largest_item_distance.cmp(&other.largest_item_distance))
            .then(self.base_rank.cmp(&other.base_rank))
            .then(self.media_item_id.cmp(&other.media_item_id))
    }
}

impl PartialOrd for CandidateScore {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn candidate_score(
    bucket: &SchedulingSmartShuffleBucket,
    scheduled_at: DateTime<Utc>,
    base_rank: usize,
    candidate: &SchedulingSmartShuffleCandidate<'_>,
) -> CandidateScore {
    let mut score = CandidateScore {
        blocked_tags: 0,
        latest_release_at: None,
        largest_item_distance: 0,
        base_rank,
        media_item_id: candidate.media_item_id,
    };
    for entry in candidate
        .tags
        .iter()
        .filter_map(|tag| bucket.active.get(tag))
    {
        let distance = entry
            .release_after_items
            .map_or(0, |release| release.saturating_sub(bucket.completed_items));
        if distance > 0
            || entry
                .release_at
                .is_some_and(|release| scheduled_at < release)
        {
            score.blocked_tags += 1;
            score.latest_release_at = score.latest_release_at.max(entry.release_at);
            score.largest_item_distance = score.largest_item_distance.max(distance);
        }
    }
    score
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_time::TimeZone;

    fn at(minute: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 7, 17, 12, minute, 0)
            .single()
            .unwrap()
    }

    fn tags(values: &[&str]) -> BTreeSet<String> {
        values.iter().map(|value| (*value).to_owned()).collect()
    }

    fn primary(randomized: bool) -> SchedulingSmartShuffleRecordContext {
        SchedulingSmartShuffleRecordContext::new(randomized, false)
    }

    fn custom_policy(
        after_items: Option<u32>,
        after_duration: Option<&str>,
    ) -> SchedulingSmartShufflePolicy {
        SchedulingSmartShufflePolicy {
            enabled: true,
            preset: SchedulingSmartShufflePreset::Custom,
            after_items,
            after_duration: after_duration.map(str::to_owned),
            rules: vec![rule("artist", SchedulingSmartShuffleRuleKind::Artist)],
            ..SchedulingSmartShufflePolicy::default()
        }
    }

    #[test]
    fn new_facet_rule_kinds_use_stable_snake_case_contracts() {
        for (kind, expected) in [
            (
                SchedulingSmartShuffleRuleKind::ContentRating,
                "content_rating",
            ),
            (SchedulingSmartShuffleRuleKind::Language, "language"),
            (SchedulingSmartShuffleRuleKind::MusicLabel, "music_label"),
        ] {
            assert_eq!(
                serde_json::to_string(&kind).unwrap(),
                format!("\"{expected}\"")
            );
            assert_eq!(
                serde_json::from_str::<SchedulingSmartShuffleRuleKind>(&format!("\"{expected}\""))
                    .unwrap(),
                kind
            );
        }
    }

    #[test]
    fn version_one_policies_without_new_facets_remain_compatible() {
        let json = r#"{
            "version": 1,
            "enabled": true,
            "preset": "custom",
            "scope": "playout",
            "mode": "soft",
            "after_items": 2,
            "include_filler": false,
            "rules": [{"id": "genre", "kind": "genre"}]
        }"#;

        let policy: SchedulingSmartShufflePolicy = serde_json::from_str(json).unwrap();
        assert_eq!(policy.version, 1);
        assert_eq!(policy.rules.len(), 1);
        assert_eq!(policy.rules[0].kind, SchedulingSmartShuffleRuleKind::Genre);
        assert_eq!(policy.after_items, Some(2));
    }

    #[test]
    fn disabled_policy_preserves_base_order_and_empty_state() {
        let state = SchedulingSmartShuffleState::default();
        let first = tags(&["artist:1"]);
        let second = tags(&["artist:2"]);
        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 9,
                tags: &first,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 3,
                tags: &second,
            },
        ];

        assert_eq!(
            state.select_candidate(
                &SchedulingSmartShufflePolicy::default(),
                "playout:1",
                at(0),
                &candidates
            ),
            Some(0)
        );
        assert_eq!(state, SchedulingSmartShuffleState::default());
    }

    #[test]
    fn selection_stops_at_first_clear_candidate_and_handles_empty_orders() {
        let policy = custom_policy(Some(2), None);
        let mut state = SchedulingSmartShuffleState::default();
        let unit = SchedulingSmartShuffleUnit::single(1, tags(&["artist:1"]), Duration::minutes(1));
        state.record_unit(&policy, 1, "playout:1", at(0), &unit, primary(true));
        for mode in [
            &policy,
            &SchedulingSmartShufflePolicy::default(),
            &custom_policy(None, Some("9223372036854775807")),
        ] {
            assert_eq!(state.select_candidate(mode, "playout:1", at(1), &[]), None);
        }

        let empty = tags(&[]);
        let mut visited = Vec::new();
        let candidates = [3, 2, 1].into_iter().map(|id| {
            visited.push(id);
            SchedulingSmartShuffleCandidate {
                media_item_id: id,
                tags: if id == 3 { &unit.tags } else { &empty },
            }
        });
        assert_eq!(
            state.select_candidate_iter(&policy, "playout:1", at(1), candidates),
            Some(1)
        );
        assert_eq!(visited, [3, 2]);
    }

    #[test]
    fn media_selection_wraps_to_untagged_items_in_cursor_order() {
        use crate::scheduling::{MediaEnumerator, SchedulingMediaItem};
        use ersatzrs_domain::PlaybackOrder;

        let policy = custom_policy(Some(2), None);
        let mut state = SchedulingSmartShuffleState::default();
        let unit = SchedulingSmartShuffleUnit::single(3, tags(&["artist:1"]), Duration::minutes(1));
        state.record_unit(&policy, 1, "playout:1", at(0), &unit, primary(true));
        let rows = [2, 1, 3].map(|id| SchedulingMediaItem::new(id, unit.duration));
        let mut source =
            MediaEnumerator::new("source", rows.into()).with_playback_order(PlaybackOrder::Shuffle);
        source.set_index(2);
        source.select_with_smart_shuffle(
            &policy,
            &state,
            "playout:1",
            at(1),
            &BTreeMap::from([(3, unit.tags)]),
        );
        assert_eq!(source.current_index(), 2);
        assert_eq!(
            source.items.iter().map(|row| row.id).collect::<Vec<_>>(),
            [3, 1, 2]
        );
    }

    #[test]
    fn blocked_order_preserves_time_distance_and_base_rank_ties() {
        let policy = custom_policy(Some(5), Some("00:05:00"));
        let mut state = SchedulingSmartShuffleState::default();
        let bucket = state.buckets.entry("playout:1".to_owned()).or_default();
        bucket.completed_items = 10;
        for (tag, count, minute) in [("time", 9, 8), ("far", 14, 2), ("near", 12, 2)] {
            bucket.active.insert(
                tag.to_owned(),
                SchedulingSmartShuffleEntry {
                    release_after_items: Some(count),
                    release_at: Some(at(minute)),
                },
            );
        }
        // A time-only block still competes with count-only blocks. Preserve
        // the release timestamp even when only the count remains active.
        let sets = [
            tags(&["time"]),
            tags(&["far"]),
            tags(&["near"]),
            tags(&["near"]),
        ];
        let candidates = [4, 3, 2, 1]
            .into_iter()
            .zip(&sets)
            .map(|(media_item_id, tags)| SchedulingSmartShuffleCandidate {
                media_item_id,
                tags,
            });
        assert_eq!(
            state.select_candidate_iter(&policy, "playout:1", at(3), candidates),
            Some(2)
        );
    }

    #[test]
    fn item_count_cooldown_avoids_then_releases_a_group() {
        let policy = custom_policy(Some(2), None);
        let mut state = SchedulingSmartShuffleState::default();
        let first_tags = tags(&["artist:1"]);
        let other_tags = tags(&["artist:2"]);
        let first_unit =
            SchedulingSmartShuffleUnit::single(1, first_tags.clone(), Duration::minutes(3));
        state.record_unit(&policy, 1, "playout:1", at(0), &first_unit, primary(true));

        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 2,
                tags: &first_tags,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 3,
                tags: &other_tags,
            },
        ];
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(3), &candidates),
            Some(1)
        );

        for minute in [3, 6] {
            let unit =
                SchedulingSmartShuffleUnit::single(3, other_tags.clone(), Duration::minutes(3));
            state.record_unit(&policy, 1, "playout:1", at(minute), &unit, primary(true));
        }
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(9), &candidates),
            Some(0)
        );
    }

    #[test]
    fn playout_item_count_advances_across_disabled_units() {
        let policy = custom_policy(Some(2), None);
        let disabled = SchedulingSmartShufflePolicy {
            scope: SchedulingSmartShuffleScope::ScheduleItem,
            ..SchedulingSmartShufflePolicy::default()
        };
        let mut state = SchedulingSmartShuffleState::default();
        let repeated_tags = tags(&["artist:1"]);
        let other_tags = tags(&["artist:2"]);
        state.record_unit(
            &policy,
            1,
            "playout:1",
            at(0),
            &SchedulingSmartShuffleUnit::single(1, repeated_tags.clone(), Duration::minutes(1)),
            primary(true),
        );

        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 2,
                tags: &repeated_tags,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 3,
                tags: &other_tags,
            },
        ];
        let off_unit =
            SchedulingSmartShuffleUnit::single(3, other_tags.clone(), Duration::minutes(1));
        state.record_unit(
            &disabled,
            1,
            "schedule_item:2",
            at(1),
            &off_unit,
            primary(true),
        );
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(2), &candidates),
            Some(1)
        );

        state.record_unit(
            &disabled,
            1,
            "schedule_item:3",
            at(2),
            &off_unit,
            primary(true),
        );
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(3), &candidates),
            Some(0)
        );
        assert!(!state.buckets.contains_key("schedule_item:2"));
        assert!(!state.buckets.contains_key("schedule_item:3"));
    }

    #[test]
    fn chronological_primary_units_advance_playout_spacing_without_activating_tags() {
        let playout_policy = custom_policy(Some(2), None);
        let item_policy = SchedulingSmartShufflePolicy {
            scope: SchedulingSmartShuffleScope::ScheduleItem,
            ..custom_policy(Some(2), None)
        };
        let mut state = SchedulingSmartShuffleState::default();
        let repeated_tags = tags(&["artist:1"]);
        let other_tags = tags(&["artist:2"]);
        state.record_unit(
            &playout_policy,
            1,
            "playout:1",
            at(0),
            &SchedulingSmartShuffleUnit::single(1, repeated_tags.clone(), Duration::minutes(1)),
            primary(true),
        );

        let chronological = SchedulingSmartShuffleUnit::single(
            3,
            tags(&["artist:chronological"]),
            Duration::minutes(1),
        );
        state.record_unit(
            &item_policy,
            1,
            "schedule_item:2",
            at(1),
            &chronological,
            primary(false),
        );
        assert!(!state.buckets.contains_key("schedule_item:2"));

        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 2,
                tags: &repeated_tags,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 3,
                tags: &other_tags,
            },
        ];
        assert_eq!(
            state.select_candidate(&playout_policy, "playout:1", at(2), &candidates),
            Some(1)
        );

        state.record_unit(
            &item_policy,
            1,
            "schedule_item:3",
            at(2),
            &chronological,
            primary(false),
        );
        assert_eq!(
            state.select_candidate(&playout_policy, "playout:1", at(3), &candidates),
            Some(0)
        );
        assert!(!state.buckets.contains_key("schedule_item:3"));
    }

    #[test]
    fn duration_cooldown_uses_unit_finish_and_longer_threshold_wins() {
        let policy = custom_policy(Some(1), Some("00:10:00"));
        let mut state = SchedulingSmartShuffleState::default();
        let first_tags = tags(&["show:1"]);
        let other_tags = tags(&["show:2"]);
        state.record_unit(
            &policy,
            1,
            "playout:1",
            at(0),
            &SchedulingSmartShuffleUnit::single(1, first_tags.clone(), Duration::minutes(5)),
            primary(true),
        );
        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 2,
                tags: &first_tags,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 3,
                tags: &other_tags,
            },
        ];
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(14), &candidates),
            Some(1)
        );
        state.record_unit(
            &policy,
            1,
            "playout:1",
            at(5),
            &SchedulingSmartShuffleUnit::single(3, other_tags.clone(), Duration::minutes(1)),
            primary(true),
        );
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(15), &candidates),
            Some(0)
        );
    }

    #[test]
    fn impossible_constraints_relax_by_penalty_then_base_rank() {
        let policy = custom_policy(Some(5), None);
        let mut state = SchedulingSmartShuffleState::default();
        let many_tags = tags(&["artist:1", "tag:live"]);
        let one_tag = tags(&["artist:2"]);
        for (id, item_tags) in [(1, many_tags.clone()), (2, one_tag.clone())] {
            state.record_unit(
                &policy,
                1,
                "playout:1",
                at(0),
                &SchedulingSmartShuffleUnit::single(id, item_tags, Duration::minutes(1)),
                primary(true),
            );
        }
        let candidates = [
            SchedulingSmartShuffleCandidate {
                media_item_id: 9,
                tags: &many_tags,
            },
            SchedulingSmartShuffleCandidate {
                media_item_id: 8,
                tags: &one_tag,
            },
        ];
        assert_eq!(
            state.select_candidate(&policy, "playout:1", at(2), &candidates),
            Some(1)
        );
    }

    #[test]
    fn grouped_unit_unions_tags_and_duration() {
        let unit = SchedulingSmartShuffleUnit::grouped([
            SchedulingSmartShuffleUnit::single(1, tags(&["show:1"]), Duration::minutes(20)),
            SchedulingSmartShuffleUnit::single(
                2,
                tags(&["show:1", "season:2"]),
                Duration::minutes(22),
            ),
        ]);
        assert_eq!(unit.media_item_ids, vec![1, 2]);
        assert_eq!(unit.tags, tags(&["show:1", "season:2"]));
        assert_eq!(unit.duration, Duration::minutes(42));
    }

    #[test]
    fn state_round_trip_is_versioned_and_deterministic() {
        let policy = custom_policy(Some(3), Some("00:05:00"));
        let mut state = SchedulingSmartShuffleState::default();
        state.record_unit(
            &policy,
            1,
            "content_source:music",
            at(0),
            &SchedulingSmartShuffleUnit::single(1, tags(&["artist:1"]), Duration::minutes(3)),
            primary(true),
        );
        let json = serde_json::to_string(&state).unwrap();
        assert!(json.contains("\"version\":1"));
        assert_eq!(
            serde_json::from_str::<SchedulingSmartShuffleState>(&json).unwrap(),
            state
        );
    }
}
