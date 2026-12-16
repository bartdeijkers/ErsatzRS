//! Sealed base or scoped output, selected without producer/Lua replay.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use ersatzrs_app::{teletext_design_documents::TeletextDesignDocumentBudget, ApplicationServices};
use ersatzrs_core::repositories::{
    TeletextGenerationMutation, TeletextGuideGenerationCheck, TeletextGuideRefreshCurrentMetadata,
    TeletextGuideRefreshOutputCheck, TeletextGuideRefreshOutputConfirmation,
    TeletextGuideRefreshRole, TeletextGuideRefreshSelection, TeletextGuideRefreshStatus,
    TeletextGuideRuntimeSnapshot, TeletextGuideRuntimeSnapshotMetadata,
    TeletextGuideSourceCheckLimits, TeletextProfileMutation,
    TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION,
    TELETEXT_EFFECTIVE_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
    TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION, TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
};
use ersatzrs_domain::{TeletextAcceptedGeneration, TeletextEffectiveBindingSnapshot};
use ersatzrs_ffmpeg::teletext::{EncodedTeletextAuthoredService, TeletextServiceDescriptor};
use ersatzrs_time::{DateTime, Utc};

use crate::host::{
    teletext_channel_documents::TeletextChannelDocumentEncodingPolicy,
    teletext_effective_generations::{
        reload_accepted_effective_teletext_generation, AcceptedEffectiveTeletextOutputCandidate,
    },
    teletext_generations::{reload_accepted_teletext_generation, AcceptedTeletextOutputCandidate},
    teletext_guide_generations::{
        reload_accepted_effective_guide_teletext_generation,
        reload_accepted_guide_teletext_generation, GuideOutputQualification,
    },
    teletext_guide_refresh_native::{
        reload_current_guide_refresh, reload_guide_refresh_seed, GuideRefreshReloadContext,
        NativeGuideRuntimeOutput,
    },
};

#[path = "teletext_cached_guide_admission.rs"]
mod cached_admission;
pub(crate) use cached_admission::begin_cached_confirmation as begin_current_guide_preview_work;

#[path = "teletext_guide_output_identity.rs"]
mod guide_identity;
pub(super) use guide_identity::GuideOutputIdentity;

/// Explicit version-3 runtime source checking, owned by one response context.
/// Absence keeps the historical static contract and never guesses source bounds.
#[derive(Clone)]
pub(crate) struct GuideRuntime {
    pub(crate) pool: ersatzrs_infra::db::DbPool,
    pub(crate) limits: TeletextGuideSourceCheckLimits,
    pub(crate) refresh: bool,
}

impl GuideRuntime {
    fn reload_context<'a>(
        &'a self,
        application: &'a ApplicationServices,
        budget: TeletextDesignDocumentBudget,
        encoding: TeletextChannelDocumentEncodingPolicy,
        deadline: Instant,
        hold: ersatzrs_core::locking::TeletextWorkHold,
    ) -> GuideRefreshReloadContext<'a> {
        GuideRefreshReloadContext {
            application,
            pool: &self.pool,
            budget,
            encoding,
            limits: self.limits,
            deadline,
            hold,
        }
    }
}

pub(crate) struct GuideTeletextOutputCandidate {
    native: Arc<NativeGuideRuntimeOutput>,
    identity: GuideOutputIdentity,
    confirmation: TeletextGuideRefreshOutputConfirmation,
    limits: TeletextGuideSourceCheckLimits,
    deadline: Option<Instant>,
}

/// Only existing sealed native candidates can construct these role variants.
/// Scoped absence is retained for caching/confirmation, rather than interpreted
/// as missing acceptance or permission to fall back to the operator base.
pub(crate) enum SelectedTeletextOutputCandidate {
    Base(
        Arc<AcceptedTeletextOutputCandidate>,
        Option<tokio::time::Instant>,
    ),
    Effective(
        AcceptedEffectiveTeletextOutputCandidate,
        Option<tokio::time::Instant>,
    ),
    Guide(
        Box<GuideTeletextOutputCandidate>,
        Option<tokio::time::Instant>,
    ),
}

impl SelectedTeletextOutputCandidate {
    pub(crate) fn next_transition(&self) -> Option<tokio::time::Instant> {
        let scope = match self {
            Self::Base(_, next) | Self::Effective(_, next) | Self::Guide(_, next) => *next,
        };
        let guide = self.guide_deadline();
        match (scope, guide) {
            (Some(scope), Some(guide)) => Some(scope.min(guide)),
            (scope, guide) => scope.or(guide),
        }
    }

    pub(super) fn guide_qualification(&self) -> Option<&GuideOutputQualification> {
        match self {
            Self::Base(candidate, _) => candidate.guide_qualification(),
            Self::Effective(candidate, _) => candidate.guide_qualification(),
            Self::Guide(..) => None,
        }
    }

    pub(super) fn guide_deadline(&self) -> Option<tokio::time::Instant> {
        match self {
            Self::Guide(candidate, _) => candidate.deadline.map(Into::into),
            _ => self
                .guide_qualification()
                .map(|proof| proof.deadline.into()),
        }
    }

    pub(super) fn guide_identity(&self) -> Option<&GuideOutputIdentity> {
        match self {
            Self::Guide(candidate, _) => Some(&candidate.identity),
            _ => None,
        }
    }

    pub(super) fn guide_refresh_confirmation(
        &self,
    ) -> Option<&TeletextGuideRefreshOutputConfirmation> {
        match self {
            Self::Guide(candidate, _) => Some(&candidate.confirmation),
            _ => None,
        }
    }

    /// A prepared current successor can replace this exact selection without
    /// relabelling the superseded body's old source proof as current or fresh.
    pub(super) fn can_bridge_guide_successor(&self, successor: &Self) -> bool {
        let (Self::Guide(previous, _), Self::Guide(next, _)) = (self, successor) else {
            return false;
        };
        previous.identity != next.identity
            && previous.confirmation.seed == next.confirmation.seed
            && previous.confirmation.selection == next.confirmation.selection
            && (self.static_only()
                || previous
                    .confirmation
                    .qualification
                    .validate_current(Utc::now())
                    .is_ok())
            && previous.deadline.is_none_or(|cap| Instant::now() < cap)
            && next.deadline.is_none_or(|cap| Instant::now() < cap)
            && (self.static_only()
                || TeletextServiceDescriptor::from_authored_service(previous.native.service())
                    == TeletextServiceDescriptor::from_authored_service(next.native.service()))
    }

    pub(crate) fn static_only(&self) -> bool {
        self.guide_refresh_confirmation()
            .is_some_and(|c| c.status == TeletextGuideRefreshStatus::Unavailable)
    }

    /// Recover from an unprovable source, or hand off before the known guide
    /// deadline. Only a separate, current static confirmation may admit this.
    pub(super) async fn prepare_static_handover(
        &self,
        application: &ApplicationServices,
        runtime: &GuideRuntime,
        budget: TeletextDesignDocumentBudget,
        encoding: TeletextChannelDocumentEncodingPolicy,
        deadline: Instant,
        source_lost: bool,
    ) -> Option<Arc<Self>> {
        let Self::Guide(previous, scope) = self else {
            return None;
        };
        let host = ersatzrs_domain::is_teletext_custom_pages_producer;
        let has_host = match previous.native.selection() {
            TeletextGuideRefreshSelection::Base(scope) => {
                scope.bindings.iter().any(|b| host(&b.addon_id))
            }
            TeletextGuideRefreshSelection::Effective(scope) => scope
                .bindings
                .iter()
                .any(|b| b.enabled() && host(b.addon_id())),
        };
        if !has_host
            || self.static_only()
            || (!source_lost
                && previous
                    .confirmation
                    .available_until
                    .signed_duration_since(Utc::now())
                    > ersatzrs_time::Duration::seconds(2))
            || scope.is_some_and(|at| at.into_std() <= previous.native.output_deadline())
        {
            return None;
        }
        let guard = admit_confirmation(application, deadline, None).await.ok()?;
        let native = previous
            .native
            .independent_pages(runtime.reload_context(
                application,
                budget,
                encoding,
                deadline,
                guard.hold_work(),
            ))
            .await
            .ok()??;
        let mut confirmation = previous.confirmation.clone();
        confirmation.status = TeletextGuideRefreshStatus::Unavailable;
        let candidate = GuideTeletextOutputCandidate {
            native: Arc::new(native),
            confirmation,
            identity: previous.identity.clone(),
            limits: previous.limits,
            deadline: scope.map(tokio::time::Instant::into_std),
        };
        Some(Arc::new(Self::Guide(Box::new(candidate), *scope)))
    }

    pub(super) fn effective_valid_until(&self) -> Option<DateTime<Utc>> {
        match self {
            Self::Base(..) => None,
            Self::Effective(candidate, _) => candidate.selection().valid_until,
            Self::Guide(candidate, _) => match candidate.native.selection() {
                TeletextGuideRefreshSelection::Base(_) => None,
                TeletextGuideRefreshSelection::Effective(scope) => scope.valid_until,
            },
        }
    }

    pub(super) fn output_generation_observation(
        &self,
    ) -> Option<ersatzrs_domain::TeletextOutputGenerationObservation> {
        let mut observation = super::teletext_output_observation::generation(self.generation())?;
        if let Some(confirmation) = self.guide_refresh_confirmation() {
            observation.guide_refresh =
                Some(ersatzrs_domain::TeletextGuideRefreshOutputObservation {
                    seed_id: confirmation.seed.id,
                    snapshot_id: confirmation.runtime.as_ref().map(|runtime| runtime.id),
                    revision: confirmation.current_revision,
                    captured_at: confirmation.qualification.source.captured_at,
                    static_only: self.static_only(),
                    stale: confirmation.status == TeletextGuideRefreshStatus::Stale,
                });
        }
        Some(observation)
    }

    pub(crate) fn output_observation(
        &self,
    ) -> Option<ersatzrs_domain::TeletextOutputGenerationObservation> {
        self.output_generation_observation()
    }

    pub(crate) fn generation(&self) -> &TeletextAcceptedGeneration {
        match self {
            Self::Base(candidate, _) => candidate.generation(),
            Self::Effective(candidate, _) => candidate.generation(),
            Self::Guide(candidate, _) => &candidate.native.seed().generation,
        }
    }

    pub(crate) fn channel_id(&self) -> i64 {
        match self {
            Self::Base(candidate, _) => candidate.selection().channel_id,
            Self::Effective(candidate, _) => candidate.selection().channel_id,
            Self::Guide(candidate, _) => candidate.native.seed().generation.request.channel_id,
        }
    }

    pub(crate) fn service(&self) -> Option<&Arc<EncodedTeletextAuthoredService>> {
        match self {
            Self::Base(candidate, _) => Some(candidate.service()),
            Self::Effective(candidate, _) => candidate.service(),
            Self::Guide(candidate, _) => Some(candidate.native.service()),
        }
    }

    pub(crate) async fn confirm(
        &self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
    ) -> bool {
        self.confirm_with_wait(application, maximum, deadline, None)
            .await
    }

    /// Finish a read-only preview under its actual joined render admission.
    /// The held slot does not replace exact current/source confirmation.
    pub(crate) async fn confirm_guide_preview_with_hold(
        &self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        hold: ersatzrs_core::locking::TeletextWorkHold,
    ) -> bool {
        let Self::Guide(candidate, _) = self else {
            return false;
        };
        candidate
            .confirm(application, maximum, deadline, Some(hold), None)
            .await
    }

    pub(super) async fn confirm_cached(
        &self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        cadence: Duration,
    ) -> bool {
        self.confirm_with_wait(application, maximum, deadline, Some(cadence))
            .await
    }

    async fn confirm_with_wait(
        &self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        wait_cadence: Option<Duration>,
    ) -> bool {
        if let Self::Guide(candidate, _) = self {
            return candidate
                .confirm(application, maximum, deadline, None, wait_cadence)
                .await;
        }
        self.confirm_selection_for(
            self.generation(),
            application,
            maximum,
            deadline,
            wait_cadence,
        )
        .await
    }

    /// Reauthorize already compiled content, never reset its original deadline.
    pub(super) async fn reauthorize_guide(
        &self,
        metadata: &TeletextGuideRefreshCurrentMetadata,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
    ) -> Option<Arc<Self>> {
        self.reauthorize_guide_with_wait(metadata, application, maximum, deadline, None)
            .await
    }

    pub(super) async fn reauthorize_guide_cached(
        &self,
        metadata: &TeletextGuideRefreshCurrentMetadata,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        cadence: Duration,
    ) -> Option<Arc<Self>> {
        self.reauthorize_guide_with_wait(metadata, application, maximum, deadline, Some(cadence))
            .await
    }

    async fn reauthorize_guide_with_wait(
        &self,
        metadata: &TeletextGuideRefreshCurrentMetadata,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        wait_cadence: Option<Duration>,
    ) -> Option<Arc<Self>> {
        let Self::Guide(previous, scope) = self else {
            return None;
        };
        if previous.identity != GuideOutputIdentity::from_metadata(metadata)
            || previous.confirmation.seed != metadata.seed
            || previous.confirmation.runtime != metadata.runtime
        {
            return None;
        }
        let monotonic = Instant::now();
        let now = Utc::now();
        let available_until = metadata.available_until();
        let (status, capped) = if self.static_only() && !metadata.revoked {
            (TeletextGuideRefreshStatus::Unavailable, previous.deadline)
        } else {
            let status = metadata.status(now);
            if !matches!(
                status,
                TeletextGuideRefreshStatus::Fresh | TeletextGuideRefreshStatus::Stale
            ) {
                return None;
            }
            let remaining = available_until.signed_duration_since(now).to_std().ok()?;
            (
                status,
                Some(monotonic.checked_add(remaining)?.min(previous.deadline?)),
            )
        };
        let mut confirmation = previous.confirmation.clone();
        confirmation.current_revision = metadata.revision;
        confirmation.status = status;
        confirmation.available_until = available_until;
        let candidate = GuideTeletextOutputCandidate {
            native: previous.native.clone(),
            identity: previous.identity.clone(),
            confirmation,
            limits: previous.limits,
            deadline: capped,
        };
        if !candidate
            .confirm(application, maximum, deadline, None, wait_cadence)
            .await
        {
            return None;
        }
        Some(Arc::new(Self::Guide(Box::new(candidate), *scope)))
    }

    /// Retain already active content only while a same-role successor is
    /// recovered under this exact still-current selection and original expiry.
    /// This never confirms the successor's native artifact or renews old scope.
    pub(super) async fn confirm_successor_selection_cached(
        &self,
        successor: &TeletextAcceptedGeneration,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        cadence: Duration,
    ) -> bool {
        if matches!(self, Self::Guide(..)) {
            // A manual successor cannot attest a separate runtime snapshot.
            return false;
        }
        if successor.artifact_version != self.generation().artifact_version
            || !matches!(
                successor.artifact_version,
                TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION
                    | TELETEXT_EFFECTIVE_LIFECYCLE_GENERATION_ARTIFACT_VERSION
                    | TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION
                    | TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION
            )
            || successor.request.channel_id != self.channel_id()
            || self
                .service()
                .is_none_or(|service| service.resource_lifecycle_variants().is_none())
        {
            return false;
        }
        self.confirm_selection_for(successor, application, maximum, deadline, Some(cadence))
            .await
    }

    async fn confirm_selection_for(
        &self,
        generation: &TeletextAcceptedGeneration,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        wait_cadence: Option<Duration>,
    ) -> bool {
        let deadline = self
            .next_transition()
            .map_or(deadline, |boundary| deadline.min(boundary.into_std()));
        if Instant::now() >= deadline {
            return false;
        }
        let confirmation = async {
            if !matches!(
                application
                    .ports()
                    .channels()
                    .teletext_enabled(self.channel_id())
                    .await,
                Ok(true)
            ) {
                return false;
            }
            // Transaction-owned source hashing must retain the same admission
            // after cancellation. Static confirmations perform no guide CPU work.
            if let Some(proof) = self.guide_qualification() {
                let Ok(guard) = admit_confirmation(application, deadline, wait_cadence).await
                else {
                    return false;
                };
                let check = TeletextGuideGenerationCheck {
                    limits: proof.limits,
                    deadline,
                    hold: guard.hold_work(),
                };
                let result = match self {
                    Self::Base(candidate, _) => {
                        application
                            .confirm_current_guide_teletext_generation(
                                generation,
                                candidate.selection(),
                                &proof.qualification,
                                check,
                                maximum,
                            )
                            .await
                    }
                    Self::Effective(candidate, _) => {
                        application
                            .confirm_current_effective_guide_teletext_generation(
                                generation,
                                candidate.selection(),
                                &proof.qualification,
                                check,
                                maximum,
                            )
                            .await
                    }
                    Self::Guide(..) => return false,
                };
                return matches!(result, Ok(TeletextGenerationMutation::Accepted(())));
            }
            let result = match self {
                Self::Base(candidate, _) => {
                    application
                        .confirm_current_teletext_generation(
                            generation,
                            candidate.selection(),
                            maximum,
                        )
                        .await
                }
                Self::Effective(candidate, _) => {
                    application
                        .confirm_effective_teletext_generation(
                            generation,
                            candidate.selection(),
                            maximum,
                            deadline,
                        )
                        .await
                }
                Self::Guide(..) => return false,
            };
            matches!(result, Ok(TeletextGenerationMutation::Accepted(())))
        };
        matches!(
            tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), confirmation).await,
            Ok(true)
        ) && Instant::now() < deadline
    }
}

impl GuideTeletextOutputCandidate {
    async fn confirm(
        &self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
        admission: Option<ersatzrs_core::locking::TeletextWorkHold>,
        wait_cadence: Option<Duration>,
    ) -> bool {
        let deadline = self.deadline.map_or(deadline, |cap| deadline.min(cap));
        if Instant::now() >= deadline {
            return false;
        }
        if admission.is_none()
            && !matches!(
                tokio::time::timeout_at(
                    deadline.into(),
                    application
                        .ports()
                        .channels()
                        .teletext_enabled(self.confirmation.seed.generation.request.channel_id)
                )
                .await,
                Ok(Ok(true))
            )
        {
            return false;
        }
        let guard = if self.confirmation.status == TeletextGuideRefreshStatus::Fresh
            && admission.is_none()
        {
            match admit_confirmation(application, deadline, wait_cadence).await {
                Ok(guard) => Some(guard),
                Err(error) => {
                    tracing::debug!(%error, "guide output confirmation admission failed");
                    return false;
                }
            }
        } else {
            None
        };
        let check = match self.confirmation.status {
            TeletextGuideRefreshStatus::Fresh => {
                let Some(source_hold) = admission.or_else(|| {
                    guard
                        .as_ref()
                        .map(ersatzrs_core::locking::TeletextWorkGuard::hold_work)
                }) else {
                    return false;
                };
                TeletextGuideRefreshOutputCheck::Fresh(TeletextGuideGenerationCheck {
                    limits: self.limits,
                    deadline,
                    hold: source_hold,
                })
            }
            TeletextGuideRefreshStatus::Stale => {
                TeletextGuideRefreshOutputCheck::Stale { deadline }
            }
            TeletextGuideRefreshStatus::Unavailable => {
                TeletextGuideRefreshOutputCheck::Static { deadline }
            }
            _ => return false,
        };
        let result = tokio::time::timeout_at(
            deadline.into(),
            application.confirm_guide_refresh_output(
                &self.confirmation,
                Utc::now(),
                check,
                maximum,
            ),
        )
        .await;
        matches!(result, Ok(Ok(TeletextGenerationMutation::Accepted(()))))
            && Instant::now() < deadline
    }
}

async fn admit_confirmation(
    application: &ApplicationServices,
    deadline: Instant,
    wait_cadence: Option<Duration>,
) -> Result<ersatzrs_core::locking::TeletextWorkGuard, crate::host::teletext_work::TeletextWorkError>
{
    match wait_cadence {
        Some(cadence) => {
            cached_admission::begin_cached_confirmation(application, deadline, cadence).await
        }
        None => crate::host::teletext_work::begin(application, Some(deadline)).await,
    }
}

/// Static internal failure; invalid scope never substitutes a base generation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct SelectedTeletextReadFailure;

#[derive(Default)]
pub(crate) struct SelectedTeletextObservation {
    pub(crate) generation: Option<TeletextAcceptedGeneration>,
    pub(crate) effective: bool,
    pub(crate) next_transition: Option<tokio::time::Instant>,
    pub(crate) guide_refresh: Option<TeletextGuideRefreshCurrentMetadata>,
}
impl SelectedTeletextObservation {
    pub(super) fn guide_identity(&self) -> Option<GuideOutputIdentity> {
        self.guide_refresh
            .as_ref()
            .map(GuideOutputIdentity::from_metadata)
    }
}

/// Preserve a conservative monotonic boundary from the original observed clock.
/// A late read leaves a past boundary, so the monitor wakes immediately.
fn transition_deadline(
    monotonic: tokio::time::Instant,
    observed: DateTime<Utc>,
    boundary: Option<DateTime<Utc>>,
) -> Option<tokio::time::Instant> {
    boundary.map(|boundary| {
        boundary
            .signed_duration_since(observed)
            .to_std()
            .ok()
            .and_then(|remaining| monotonic.checked_add(remaining))
            .unwrap_or(monotonic)
    })
}

pub(crate) async fn observe_selected_teletext_output(
    application: &ApplicationServices,
    channel_id: i64,
) -> Result<SelectedTeletextObservation, SelectedTeletextReadFailure> {
    observe_selected_teletext_output_with_guide(application, channel_id, None, 0).await
}

pub(crate) async fn observe_selected_teletext_output_with_guide(
    application: &ApplicationServices,
    channel_id: i64,
    guide: Option<&GuideRuntime>,
    maximum: usize,
) -> Result<SelectedTeletextObservation, SelectedTeletextReadFailure> {
    if !application
        .ports()
        .channels()
        .teletext_enabled(channel_id)
        .await
        .map_err(|_| SelectedTeletextReadFailure)?
    {
        return Ok(SelectedTeletextObservation::default());
    }
    let monotonic = tokio::time::Instant::now();
    let observed = Utc::now();
    let scope = application
        .observe_published_effective_teletext_dependencies(channel_id, observed)
        .await
        .map_err(|_| SelectedTeletextReadFailure)?;
    let TeletextProfileMutation::Saved(scope) = scope else {
        return Err(SelectedTeletextReadFailure);
    };
    let effective = scope
        .bindings
        .iter()
        .any(|binding| matches!(binding, TeletextEffectiveBindingSnapshot::Scripted(_)));
    let generation = if effective {
        application
            .effective_teletext_accepted_generation(channel_id)
            .await
    } else {
        application.accepted_teletext_generation(channel_id).await
    }
    .map_err(|_| SelectedTeletextReadFailure)?;
    let guide_role = generation
        .as_ref()
        .and_then(|generation| match generation.artifact_version {
            TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION => Some(TeletextGuideRefreshRole::Base),
            TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION => {
                Some(TeletextGuideRefreshRole::Effective)
            }
            _ => None,
        });
    let guide_refresh = if guide.is_some_and(|guide| guide.refresh) {
        if let Some(role) = guide_role {
            Some(
                application
                    .observe_current_guide_refresh(channel_id, role, maximum)
                    .await
                    .map_err(|_| SelectedTeletextReadFailure)?
                    .filter(|current| Some(&current.seed.generation) == generation.as_ref())
                    .ok_or(SelectedTeletextReadFailure)?,
            )
        } else {
            None
        }
    } else {
        None
    };
    Ok(SelectedTeletextObservation {
        generation,
        effective,
        next_transition: transition_deadline(monotonic, observed, scope.valid_until),
        guide_refresh,
    })
}

/// Select applicable accepted scope before recovery. Pending, stale or invalid
/// scoped output cannot fall through to base; expiry restores independent base
/// authority only through its original native validation and final confirmation.
pub(crate) async fn load_selected_teletext_output_candidate(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    load_selected_teletext_output_candidate_with_guide(
        application,
        channel_id,
        budget,
        encoding,
        deadline,
        None,
    )
    .await
}

pub(crate) async fn load_selected_teletext_output_candidate_with_guide(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    live: Option<(&GuideRuntime, Duration)>,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let guide = live.map(|(runtime, _)| runtime);
    let work = async {
        let observation = observe_selected_teletext_output_with_guide(
            application,
            channel_id,
            guide,
            budget.max_serialized_bytes,
        )
        .await?;
        Box::pin(load_observed_teletext_output(
            application,
            channel_id,
            budget,
            encoding,
            deadline,
            live,
            observation,
        ))
        .await
    };
    match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), Box::pin(work)).await {
        Ok(result) if Instant::now() < deadline => result,
        _ => Err(SelectedTeletextReadFailure),
    }
}

/// Recover exactly the observed selection, including the final authority
/// check. The caller wraps observation and recovery in one timeout.
pub(super) async fn load_observed_teletext_output(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    live: Option<(&GuideRuntime, Duration)>,
    observation: SelectedTeletextObservation,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let guide = live.map(|(runtime, _)| runtime);
    if observation.generation.is_none() {
        return Ok(None);
    }
    if let Some(metadata) = &observation.guide_refresh {
        let (runtime, cadence) = live.ok_or(SelectedTeletextReadFailure)?;
        return load_guide_refresh_output(
            application,
            channel_id,
            metadata,
            runtime,
            budget,
            encoding,
            deadline,
            observation.next_transition,
            true,
            // Wait only on occupied capacity and keep the original startup
            // or recovery deadline. The final confirmation still runs.
            Some(cadence),
        )
        .await;
    }
    load_historical_selected_output(
        application,
        channel_id,
        budget,
        encoding,
        deadline,
        guide,
        observation,
    )
    .await
}

async fn load_historical_selected_output(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    guide: Option<&GuideRuntime>,
    observation: SelectedTeletextObservation,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let candidate = if observation.effective {
        let guide_role = observation.generation.as_ref().is_some_and(|g| {
            g.artifact_version == TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION
        });
        let recovered = if guide_role {
            let guide = guide.ok_or(SelectedTeletextReadFailure)?;
            reload_accepted_effective_guide_teletext_generation(
                application,
                &guide.pool,
                channel_id,
                budget,
                encoding,
                guide.limits,
                deadline,
            )
            .await
        } else {
            reload_accepted_effective_teletext_generation(
                application,
                channel_id,
                budget,
                encoding,
                deadline,
            )
            .await
        };
        recovered
            .map_err(|_| SelectedTeletextReadFailure)?
            .map(|candidate| {
                SelectedTeletextOutputCandidate::Effective(candidate, observation.next_transition)
            })
    } else {
        let guide_role = observation
            .generation
            .as_ref()
            .is_some_and(|g| g.artifact_version == TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION);
        let recovered = if guide_role {
            let guide = guide.ok_or(SelectedTeletextReadFailure)?;
            reload_accepted_guide_teletext_generation(
                application,
                &guide.pool,
                channel_id,
                budget,
                encoding,
                guide.limits,
                deadline,
            )
            .await
        } else {
            reload_accepted_teletext_generation(application, channel_id, budget, encoding, deadline)
                .await
        };
        recovered
            .map_err(|_| SelectedTeletextReadFailure)?
            .map(|candidate| {
                SelectedTeletextOutputCandidate::Base(
                    Arc::new(candidate),
                    observation.next_transition,
                )
            })
    };
    Ok(candidate.map(Arc::new))
}

fn snapshot_metadata(
    snapshot: &TeletextGuideRuntimeSnapshot,
) -> TeletextGuideRuntimeSnapshotMetadata {
    TeletextGuideRuntimeSnapshotMetadata {
        id: snapshot.id,
        seed_id: snapshot.seed_id,
        version: snapshot.saved.version,
        document_version: snapshot.saved.document_version,
        document_digest: snapshot.saved.document_digest.clone(),
        qualification: snapshot.saved.qualification.clone(),
        artifact_digest: snapshot.saved.artifact_digest.clone(),
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "One loader shares the caller's exact source, scope, budgets and original deadline across cold and warm recovery"
)]
async fn load_guide_refresh_output(
    application: &ApplicationServices,
    channel_id: i64,
    metadata: &TeletextGuideRefreshCurrentMetadata,
    runtime: &GuideRuntime,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    scope: Option<tokio::time::Instant>,
    confirm: bool,
    wait_cadence: Option<Duration>,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let status = metadata.status(Utc::now());
    let deadline = if wait_cadence.is_some() && status != TeletextGuideRefreshStatus::Unavailable {
        guide_read_admission_deadline(metadata, scope, deadline)
    } else {
        deadline
    };
    let guard = admit_confirmation(application, deadline, wait_cadence)
        .await
        .map_err(|error| {
            tracing::debug!(%error, "guide output recovery admission failed");
            SelectedTeletextReadFailure
        })?;
    // A refresh can start and finish while waiting, even if the original
    // observation was idle. Re-read only the same publication under the guard.
    let settled;
    let metadata = if confirm && wait_cadence.is_some() {
        settled = application
            .observe_current_guide_refresh(
                channel_id,
                metadata.seed.role,
                budget.max_serialized_bytes,
            )
            .await
            .map_err(|_| SelectedTeletextReadFailure)?
            .filter(|next| next.seed == metadata.seed)
            .ok_or(SelectedTeletextReadFailure)?;
        &settled
    } else {
        metadata
    };
    let now = Utc::now();
    let status = metadata.status(now);
    if metadata.revoked
        || (status == TeletextGuideRefreshStatus::Unavailable && now < metadata.available_until())
    {
        return Ok(None);
    }
    // The initial seed needs no runtime BLOB. A separately published runtime
    // document is fetched only for a genuinely new content identity.
    let snapshot = load_snapshot_for_metadata(
        application,
        channel_id,
        metadata,
        budget.max_serialized_bytes,
        now,
    )
    .await?;
    let context =
        runtime.reload_context(application, budget, encoding, deadline, guard.hold_work());
    let Some(native) = Box::pin(recover_verified_pages(
        metadata,
        snapshot.as_ref(),
        status,
        context,
    ))
    .await?
    else {
        return Ok(None);
    };
    let candidate = guide_output_candidate(metadata, native, scope, runtime.limits);
    // Reuse the original admission, including the final source transaction.
    if confirm
        && !candidate
            .confirm(
                application,
                budget.max_serialized_bytes,
                deadline,
                Some(guard.hold_work()),
                None,
            )
            .await
    {
        return Err(SelectedTeletextReadFailure);
    }
    Ok(Some(Arc::new(SelectedTeletextOutputCandidate::Guide(
        Box::new(candidate),
        scope,
    ))))
}

/// Reconstruct the sealed artifact without producer execution. Even a failed
/// fresh recapture must pass every offline artifact and selection check before
/// the host is allowed to extract independent packets.
async fn recover_verified_pages(
    metadata: &TeletextGuideRefreshCurrentMetadata,
    snapshot: Option<&TeletextGuideRuntimeSnapshot>,
    status: TeletextGuideRefreshStatus,
    context: GuideRefreshReloadContext<'_>,
) -> Result<Option<NativeGuideRuntimeOutput>, SelectedTeletextReadFailure> {
    let reload = async |status, context| match snapshot {
        Some(snapshot) => {
            reload_current_guide_refresh(
                &metadata.seed,
                snapshot,
                status,
                metadata.available_until(),
                context,
            )
            .await
        }
        None => {
            reload_guide_refresh_seed(&metadata.seed, status, metadata.available_until(), context)
                .await
        }
    };
    let (status, native) = match reload(status, context.clone()).await {
        Err(crate::host::teletext_guide_refresh_native::GuideRefreshNativeError::Unavailable)
            if status == TeletextGuideRefreshStatus::Fresh =>
        {
            let independent = TeletextGuideRefreshStatus::Unavailable;
            (independent, reload(independent, context.clone()).await)
        }
        result => (status, result),
    };
    let native = native.map_err(|error| {
        tracing::debug!(%error, "guide output native recovery failed");
        SelectedTeletextReadFailure
    })?;
    if native.seed() != &metadata.seed
        || native.snapshot().map(snapshot_metadata) != metadata.runtime
        || native.status() != status
        || native.available_until() != metadata.available_until()
    {
        return Err(SelectedTeletextReadFailure);
    }
    if status == TeletextGuideRefreshStatus::Unavailable {
        return native
            .independent_pages(context)
            .await
            .map_err(|_| SelectedTeletextReadFailure);
    }
    Ok(Some(native))
}

fn guide_output_candidate(
    metadata: &TeletextGuideRefreshCurrentMetadata,
    native: NativeGuideRuntimeOutput,
    scope: Option<tokio::time::Instant>,
    limits: TeletextGuideSourceCheckLimits,
) -> GuideTeletextOutputCandidate {
    let qualification = metadata.runtime.as_ref().map_or_else(
        || metadata.seed.qualification.clone(),
        |snapshot| snapshot.qualification.clone(),
    );
    let confirmation = TeletextGuideRefreshOutputConfirmation {
        seed: metadata.seed.clone(),
        current_revision: metadata.revision,
        runtime: metadata.runtime.clone(),
        selection: native.selection().clone(),
        qualification,
        status: native.status(),
        available_until: metadata.available_until(),
    };
    GuideTeletextOutputCandidate {
        deadline: if native.status() == TeletextGuideRefreshStatus::Unavailable {
            scope.map(tokio::time::Instant::into_std)
        } else {
            Some(scope.map_or(native.output_deadline(), |scope| {
                native.output_deadline().min(scope.into_std())
            }))
        },
        identity: GuideOutputIdentity::from_confirmation(&confirmation),
        native: Arc::new(native),
        confirmation,
        limits,
    }
}

fn guide_read_admission_deadline(
    metadata: &TeletextGuideRefreshCurrentMetadata,
    scope: Option<tokio::time::Instant>,
    deadline: Instant,
) -> Instant {
    let monotonic = tokio::time::Instant::now();
    let observed = Utc::now();
    let deadline = transition_deadline(monotonic, observed, Some(metadata.available_until()))
        .map_or(deadline, |cap| deadline.min(cap.into_std()));
    scope.map_or(deadline, |cap| deadline.min(cap.into_std()))
}

async fn load_snapshot_for_metadata(
    application: &ApplicationServices,
    channel_id: i64,
    metadata: &TeletextGuideRefreshCurrentMetadata,
    maximum: usize,
    now: DateTime<Utc>,
) -> Result<Option<TeletextGuideRuntimeSnapshot>, SelectedTeletextReadFailure> {
    let status = metadata.status(now);
    Ok(if let Some(expected) = &metadata.runtime {
        let current = application
            .guide_refresh_current(channel_id, metadata.seed.role, maximum)
            .await
            .map_err(|_| SelectedTeletextReadFailure)?
            .ok_or(SelectedTeletextReadFailure)?;
        if current.seed != metadata.seed
            || current.revision != metadata.revision
            || current.runtime.as_ref().map(snapshot_metadata).as_ref() != Some(expected)
            || current.status(now) != status
            || current.available_until() != metadata.available_until()
        {
            return Err(SelectedTeletextReadFailure);
        }
        current.runtime
    } else {
        None
    })
}

/// Prepare independent Base bytes before a Scripted expiry, granting no output
/// authority. The existing expiry recovery must confirm the current Base later.
pub(super) async fn prepare_guide_refresh_base_output(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    runtime: &GuideRuntime,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let metadata = application
        .observe_current_guide_refresh(
            channel_id,
            TeletextGuideRefreshRole::Base,
            budget.max_serialized_bytes,
        )
        .await
        .map_err(|_| SelectedTeletextReadFailure)?;
    let Some(metadata) = metadata else {
        return Ok(None);
    };
    load_guide_refresh_output(
        application,
        channel_id,
        &metadata,
        runtime,
        budget,
        encoding,
        deadline,
        None,
        false,
        None,
    )
    .await
}

/// Prepare the actual current runtime for bounded monitor or preview recovery.
pub(crate) async fn prepare_current_guide_successor(
    application: &ApplicationServices,
    channel_id: i64,
    budget: TeletextDesignDocumentBudget,
    encoding: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    runtime: &GuideRuntime,
    cadence: Duration,
) -> Result<Option<Arc<SelectedTeletextOutputCandidate>>, SelectedTeletextReadFailure> {
    let observed = observe_selected_teletext_output_with_guide(
        application,
        channel_id,
        Some(runtime),
        budget.max_serialized_bytes,
    )
    .await?;
    let Some(metadata) = observed.guide_refresh.as_ref() else {
        return Ok(None);
    };
    load_guide_refresh_output(
        application,
        channel_id,
        metadata,
        runtime,
        budget,
        encoding,
        deadline,
        observed.next_transition,
        true,
        Some(cadence),
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transition_uses_original_clock_and_expired_boundary_is_immediate() {
        let clock = Utc::now();
        let monotonic = tokio::time::Instant::now();
        assert_eq!(transition_deadline(monotonic, clock, None), None);
        assert_eq!(
            transition_deadline(monotonic, clock, Some(clock)),
            Some(monotonic)
        );
        assert_eq!(
            transition_deadline(
                monotonic,
                clock,
                Some(clock - ersatzrs_time::Duration::seconds(1))
            ),
            Some(monotonic)
        );
        assert_eq!(
            transition_deadline(
                monotonic,
                clock,
                Some(clock + ersatzrs_time::Duration::seconds(7))
            ),
            Some(monotonic + std::time::Duration::from_secs(7))
        );
    }
}
