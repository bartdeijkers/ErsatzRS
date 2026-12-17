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
    load_observed_teletext_output, observe_selected_teletext_output_with_guide,
    SelectedTeletextOutputCandidate,
};
use crate::host::{
    state::AppState,
    teletext_runtime_policy::{
        parse_native_teletext_runtime_policy, NativeTeletextRuntimePolicy,
        NATIVE_TELETEXT_RUNTIME_POLICY_SETTING,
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
    // Only a freshly authorized replacement can take over. A timed-out
    // renderer may still own the old mux. Never wait for it.
    fn continue_counter(mux: &mut HlsTeletext, previous: Option<Self>) -> Option<()> {
        if let Some(previous) = previous {
            if let Ok(owned) = Arc::try_unwrap(previous.mux) {
                mux.continue_from(owned.into_inner().ok()?);
            }
        }
        Some(())
    }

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
async fn load_across_promotion<S, T, L, P>(
    deadline: Instant,
    initial: S,
    mut load: impl FnMut(S) -> L,
    promoted: P,
) -> Option<T>
where
    L: std::future::Future<Output = Option<T>>,
    P: std::future::Future<Output = Option<S>>,
{
    let candidate = load(initial).await;
    if candidate.is_some() || Instant::now() >= deadline {
        return candidate;
    }
    let next = promoted.await?;
    if Instant::now() >= deadline {
        return None;
    }
    tracing::debug!("rechecking HLS teletext after guide promotion");
    load(next).await
}

async fn recover_selection(
    state: &AppState,
    channel_id: i64,
    policy: &NativeTeletextRuntimePolicy,
    cadence: Option<Duration>,
    deadline: Instant,
) -> Option<Arc<SelectedTeletextOutputCandidate>> {
    let maximum = policy.design.max_serialized_bytes;
    let guide = super::stream::ordinary_teletext::guide_runtime(state, policy);
    // The very first segment has no cached projection. Anchor the
    // handoff to the actual selection being recovered on every miss.
    let observe = || {
        observe_selected_teletext_output_with_guide(
            &state.application,
            channel_id,
            guide.as_ref(),
            maximum,
        )
    };
    let initial = observe().await.ok()?;
    let observed = initial
        .guide_refresh
        .as_ref()
        .filter(|m| !m.revoked)
        .map(|m| (m.seed.clone(), m.revision, m.refreshing));
    let promoted = async {
        let (seed, revision, refreshing) = observed?;
        let next = observe().await.ok()?;
        let metadata = next.guide_refresh.as_ref()?;
        let changed = metadata.revision > revision
            || (metadata.revision == revision && metadata.refreshing != refreshing);
        (changed && metadata.seed == seed && !metadata.revoked).then_some(next)
    };
    let load = |selection| async {
        Box::pin(load_observed_teletext_output(
            &state.application,
            channel_id,
            policy.design,
            policy.encoding.clone(),
            deadline.into_std(),
            guide.as_ref().zip(cadence),
            selection,
        ))
        .await
        .ok()
        .flatten()
    };
    load_across_promotion(deadline, initial, load, promoted).await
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
            let recovery = recover_selection(state, channel.id, &policy, cadence, deadline);
            let candidate = timeout_at(deadline, recovery).await.ok()??;
            let mut mux = HlsTeletext::new(
                Arc::clone(candidate.service()?),
                policy.source.limits().elementary_pid,
            )?;
            Projection::continue_counter(&mut mux, current.take())?;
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
    async fn first_segment_recovers_the_observed_successor_without_a_cached_projection() {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut attempts = 0;
        let result = load_across_promotion(
            deadline,
            41,
            |revision| {
                attempts += 1;
                std::future::ready((revision == 42).then_some(revision))
            },
            std::future::ready(Some(42)),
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
                (),
                |()| {
                    attempts += 1;
                    std::future::ready(None::<u8>)
                },
                std::future::ready(promoted.then_some(())),
            )
            .await;
            assert_eq!(result, None);
            assert_eq!(attempts, expected);
        }
    }
}
