//! Session-owned filler for upstream `DynamicPlayoutItemService` gap callbacks.

use ersatzrs_core::repositories::{ChannelRepository as _, RepositoryError, Result};
use ersatzrs_domain::{Channel, PlayoutItem, StreamingEngine};
use ersatzrs_time::{DateTime, Duration, Utc};
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{timeout_at, Instant};
use uuid::Uuid;

use super::{
    dynamic_item, dynamic_projection, host::NextHost, protocol, schedule, selection, source,
};
use crate::{fallback_playback, playback, repositories::make_repositories};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Gap {
    pub(super) start: DateTime<Utc>,
    pub(super) finish: DateTime<Utc>,
}

impl Gap {
    fn id(self) -> String {
        format!(
            "fallback-{}-{}-{}-{}",
            self.start.timestamp(),
            self.start.timestamp_subsec_nanos(),
            self.finish.timestamp(),
            self.finish.timestamp_subsec_nanos()
        )
    }
}

// Match the persisted schedule's 100-nanosecond precision in callback bounds.
fn timestamp_ticks(time: DateTime<Utc>) -> Result<i64> {
    if !time.timestamp_subsec_nanos().is_multiple_of(100) {
        return Err(unavailable());
    }
    time.timestamp()
        .checked_mul(10_000_000)
        .and_then(|seconds| seconds.checked_add(i64::from(time.timestamp_subsec_nanos() / 100)))
        .ok_or_else(unavailable)
}

fn from_timestamp_ticks(ticks: i64) -> Result<DateTime<Utc>> {
    let nanos = u32::try_from(ticks.rem_euclid(10_000_000) * 100).map_err(|_| unavailable())?;
    DateTime::from_timestamp(ticks.div_euclid(10_000_000), nanos).ok_or_else(unavailable)
}

pub(super) struct Occurrence {
    pub(super) gap: Gap,
    pub(super) item: PlayoutItem,
    audio: Option<usize>,
    descriptor: String,
    concrete: Option<protocol::PlayoutItem>,
}

struct Projection {
    snapshot: dynamic_projection::Snapshot,
    credits: Option<String>,
    remote: bool,
}

type FallbackContext = (super::host::NextStart, Arc<Mutex<Option<Occurrence>>>);

// Upstream ChannelConfigConverter and PlayoutItemConverter share the legacy
// custom-background preference for emergency cards and ordinary offline gaps.
pub(super) async fn background_image() -> std::path::PathBuf {
    background_image_in(&crate::file_system_layout::resources_cache_folder()).await
}

pub(super) async fn background_image_in(folder: &std::path::Path) -> std::path::PathBuf {
    let custom = folder.join("background.png");
    if tokio::fs::metadata(&custom)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        custom
    } else {
        folder.join("_background.png")
    }
}

fn background_item(
    gap: Gap,
    now: DateTime<Utc>,
    image: &std::path::Path,
) -> Result<protocol::PlayoutItem> {
    Ok(protocol::PlayoutItem {
        id: format!("{}-background", gap.id()),
        start: now,
        finish: gap.finish,
        source: Some(protocol::Source::Local {
            path: image.to_str().ok_or_else(unavailable)?.to_owned(),
            probe_hint: None,
            in_point_ms: None,
            out_point_ms: None,
        }),
        tracks: None,
        watermark: None,
        graphics: Vec::new(),
    })
}

/// Fill only internal gaps, retaining overlapping programmes and outer bounds.
pub(super) fn insert_gaps(
    relay: &super::media::MediaRelay,
    channel_id: i64,
    start: DateTime<Utc>,
    mut items: Vec<protocol::PlayoutItem>,
) -> Result<(Vec<protocol::PlayoutItem>, Vec<Gap>)> {
    items.sort_by_key(|item| item.start);
    let mut result = Vec::with_capacity(items.len());
    let mut gaps = Vec::new();
    let mut last_finish = Some(start);
    for item in items {
        if let Some(finish) = last_finish {
            if finish < item.start {
                let gap = Gap {
                    start: finish,
                    finish: item.start,
                };
                gaps.push(gap);
                result.push(protocol::PlayoutItem {
                    id: gap.id(),
                    start: gap.start,
                    finish: gap.finish,
                    source: Some(relay.fallback_source(
                        channel_id,
                        timestamp_ticks(gap.start)?,
                        timestamp_ticks(gap.finish)?,
                    )?),
                    tracks: None,
                    watermark: None,
                    graphics: Vec::new(),
                });
            }
        }
        last_finish = Some(last_finish.map_or(item.finish, |finish| finish.max(item.finish)));
        result.push(item);
    }
    Ok((result, gaps))
}

/// The finite preview has an explicit outer bound, unlike ordinary publication.
pub(super) fn insert_bounded_gaps(
    relay: &super::media::MediaRelay,
    channel_id: i64,
    start: DateTime<Utc>,
    finish: DateTime<Utc>,
    items: Vec<protocol::PlayoutItem>,
) -> Result<(Vec<protocol::PlayoutItem>, Vec<Gap>)> {
    if finish <= start {
        return Err(unavailable());
    }
    let (mut items, mut gaps) = insert_gaps(relay, channel_id, start, items)?;
    let cursor = items
        .iter()
        .map(|item| item.finish)
        .max()
        .unwrap_or(start)
        .max(start);
    if cursor < finish {
        let gap = Gap {
            start: cursor,
            finish,
        };
        items.push(protocol::PlayoutItem {
            id: gap.id(),
            start: gap.start,
            finish: gap.finish,
            source: Some(relay.fallback_source(
                channel_id,
                timestamp_ticks(gap.start)?,
                timestamp_ticks(gap.finish)?,
            )?),
            tracks: None,
            watermark: None,
            graphics: Vec::new(),
        });
        gaps.push(gap);
    }
    Ok((items, gaps))
}

impl NextHost {
    /// Resolve a gap only for its admitted session and current persisted bounds.
    /// Authentication is enforced by the HTTP transport before this call.
    /// # Errors
    /// Refuses changed gaps, expired sessions, unavailable media and preparation failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "Fallback resolution keeps the admitted session and persisted gap identity explicit."
    )]
    pub async fn resolve_fallback(
        &self,
        channel_id: i64,
        start: i64,
        finish: i64,
        number: &str,
        instance: Uuid,
        dynamic_id: &str,
        now: DateTime<Utc>,
        until: DateTime<Utc>,
    ) -> Result<protocol::PlayoutItem> {
        let gap = Gap {
            start: from_timestamp_ticks(start)?,
            finish: from_timestamp_ticks(finish)?,
        };
        if gap.id() != dynamic_id || now < gap.start || now >= gap.finish || until != gap.finish {
            return Err(unavailable());
        }
        let deadline = Instant::now() + std::time::Duration::from_secs(30);
        let (request, state) = timeout_at(
            deadline,
            self.admitted_gap(channel_id, number, instance, gap),
        )
        .await
        .map_err(|_| unavailable())??;
        timeout_at(
            deadline,
            Box::pin(async {
                let mut state = state.lock().await;
                let preview = self.preview_session(instance).await;
                let channel = if let Some(preview) = &preview {
                    preview.channel.clone()
                } else {
                    let channel = make_repositories(self.pool.clone())
                        .channel
                        .get_with_profile(channel_id)
                        .await?;
                    if channel.streaming_engine != StreamingEngine::Next {
                        return Err(unavailable());
                    }
                    channel
                };
                let locked = self.validate_session_gap(&channel, gap, instance).await?;
                let Some(candidates) =
                    fallback_playback::load_candidates(&self.pool, &channel, now, gap.finish)
                        .await?
                else {
                    drop(locked);
                    let image = background_image().await;
                    // File lookup must not outlive publication revocation while SQL stays unchanged.
                    self.admitted_gap(channel_id, number, instance, gap).await?;
                    let _locked = self.validate_session_gap(&channel, gap, instance).await?;
                    if !self.dynamic_contexts.lock().await.contains_key(&instance) {
                        return Err(unavailable());
                    }
                    *state = None;
                    return background_item(gap, now, &image);
                };
                if let Some(current) = state.as_ref().filter(|current| {
                    current.gap == gap && now >= current.item.start && now < current.item.finish
                }) {
                    if !candidate_matches(&candidates, &current.item) {
                        return Err(unavailable());
                    }
                    drop(locked);
                    let resolved = Box::pin(self.resolve_fallback_occurrence(
                        &channel, current, &request, instance, now, deadline,
                    ))
                    .await?;
                    return Ok(resolved);
                }
                let seed = usize::try_from(ersatzrs_core::scheduling::next_playout_seed())
                    .map_err(|_| unavailable())?;
                let item = candidates
                    .materialize(seed % candidates.items.len())
                    .ok_or_else(unavailable)?;
                let projected = self
                    .project_fallback(
                        &channel,
                        &item,
                        &request,
                        selection::AudioDirective::Select,
                        gap,
                        instance,
                    )
                    .await?;
                let audio = selected_audio(&projected.snapshot.projection.item)?;
                let descriptor = projected.snapshot.identity.descriptor.clone();
                let remote = projected.remote;
                drop(locked);
                let concrete = Box::pin(self.prepare_fallback(
                    projected, &channel, &item, &request, gap, instance, audio, now, deadline,
                ))
                .await?;
                *state = Some(Occurrence {
                    gap,
                    item,
                    audio,
                    descriptor,
                    concrete: (!remote).then(|| concrete.clone()),
                });
                Ok(concrete)
            }),
        )
        .await
        .map_err(|_| unavailable())?
    }

    // A reader can observe a rename before its gap registry is updated. Wait
    // for that same publication owner, including private SQL commit/rollback,
    // without holding a context/gap lock or extending the callback's budget.
    async fn admitted_gap(
        &self,
        channel_id: i64,
        number: &str,
        instance: Uuid,
        gap: Gap,
    ) -> Result<FallbackContext> {
        let _admission = if self.preview_session(instance).await.is_none() {
            self.callback_admission(channel_id).await
        } else {
            None
        };
        // Recheck the active instance after any wait: Stop/revocation wins.
        let (request, state, published) = self
            .dynamic_contexts
            .lock()
            .await
            .get(&instance)
            .filter(|context| {
                context.request.channel_id == channel_id && context.request.number == number
            })
            .map(|context| {
                (
                    context.request.clone(),
                    context.fallback.clone(),
                    context.gaps.clone(),
                )
            })
            .ok_or_else(unavailable)?;
        if !published.lock().await.contains(&gap) {
            return Err(unavailable());
        }
        Ok((request, state))
    }

    async fn resolve_fallback_occurrence(
        &self,
        channel: &Channel,
        current: &Occurrence,
        request: &super::host::NextStart,
        instance: Uuid,
        now: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<protocol::PlayoutItem> {
        let projected = self
            .project_fallback(
                channel,
                &current.item,
                request,
                selection::AudioDirective::Published(current.audio),
                current.gap,
                instance,
            )
            .await?;
        if projected.snapshot.identity.descriptor != current.descriptor
            || !self.dynamic_contexts.lock().await.contains_key(&instance)
        {
            return Err(unavailable());
        }
        if let Some(concrete) = &current.concrete {
            if !self
                .fallback_unchanged(
                    channel,
                    &current.item,
                    request,
                    current.gap,
                    instance,
                    current.audio,
                    &current.descriptor,
                )
                .await
            {
                return Err(unavailable());
            }
            let mut resolved =
                dynamic_item::resolve_at(concrete, now).map_err(|_| unavailable())?;
            if let Some(canvas) = &projected.snapshot.projection.canvas {
                resolved.graphics = vec![canvas.publish(&self.media, Some(instance), now)?];
            }
            return Ok(resolved);
        }
        Box::pin(self.prepare_fallback(
            projected,
            channel,
            &current.item,
            request,
            current.gap,
            instance,
            current.audio,
            now,
            deadline,
        ))
        .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Fallback preparation carries the selected item, session, and deadline."
    )]
    async fn prepare_fallback(
        &self,
        projected: Projection,
        channel: &Channel,
        item: &PlayoutItem,
        request: &super::host::NextStart,
        gap: Gap,
        instance: Uuid,
        audio: Option<usize>,
        now: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<protocol::PlayoutItem> {
        let mut snapshot = Box::pin(super::remote_projection::materialize_prepared(
            &self.pool,
            &self.locker,
            projected.snapshot,
            audio,
            &crate::file_system_layout::addon_processed_media_folder(),
        ))
        .await?;
        super::live_subtitles::prepare(&self.burn_cache, &mut snapshot, now, deadline).await?;
        if !Box::pin(self.fallback_preparation_unchanged(
            channel,
            item,
            request,
            gap,
            instance,
            audio,
            &snapshot.identity,
        ))
        .await
        {
            return Err(unavailable());
        }
        snapshot
            .projection
            .publish_graphics(&self.media, Some(instance), now)?;
        if let Some(context) = snapshot.retained_remote.take() {
            return Box::pin(
                self.resolve_retained(snapshot, context, request, instance, audio, now, deadline),
            )
            .await;
        }
        if let Some(context) = snapshot.producer_remote.take() {
            if super::remote_text::selected(&snapshot.projection) {
                return Box::pin(self.resolve_remote_text(
                    snapshot, context, request, instance, audio, now, deadline,
                ))
                .await;
            }
            return Box::pin(self.resolve_producer(
                snapshot, context, request, instance, audio, now, deadline, false,
            ))
            .await;
        }
        Box::pin(self.prepare_fallback_tracks(
            &mut snapshot.projection,
            &snapshot.identity,
            projected.credits,
            channel,
            item,
            request,
            gap,
            instance,
            audio,
            deadline,
        ))
        .await?;
        if !Box::pin(self.fallback_preparation_unchanged(
            channel,
            item,
            request,
            gap,
            instance,
            audio,
            &snapshot.identity,
        ))
        .await
        {
            return Err(unavailable());
        }
        dynamic_item::resolve_at(&snapshot.projection.item, now).map_err(|_| unavailable())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Track preparation keeps media identity and selected tracks explicit."
    )]
    async fn prepare_fallback_tracks(
        &self,
        projected: &mut selection::DeferredProjection,
        identity: &dynamic_projection::Identity,
        credits: Option<String>,
        channel: &Channel,
        item: &PlayoutItem,
        request: &super::host::NextStart,
        gap: Gap,
        instance: Uuid,
        audio: Option<usize>,
        deadline: Instant,
    ) -> Result<()> {
        if let Some(content) = credits {
            let key = dynamic_projection::digest(&serde_json::json!({"credits": content}))?;
            let path = self
                .burn_cache
                .prepare_text(
                    &key,
                    "ass",
                    &content,
                    item.finish.max(Utc::now()),
                    deadline,
                    || async {
                        Box::pin(self.fallback_preparation_unchanged(
                            channel, item, request, gap, instance, audio, identity,
                        ))
                        .await
                    },
                )
                .await
                .map_err(|_| unavailable())?;
            projected
                .item
                .tracks
                .as_mut()
                .ok_or_else(unavailable)?
                .subtitle = Some(protocol::Track {
                source: Some(protocol::Source::Local {
                    path: path.to_str().ok_or_else(unavailable)?.to_owned(),
                    in_point_ms: Some(
                        u64::try_from(item.in_point.num_milliseconds())
                            .map_err(|_| unavailable())?,
                    ),
                    out_point_ms: Some(
                        u64::try_from(item.out_point.num_milliseconds())
                            .map_err(|_| unavailable())?,
                    ),

                    probe_hint: None,
                }),
                stream_index: Some(0),
            });
        }
        if let Some(pending) = projected.pending_burn.as_ref() {
            let validate = || async {
                Box::pin(self.fallback_preparation_unchanged(
                    channel, item, request, gap, instance, audio, identity,
                ))
                .await
            };
            let preparation_deadline = deadline - std::time::Duration::from_secs(6);
            let path = if pending.subtitle.subtitle_kind == crate::metadata::subtitle_kind::SIDECAR
            {
                self.burn_cache
                    .prepare_provider(
                        &self.pool,
                        (&identity.cache_key, pending.subtitle.id),
                        item.finish.max(Utc::now()),
                        preparation_deadline,
                        validate,
                    )
                    .await
            } else {
                self.burn_cache
                    .prepare(
                        &identity.cache_key,
                        &pending.source,
                        u32::try_from(pending.subtitle.stream_index).map_err(|_| unavailable())?,
                        pending.subtitle.codec.as_deref().unwrap_or("subrip"),
                        &request.ffmpeg,
                        item.finish.max(Utc::now()),
                        preparation_deadline,
                        validate,
                    )
                    .await
            }
            .map_err(|_| unavailable())?;
            projected.item =
                super::dynamic_host::install_prepared_track(projected.item.clone(), &path)?;
        }
        Ok(())
    }

    async fn validate_session_gap(
        &self,
        channel: &Channel,
        gap: Gap,
        instance: Uuid,
    ) -> Result<schedule::LockedSchedule> {
        if let Some(preview) = self.preview_session(instance).await {
            let window = preview.window.ok_or_else(unavailable)?;
            if gap.start < window.start || gap.finish > window.finish {
                return Err(unavailable());
            }
            validate_preview_gap(&self.pool, &self.locker, channel, gap).await
        } else {
            validate_gap(&self.pool, &self.locker, channel, gap).await
        }
    }

    async fn project_fallback(
        &self,
        channel: &Channel,
        item: &PlayoutItem,
        request: &super::host::NextStart,
        audio: selection::AudioDirective,
        gap: Gap,
        instance: Uuid,
    ) -> Result<Projection> {
        let media = schedule::bind_media(&self.pool, item.clone()).await?;
        let preview = self.preview_session(instance).await;
        let profile = if let Some(preview) = &preview {
            preview.profile.clone()
        } else {
            playback::load_channel_playback_profile(&self.pool, channel.id)
                .await?
                .ok_or_else(unavailable)?
        };
        let origin = if let Some(preview) = &preview {
            super::remote_projection::Origin::Troubleshooting(preview.fallback(media.clone(), gap)?)
        } else {
            super::remote_projection::Origin::Fallback(gap)
        };
        if media.remote_stream_id.is_some() {
            return Ok(Projection {
                snapshot: super::remote_projection::project_publishable_for_origin(
                    &self.pool,
                    channel,
                    &media,
                    &profile.resolution,
                    audio,
                    origin,
                )
                .await?,
                credits: None,
                remote: true,
            });
        }
        let source =
            source::resolve_published(&self.pool, &media, &request.replacements, Some(&self.media))
                .await?;
        let (watermarks, graphics) =
            super::graphics::select_fallback(&self.pool, channel, item, &profile).await?;
        let mut projected = selection::project_deferred_item_with_audio(
            &self.pool,
            channel,
            item,
            media.media_version_id,
            source,
            &profile.resolution,
            audio,
        )
        .await?;
        let credits = self
            .project_fallback_credits(channel, item, &profile, &mut projected)
            .await?;
        projected.canvas = super::graphics::project(
            &self.pool,
            channel,
            &media,
            &profile,
            &mut projected.item,
            &watermarks,
            &graphics,
        )
        .await?;
        let mut identity =
            dynamic_projection::fingerprint(&self.pool, &media, &projected, channel).await?;
        if let Some(content) = &credits {
            identity.descriptor = dynamic_projection::digest(
                &serde_json::json!({"projection": identity.descriptor, "credits": content}),
            )?;
        }
        Ok(Projection {
            snapshot: dynamic_projection::Snapshot {
                projection: projected,
                identity,
                prepared_remote: None,
                producer_remote: None,
                retained_remote: None,
            },
            credits,
            remote: false,
        })
    }

    async fn project_fallback_credits(
        &self,
        channel: &Channel,
        item: &PlayoutItem,
        profile: &playback::PlaybackProfile,
        projected: &mut selection::DeferredProjection,
    ) -> Result<Option<String>> {
        let credits = if item.subtitle_mode.unwrap_or(channel.subtitle_mode)
            != ersatzrs_domain::ChannelSubtitleMode::None
            && item.pinned_stream_selection.is_none()
            && !(channel.stream_selector_mode == ersatzrs_domain::ChannelStreamSelectorMode::Custom
                && projected.selected_subtitle.is_some())
        {
            crate::music_video_credits::render_music_video_credits_subtitle(
                &self.pool,
                item.media_item_id,
                channel,
                &profile.resolution,
                item.in_point.num_seconds(),
            )
            .await?
        } else {
            None
        };
        if credits.is_some() {
            projected.pending_burn = None;
            projected.selected_subtitle = None;
            projected
                .item
                .tracks
                .as_mut()
                .ok_or_else(unavailable)?
                .subtitle = Some(protocol::Track {
                source: None,
                stream_index: Some(0),
            });
        }
        Ok(credits)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Fallback reuse compares the full item, session, and gap identity."
    )]
    async fn fallback_preparation_unchanged(
        &self,
        channel: &Channel,
        item: &PlayoutItem,
        request: &super::host::NextStart,
        gap: Gap,
        instance: Uuid,
        audio: Option<usize>,
        identity: &dynamic_projection::Identity,
    ) -> bool {
        if !self
            .fallback_unchanged(
                channel,
                item,
                request,
                gap,
                instance,
                audio,
                &identity.descriptor,
            )
            .await
        {
            return false;
        }
        let Ok(projected) = self
            .project_fallback(
                channel,
                item,
                request,
                selection::AudioDirective::Published(audio),
                gap,
                instance,
            )
            .await
        else {
            return false;
        };
        let Ok(current) = Box::pin(super::remote_projection::materialize_prepared(
            &self.pool,
            &self.locker,
            projected.snapshot,
            audio,
            &crate::file_system_layout::addon_processed_media_folder(),
        ))
        .await
        else {
            return false;
        };
        current.identity.descriptor == identity.descriptor
            && current.identity.cache_key == identity.cache_key
            && self.dynamic_contexts.lock().await.contains_key(&instance)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Fallback reuse compares the full item, session, and gap identity."
    )]
    async fn fallback_unchanged(
        &self,
        channel: &Channel,
        item: &PlayoutItem,
        request: &super::host::NextStart,
        gap: Gap,
        instance: Uuid,
        audio: Option<usize>,
        descriptor: &str,
    ) -> bool {
        let current = if let Some(preview) = self.preview_session(instance).await {
            preview.channel.clone()
        } else {
            let Ok(current) = make_repositories(self.pool.clone())
                .channel
                .get_with_profile(channel.id)
                .await
            else {
                return false;
            };
            current
        };
        let Ok(_locked) = self.validate_session_gap(&current, gap, instance).await else {
            return false;
        };
        let Ok(Some(candidates)) =
            fallback_playback::load_candidates(&self.pool, &current, item.start, gap.finish).await
        else {
            return false;
        };
        candidate_matches(&candidates, item)
            && self
                .project_fallback(
                    &current,
                    item,
                    request,
                    selection::AudioDirective::Published(audio),
                    gap,
                    instance,
                )
                .await
                .is_ok_and(|projected| projected.snapshot.identity.descriptor == descriptor)
            && self.dynamic_contexts.lock().await.contains_key(&instance)
    }
}

pub(super) async fn validate_preview_gap(
    pool: &crate::db::DbPool,
    locker: &ersatzrs_core::locking::EntityLocker,
    channel: &Channel,
    gap: Gap,
) -> Result<schedule::LockedSchedule> {
    let snapshot = schedule::read_locked(pool, locker, channel, gap.start, gap.finish)
        .await?
        .ok_or_else(unavailable)?;
    if snapshot
        .items
        .iter()
        .any(|media| media.item.start < gap.finish && media.item.finish > gap.start)
    {
        return Err(unavailable());
    }
    Ok(snapshot)
}

async fn validate_gap(
    pool: &crate::db::DbPool,
    locker: &ersatzrs_core::locking::EntityLocker,
    channel: &Channel,
    gap: Gap,
) -> Result<schedule::LockedSchedule> {
    let start = gap
        .start
        .checked_sub_signed(Duration::microseconds(1))
        .ok_or_else(unavailable)?;
    let finish = gap
        .finish
        .checked_add_signed(Duration::microseconds(1))
        .ok_or_else(unavailable)?;
    let snapshot = schedule::read_locked(pool, locker, channel, start, finish)
        .await?
        .ok_or_else(unavailable)?;
    let after = snapshot
        .items
        .iter()
        .any(|media| media.item.start == gap.finish);
    if !after
        || snapshot
            .items
            .iter()
            .any(|media| media.item.start < gap.finish && media.item.finish > gap.start)
    {
        return Err(unavailable());
    }
    Ok(snapshot)
}

pub(super) async fn remote_snapshot(
    pool: &crate::db::DbPool,
    locker: &ersatzrs_core::locking::EntityLocker,
    channel_id: i64,
    item: &PlayoutItem,
    gap: Gap,
    audio: Option<usize>,
) -> Result<super::remote_projection::Snapshot> {
    let channel = make_repositories(pool.clone())
        .channel
        .get_with_profile(channel_id)
        .await?;
    if channel.streaming_engine != StreamingEngine::Next {
        return Err(unavailable());
    }
    let _locked = validate_gap(pool, locker, &channel, gap).await?;
    let candidates = fallback_playback::load_candidates(pool, &channel, item.start, gap.finish)
        .await?
        .ok_or_else(unavailable)?;
    if !candidate_matches(&candidates, item) {
        return Err(unavailable());
    }
    let media = schedule::bind_media(pool, item.clone()).await?;
    let profile = playback::load_channel_playback_profile(pool, channel_id)
        .await?
        .ok_or_else(unavailable)?;
    super::remote_projection::project_for_origin(
        pool,
        &channel,
        &media,
        &profile.resolution,
        selection::AudioDirective::Published(audio),
        super::remote_projection::Origin::Fallback(gap),
    )
    .await
}

fn selected_audio(item: &protocol::PlayoutItem) -> Result<Option<usize>> {
    item.tracks
        .as_ref()
        .and_then(|tracks| tracks.audio.as_ref())
        .filter(|track| !matches!(track.source, Some(protocol::Source::Lavfi { .. })))
        .and_then(|audio| audio.stream_index)
        .map(usize::try_from)
        .transpose()
        .map_err(|_| unavailable())
}

pub(super) fn candidate_matches(
    candidates: &fallback_playback::FallbackCandidates,
    item: &PlayoutItem,
) -> bool {
    (0..candidates.items.len())
        .any(|index| candidates.materialize_at(index, item.start).as_ref() == Some(item))
}

fn unavailable() -> RepositoryError {
    RepositoryError::unavailable(
        "Next fallback",
        "session, gap or selected media is unavailable",
    )
}

#[cfg(test)]
#[path = "fallback_tests.rs"]
pub(super) mod tests;
