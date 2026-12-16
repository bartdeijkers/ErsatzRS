//! Final viewer HLS only. Do not write authored pages into the producer's
//! working directory, previews, the copy wrapper input or a later session.
use ersatzrs_core::{hls::HlsSessionHandle, repositories::ChannelRepository};
use ersatzrs_ffmpeg::teletext::HlsTeletext;
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    sync::Mutex,
    time::{timeout_at, Instant},
};

use super::teletext_selected_output::{
    load_selected_teletext_output_candidate_with_guide, SelectedTeletextOutputCandidate,
};
use crate::host::{
    state::AppState,
    teletext_runtime_policy::{
        parse_native_teletext_runtime_policy, NATIVE_TELETEXT_RUNTIME_POLICY_SETTING,
    },
};

#[derive(Default, Clone)]
pub(crate) struct HlsTeletextSessions(Arc<Mutex<HashMap<String, Session>>>);

struct Session {
    owner: Weak<dyn HlsSessionHandle>,
    current: Arc<Mutex<Option<Projection>>>,
}

struct Projection {
    policy: String,
    candidate: Arc<SelectedTeletextOutputCandidate>,
    mux: Arc<std::sync::Mutex<HlsTeletext>>,
}

impl Projection {
    async fn render(
        &self,
        state: &AppState,
        number: &str,
        producer: &Arc<dyn HlsSessionHandle>,
        bytes: axum::body::Bytes,
        deadline: Instant,
    ) -> Option<Vec<u8>> {
        let mux = Arc::clone(&self.mux);
        let output = tokio::task::spawn_blocking(move || mux.lock().ok()?.render(&bytes))
            .await
            .ok()??;
        if Instant::now() >= deadline
            || self
                .candidate
                .next_transition()
                .is_some_and(|t| Instant::now() >= t)
            || !state
                .hls_sessions
                .try_get(number)
                .await
                .is_some_and(|owner| Arc::ptr_eq(&owner, producer))
        {
            return None;
        }
        Some(output)
    }

    async fn authorized(
        &mut self,
        state: &AppState,
        maximum: usize,
        deadline: Instant,
        cadence: Duration,
    ) -> bool {
        let app = &state.application;
        if self
            .candidate
            .confirm_cached(app, maximum, deadline.into_std(), cadence)
            .await
        {
            return true;
        }
        let Some(previous) = self.candidate.guide_refresh_confirmation() else {
            return false;
        };
        if self.candidate.static_only() || Instant::now() >= deadline {
            return false;
        }
        // While a refresh is running, the same sealed pages may still be
        // authorized as last-good. This checks the exact seed, runtime,
        // selection and expiry without rebuilding the carousel.
        let Ok(Some(metadata)) = app
            .observe_current_guide_refresh(self.candidate.channel_id(), previous.seed.role, maximum)
            .await
        else {
            return false;
        };
        if !metadata.refreshing {
            return false;
        }
        let Some(confirmed) = self
            .candidate
            .reauthorize_guide_cached(&metadata, app, maximum, deadline.into_std(), cadence)
            .await
        else {
            return false;
        };
        self.candidate = confirmed;
        true
    }
}

// A refresh can commit between snapshot recovery and final authorization.
// Never extend the viewer deadline or reuse an unconfirmed service.
async fn load_across_promotion<T, L, P>(
    deadline: Instant,
    mut load: impl FnMut() -> L,
    promoted: P,
) -> Option<T>
where
    L: std::future::Future<Output = Option<T>>,
    P: std::future::Future<Output = bool>,
{
    let candidate = load().await;
    if candidate.is_some()
        || Instant::now() >= deadline
        || !promoted.await
        || Instant::now() >= deadline
    {
        return candidate;
    }
    tracing::debug!("rechecking HLS teletext after guide promotion");
    load().await
}

impl HlsTeletextSessions {
    async fn session(
        &self,
        number: &str,
        producer: &Arc<dyn HlsSessionHandle>,
    ) -> Arc<Mutex<Option<Projection>>> {
        let mut sessions = self.0.lock().await;
        sessions.retain(|_, session| session.owner.strong_count() != 0);
        let owner = Arc::downgrade(producer);
        let slot = sessions
            .entry(number.to_owned())
            .or_insert_with(|| Session {
                owner: owner.clone(),
                current: Arc::default(),
            });
        if !owner.ptr_eq(&slot.owner) {
            slot.owner = owner;
            slot.current = Arc::default();
        }
        Arc::clone(&slot.current)
    }

    async fn project(
        &self,
        state: &AppState,
        number: &str,
        producer: &Arc<dyn HlsSessionHandle>,
        bytes: axum::body::Bytes,
        deadline: Instant,
    ) -> Option<Vec<u8>> {
        let raw = state
            .application
            .get_optional_setting(NATIVE_TELETEXT_RUNTIME_POLICY_SETTING)
            .await
            .ok()??;
        let policy = parse_native_teletext_runtime_policy(&raw).ok()?;
        let channel = state
            .repositories
            .channel
            .get_by_number(number)
            .await
            .ok()?;
        if !channel.is_enabled {
            return None;
        }
        let deadline = deadline.min(Instant::now() + policy.recovery_timeout);
        let slot = self.session(number, producer).await;
        let mut current = slot.lock().await;
        let maximum = policy.design.max_serialized_bytes;
        let cadence = policy
            .live_updates
            .map(super::teletext_live_output::TeletextAcceptedUpdatePolicy::poll_interval);
        let valid = if let Some(active) = current.as_mut() {
            active.policy == raw
                && active.candidate.channel_id() == channel.id
                && active
                    .candidate
                    .next_transition()
                    .is_none_or(|t| Instant::now() < t)
                && active
                    .authorized(
                        state,
                        maximum,
                        deadline,
                        cadence.unwrap_or(Duration::from_secs(1)),
                    )
                    .await
        } else {
            false
        };
        if !valid {
            let guide = super::stream::ordinary_teletext::guide_runtime(state, &policy);
            let previous = current
                .as_ref()
                .filter(|active| {
                    active.policy == raw && active.candidate.channel_id() == channel.id
                })
                .and_then(|active| active.candidate.guide_refresh_confirmation());
            let load = || async {
                load_selected_teletext_output_candidate_with_guide(
                    &state.application,
                    channel.id,
                    policy.design,
                    policy.encoding.clone(),
                    deadline.into_std(),
                    guide.as_ref().zip(cadence),
                )
                .await
                .ok()
                .flatten()
            };
            let promoted = async {
                let Some(previous) = previous else {
                    return false;
                };
                let current = state
                    .application
                    .observe_current_guide_refresh(channel.id, previous.seed.role, maximum)
                    .await;
                matches!(current, Ok(Some(next)) if !next.revoked
                    && next.seed == previous.seed
                    && next.revision > previous.current_revision)
            };
            let candidate = load_across_promotion(deadline, load, promoted).await?;
            let mut mux = HlsTeletext::new(
                Arc::clone(candidate.service()?),
                policy.source.limits().elementary_pid,
            )?;
            // Only a freshly authorized replacement can take over. A
            // timed-out renderer may still own the old mux. Never wait for it.
            if let Some(previous) = current.take() {
                if let Ok(owned) = Arc::try_unwrap(previous.mux) {
                    mux.continue_from(owned.into_inner().ok()?);
                }
            }
            *current = Some(Projection {
                policy: raw,
                candidate,
                mux: Arc::new(std::sync::Mutex::new(mux)),
            });
        }
        current
            .as_ref()?
            .render(state, number, producer, bytes, deadline)
            .await
    }

    pub(super) async fn serve(
        &self,
        state: &AppState,
        number: &str,
        producer: &Arc<dyn HlsSessionHandle>,
        input: axum::body::Bytes,
    ) -> axum::body::Bytes {
        let deadline = Instant::now() + Duration::from_secs(5);
        timeout_at(
            deadline,
            self.project(state, number, producer, input.clone(), deadline),
        )
        .await
        .ok()
        .flatten()
        .map_or(input, Into::into)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn promotion_during_recovery_allows_one_new_authorization() {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut attempts = 0;
        let result = load_across_promotion(
            deadline,
            || {
                attempts += 1;
                std::future::ready((attempts == 2).then_some(42))
            },
            std::future::ready(true),
        )
        .await;
        assert_eq!(result, Some(42));
        assert_eq!(attempts, 2);
    }

    #[tokio::test]
    async fn unavailable_output_stays_bounded() {
        for (promoted, expired, expected) in [(false, false, 1), (true, true, 1), (true, false, 2)]
        {
            let deadline = Instant::now() + Duration::from_secs(if expired { 0 } else { 5 });
            let mut attempts = 0;
            let result = load_across_promotion(
                deadline,
                || {
                    attempts += 1;
                    std::future::ready(None::<u8>)
                },
                std::future::ready(promoted),
            )
            .await;
            assert_eq!(result, None);
            assert_eq!(attempts, expected);
        }
    }
}
