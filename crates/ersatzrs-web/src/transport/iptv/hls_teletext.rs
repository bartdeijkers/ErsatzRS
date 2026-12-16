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
        let valid = if let Some(active) = current.as_ref() {
            active.policy == raw
                && active.candidate.channel_id() == channel.id
                && active
                    .candidate
                    .next_transition()
                    .is_none_or(|t| Instant::now() < t)
                && active
                    .candidate
                    .confirm_cached(
                        &state.application,
                        maximum,
                        deadline.into_std(),
                        cadence.unwrap_or(Duration::from_secs(1)),
                    )
                    .await
        } else {
            false
        };
        if !valid {
            let guide = super::stream::ordinary_teletext::guide_runtime(state, &policy);
            let candidate = load_selected_teletext_output_candidate_with_guide(
                &state.application,
                channel.id,
                policy.design,
                policy.encoding,
                deadline.into_std(),
                guide.as_ref().zip(cadence),
            )
            .await
            .ok()??;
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
        let active = current.as_ref()?;
        let mux = Arc::clone(&active.mux);
        let output = tokio::task::spawn_blocking(move || mux.lock().ok()?.render(&bytes))
            .await
            .ok()??;
        if Instant::now() >= deadline
            || active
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
