//! Final viewer HLS only. Do not write authored pages into the producer's
//! working directory, previews, the copy wrapper input or a later session.
use ersatzrs_core::{hls::HlsSessionHandle, repositories::ChannelRepository};
use ersatzrs_ffmpeg::teletext::HlsTeletext;
use std::{
    collections::{hash_map::Entry, HashMap},
    sync::{Arc, Weak},
    time::Duration,
};
use tokio::{
    sync::{Mutex, OwnedMutexGuard},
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

const SEGMENT_TIMEOUT: Duration = Duration::from_secs(5);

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

async fn load_policy(state: &AppState) -> Option<(String, NativeTeletextRuntimePolicy)> {
    let raw = state
        .application
        .get_optional_setting(NATIVE_TELETEXT_RUNTIME_POLICY_SETTING)
        .await
        .ok()??;
    let policy = parse_native_teletext_runtime_policy(&raw).ok()?;
    Some((raw, policy))
}

impl Projection {
    async fn recover(
        state: &AppState,
        channel_id: i64,
        policy: &NativeTeletextRuntimePolicy,
        raw: String,
        deadline: Instant,
        current: &mut Option<Self>,
    ) -> Option<()> {
        let recovery = recover_selection(state, channel_id, policy, deadline);
        let candidate = timeout_at(deadline, recovery).await.ok()??;
        let mut mux = HlsTeletext::new(
            Arc::clone(candidate.service()?),
            policy.source.limits().elementary_pid,
        )?;
        Self::continue_counter(&mut mux, current.take())?;
        *current = Some(Self {
            policy: raw,
            candidate,
            mux: Arc::new(std::sync::Mutex::new(mux)),
        });
        Some(())
    }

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
    deadline: Instant,
) -> Option<Arc<SelectedTeletextOutputCandidate>> {
    let cadence = policy
        .live_updates
        .map(super::teletext_live_output::TeletextAcceptedUpdatePolicy::poll_interval);
    let maximum = policy.design.max_serialized_bytes;
    let guide = super::stream::ordinary_teletext::guide_runtime(state, policy);
    // Anchor the handoff to the actual selection being recovered on every miss.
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
    // Only the worker that won native master admission may reserve a cold slot.
    // Never queue behind a viewer, displace a newer owner or keep a worker alive.
    fn reserve_prewarm(
        &self,
        producer: &Arc<dyn HlsSessionHandle>,
    ) -> Option<OwnedMutexGuard<Option<Projection>>> {
        let mut sessions = self.0.try_lock().ok()?;
        sessions.retain(|_, session| session.owner.strong_count() != 0);
        let Entry::Vacant(slot) = sessions.entry(producer.channel_number().to_owned()) else {
            return None;
        };
        let session = slot.insert(Session {
            owner: Arc::downgrade(producer),
            current: Arc::default(),
        });
        Arc::clone(&session.current).try_lock_owned().ok()
    }

    // Prepare only the selected service, leaving all bytes and counters untouched.
    // A racing first viewer shares this one bounded recovery. It must still check
    // the current policy, channel, expiry and authorization before rendering.
    pub(super) fn prewarm(
        &self,
        state: AppState,
        producer: &Arc<dyn HlsSessionHandle>,
        channel_id: i64,
        deadline: Instant,
    ) {
        let Some(mut slot) = self.reserve_prewarm(producer) else {
            return;
        };
        let number = producer.channel_number().to_owned();
        let owner = Arc::downgrade(producer);
        let deadline = deadline.min(Instant::now() + SEGMENT_TIMEOUT);
        let _task = tokio::spawn(async move {
            let prepare = async {
                if owner.strong_count() == 0 || Instant::now() >= deadline {
                    return None;
                }
                let (raw, policy) = load_policy(&state).await?;
                let deadline = deadline.min(Instant::now() + policy.recovery_timeout);
                let mut prepared = None;
                Projection::recover(&state, channel_id, &policy, raw, deadline, &mut prepared)
                    .await?;
                let current = state.hls_sessions.try_get(&number).await?;
                if Instant::now() < deadline && owner.ptr_eq(&Arc::downgrade(&current)) {
                    *slot = prepared;
                }
                Some(())
            };
            let _ = timeout_at(deadline, prepare).await;
        });
    }

    // The genuine stored-service regression uses a Unix-only shell add-on fixture.
    #[cfg(all(test, unix))]
    pub(super) async fn assert_warmed(&self, producer: &Arc<dyn HlsSessionHandle>) {
        let slot = self.session(producer.channel_number(), producer).await;
        assert!(
            slot.lock().await.is_some(),
            "a cold fallback must not mask failed prewarming"
        );
    }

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
        // A concurrent prewarm may need the slot until its deadline. Read
        // policy and channel afterwards so revocation during that wait wins.
        let slot = self.session(number, producer).await;
        let mut current = slot.lock().await;
        let (raw, policy) = load_policy(state).await?;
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
            Projection::recover(state, channel.id, &policy, raw, deadline, &mut current).await?;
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
        let deadline = Instant::now() + SEGMENT_TIMEOUT;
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

    fn producer() -> Arc<dyn HlsSessionHandle> {
        ersatzrs_infra::hls_worker::HlsSessionWorker::new(
            "1".into(),
            1,
            std::path::PathBuf::new(),
            ersatzrs_ffmpeg::OutputFormat::Hls,
            Vec::new(),
            Arc::new(tokio::sync::RwLock::new(
                ersatzrs_ffmpeg::FfmpegRuntimeReport::for_tests(),
            )),
        )
    }

    #[tokio::test]
    async fn prewarm_is_single_use_and_cannot_replace_or_retain_another_producer() {
        let sessions = HlsTeletextSessions::default();
        let first = producer();
        let guard = sessions.0.lock().await;
        assert!(sessions.reserve_prewarm(&first).is_none());
        drop(guard);

        let warm = sessions.reserve_prewarm(&first).unwrap();
        let slot = sessions.session("1", &first).await;
        assert!(slot.try_lock().is_err(), "the first viewer shares recovery");
        assert!(sessions.reserve_prewarm(&first).is_none());

        let next = producer();
        let replacement = sessions.session("1", &next).await;
        assert!(!Arc::ptr_eq(&slot, &replacement));
        assert!(replacement.try_lock().unwrap().is_none());
        assert!(sessions.reserve_prewarm(&first).is_none());
        let owner = Arc::downgrade(&first);
        drop(first);
        assert!(owner.upgrade().is_none());
        drop(warm);
        assert!(
            slot.lock().await.is_none(),
            "failure leaves cold recovery available"
        );
        assert!(Arc::ptr_eq(
            &replacement,
            &sessions.session("1", &next).await
        ));
    }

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
