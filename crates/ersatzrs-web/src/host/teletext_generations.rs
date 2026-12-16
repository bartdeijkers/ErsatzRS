//! Durable frozen-original publication and exact native recovery.
//!
//! Current guide-role proof is still required for guide-bearing originals.
//! Frozen inputs certify no current clock/guide data. Selected durable state
//! never certifies delivery, receiver cache retirement or all output epochs.

use std::{fmt, fmt::Write as _, sync::Arc, time::Instant};

use async_trait::async_trait;
use ersatzrs_app::{
    teletext_design_documents::TeletextDesignDocumentBudget,
    teletext_generations::{TeletextGenerationStoreError, TeletextGenerationValidator},
    teletext_publications::TeletextPublicationValidationError,
    ApplicationServices,
};
use ersatzrs_core::repositories::{
    TeletextGenerationMutation as M, TeletextGenerationRejection as R, TeletextGenerationSave,
    TeletextPublicationRejection as P, TELETEXT_GENERATION_ARTIFACT_VERSION,
    TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
};
use ersatzrs_domain::{
    EntityId, TeletextAcceptedGeneration, TeletextChannelSelectionSnapshot,
    TeletextPublicationRequest, TeletextResourceKind,
};
use ersatzrs_ffmpeg::teletext::{EncodedTeletextAuthoredService, TeletextServiceDescriptor};
use sha2::{Digest as _, Sha256};

use super::{
    teletext_channel_documents::TeletextChannelDocumentEncodingPolicy,
    teletext_designs::{
        reload_original_teletext_design_revision_with_hold, NativeTeletextDesignError,
        RestoredOriginalTeletextDesign,
    },
};

#[cfg(test)]
#[path = "teletext_generation_artifact_tests.rs"]
mod artifact_tests;

/// Explicit reviewed pending target and independent accepted-pointer CAS.
#[derive(Debug)]
pub struct TeletextGenerationTarget {
    /// Exact pending request presented for explicit promotion.
    pub request: TeletextPublicationRequest,
    /// Live design-head revision, independently of the selected original.
    pub expected_design_head: i64,
    /// Previous accepted generation, or absence for first publication.
    pub expected_generation_id: Option<EntityId>,
}

#[derive(Debug, thiserror::Error)]
pub enum NativeTeletextGenerationError {
    #[error(transparent)]
    Design(#[from] NativeTeletextDesignError),
    #[error(transparent)]
    Storage(#[from] TeletextGenerationStoreError),
    #[error("teletext generation artifact differs from its accepted compilation")]
    ArtifactMismatch,
    #[error("teletext guide content requires current-role freshness before activation")]
    GuideFreshnessRequired,
    #[error("teletext generation worker failed")]
    WorkerFailed,
    #[error(transparent)]
    ResourceLifecycle(#[from] ersatzrs_ffmpeg::teletext::TeletextResourceLifecycleError),
}

/// Exact shared service with durable selected identity and runtime snapshot proof.
/// This is not an acknowledgement from any particular forwarding gate.
pub struct AcceptedTeletextOutputCandidate {
    generation: TeletextAcceptedGeneration,
    selection: TeletextChannelSelectionSnapshot,
    service: Arc<EncodedTeletextAuthoredService>,
    guide: Option<Box<super::teletext_guide_generations::GuideOutputQualification>>,
}
impl AcceptedTeletextOutputCandidate {
    pub(crate) fn guide_qualification(
        &self,
    ) -> Option<&super::teletext_guide_generations::GuideOutputQualification> {
        self.guide.as_deref()
    }

    pub(super) fn from_guide(
        generation: TeletextAcceptedGeneration,
        selection: TeletextChannelSelectionSnapshot,
        service: Arc<EncodedTeletextAuthoredService>,
        guide: super::teletext_guide_generations::GuideOutputQualification,
    ) -> Self {
        Self {
            generation,
            selection,
            service,
            guide: Some(Box::new(guide)),
        }
    }

    #[must_use]
    pub const fn generation(&self) -> &TeletextAcceptedGeneration {
        &self.generation
    }
    #[must_use]
    pub const fn selection(&self) -> &TeletextChannelSelectionSnapshot {
        &self.selection
    }
    #[must_use]
    pub const fn service(&self) -> &Arc<EncodedTeletextAuthoredService> {
        &self.service
    }
}
impl fmt::Debug for AcceptedTeletextOutputCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AcceptedTeletextOutputCandidate")
            .field("generation", &self.generation)
            .field("binding_count", &self.selection.bindings.len())
            .finish_non_exhaustive()
    }
}

/// Artifact-validated Base bytes awaiting fresh runtime selection authority.
/// Preparation can run during a Scripted scope, but never yields gate input.
pub(crate) struct PreparedTeletextOutputCandidate {
    generation: TeletextAcceptedGeneration,
    selection: TeletextChannelSelectionSnapshot,
    service: Arc<EncodedTeletextAuthoredService>,
    guide: Option<Box<super::teletext_guide_generations::GuideOutputQualification>>,
}

impl PreparedTeletextOutputCandidate {
    pub(super) fn from_guide(
        generation: TeletextAcceptedGeneration,
        selection: TeletextChannelSelectionSnapshot,
        service: Arc<EncodedTeletextAuthoredService>,
        guide: super::teletext_guide_generations::GuideOutputQualification,
    ) -> Self {
        Self {
            generation,
            selection,
            service,
            guide: Some(Box::new(guide)),
        }
    }

    pub(crate) const fn generation(&self) -> &TeletextAcceptedGeneration {
        &self.generation
    }

    /// Convert only after the existing transaction checks current Base identity,
    /// absence of active Scripted intervals, original revision and exact binding
    /// selection. Compiled bytes alone cannot authorize an early fallback.
    pub(crate) async fn confirm(
        self,
        application: &ApplicationServices,
        maximum: usize,
        deadline: Instant,
    ) -> Result<Option<AcceptedTeletextOutputCandidate>, NativeTeletextGenerationError> {
        check_deadline(deadline)?;
        let confirmed = match &self.guide {
            Some(guide) => {
                if Instant::now() >= guide.deadline {
                    return Ok(None);
                }
                let guard =
                    super::teletext_work::begin(application, Some(deadline.min(guide.deadline)))
                        .await
                        .map_err(NativeTeletextDesignError::from)?;
                application
                    .confirm_current_guide_teletext_generation(
                        &self.generation,
                        &self.selection,
                        &guide.qualification,
                        ersatzrs_core::repositories::TeletextGuideGenerationCheck {
                            limits: guide.limits,
                            deadline: deadline.min(guide.deadline),
                            hold: guard.hold_work(),
                        },
                        maximum,
                    )
                    .await?
            }
            None => {
                application
                    .confirm_current_teletext_generation(&self.generation, &self.selection, maximum)
                    .await?
            }
        };
        check_deadline(deadline)?;
        if !matches!(confirmed, M::Accepted(())) {
            return Ok(None);
        }
        Ok(Some(AcceptedTeletextOutputCandidate {
            generation: self.generation,
            selection: self.selection,
            service: self.service,
            guide: self.guide,
        }))
    }
}

impl fmt::Debug for PreparedTeletextOutputCandidate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PreparedTeletextOutputCandidate")
            .field("generation", &self.generation)
            .field("binding_count", &self.selection.bindings.len())
            .finish_non_exhaustive()
    }
}

fn check_deadline(deadline: Instant) -> Result<(), NativeTeletextGenerationError> {
    if Instant::now() >= deadline {
        Err(NativeTeletextDesignError::TimedOut.into())
    } else {
        Ok(())
    }
}

pub(super) fn frozen_original(design: &RestoredOriginalTeletextDesign) -> bool {
    design.guide_source().is_none()
        && design
            .guide_inputs()
            .is_some_and(|inputs| !inputs.has_guide_channels())
}

// Frame exact wire bodies without concatenating or cloning the service. Original
// document digest independently retains its preview/layout/semantic identity.
pub(super) fn artifact_digest(
    service: &EncodedTeletextAuthoredService,
    deadline: Instant,
) -> Result<String, NativeTeletextGenerationError> {
    artifact_digest_for_version(service, TELETEXT_GENERATION_ARTIFACT_VERSION, deadline)
}

fn frame(hash: &mut Sha256, tag: u8, bytes: &[u8]) -> Result<(), NativeTeletextGenerationError> {
    hash.update([tag]);
    hash.update(
        u64::try_from(bytes.len())
            .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
            .to_be_bytes(),
    );
    hash.update(bytes);
    Ok(())
}

pub(super) fn artifact_digest_for_version(
    service: &EncodedTeletextAuthoredService,
    version: u16,
    deadline: Instant,
) -> Result<String, NativeTeletextGenerationError> {
    if !matches!(
        version,
        TELETEXT_GENERATION_ARTIFACT_VERSION | TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION
    ) || (version == TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION)
        != service.resource_lifecycle_variants().is_some()
    {
        return Err(NativeTeletextGenerationError::ArtifactMismatch);
    }
    let mut hash = Sha256::new();
    check_deadline(deadline)?;
    frame(&mut hash, 0, b"ErsatzRS.Teletext.CompiledService")?;
    frame(&mut hash, 1, &version.to_be_bytes())?;
    frame(
        &mut hash,
        2,
        TeletextServiceDescriptor::from_authored_service(service).bytes(),
    )?;
    frame(
        &mut hash,
        3,
        &u64::try_from(service.magazine_units().len())
            .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
            .to_be_bytes(),
    )?;
    for unit in service.magazine_units() {
        check_deadline(deadline)?;
        frame(&mut hash, 4, unit)?;
    }
    frame(
        &mut hash,
        5,
        &u64::try_from(service.pages().len())
            .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
            .to_be_bytes(),
    )?;
    for page in service.pages() {
        frame(
            &mut hash,
            6,
            &u64::try_from(page.data_units().len())
                .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
                .to_be_bytes(),
        )?;
        for unit in page.data_units() {
            check_deadline(deadline)?;
            frame(&mut hash, 7, unit)?;
        }
    }
    if version == TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION {
        frame_resource_lifecycle(&mut hash, service, deadline)?;
    }
    let mut digest = String::with_capacity(64);
    for byte in hash.finalize() {
        let _ = write!(digest, "{byte:02x}");
    }
    check_deadline(deadline)?;
    Ok(digest)
}

fn frame_resource_lifecycle(
    hash: &mut Sha256,
    service: &EncodedTeletextAuthoredService,
    deadline: Instant,
) -> Result<(), NativeTeletextGenerationError> {
    let plan = service
        .resource_lifecycle_variants()
        .ok_or(NativeTeletextGenerationError::ArtifactMismatch)?;
    frame(
        hash,
        8,
        &u64::try_from(plan.entries().len())
            .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
            .to_be_bytes(),
    )?;
    for entry in plan.entries() {
        check_deadline(deadline)?;
        frame(
            hash,
            9,
            &u64::try_from(entry.physical_page_index())
                .map_err(|_| NativeTeletextGenerationError::ArtifactMismatch)?
                .to_be_bytes(),
        )?;
        let identity = entry.resource();
        let kind = match identity.kind() {
            TeletextResourceKind::Mot => 0,
            TeletextResourceKind::Drcs => 1,
            TeletextResourceKind::Gdrcs => 2,
            TeletextResourceKind::Pop => 3,
            TeletextResourceKind::Gpop => 4,
            TeletextResourceKind::Mip => 5,
        };
        frame(
            hash,
            10,
            &[
                kind,
                identity.page().magazine(),
                identity.page().page(),
                identity.logical_subpage().get(),
            ],
        )?;
        for header in entry.headers() {
            check_deadline(deadline)?;
            frame(hash, 11, header)?;
        }
    }
    Ok(())
}

struct NativeGenerationConfirmation<'a> {
    design: &'a RestoredOriginalTeletextDesign,
    artifact_digest: &'a str,
    deadline: Instant,
}
#[async_trait]
impl TeletextGenerationValidator for NativeGenerationConfirmation<'_> {
    async fn confirm_generation(
        &self,
        save: &TeletextGenerationSave,
    ) -> Result<(), TeletextPublicationValidationError> {
        if Instant::now() >= self.deadline {
            return Err(TeletextPublicationValidationError::TimedOut);
        }
        if !frozen_original(self.design)
            || self.design.encoded().is_none()
            || save.request.design_id != self.design.design_id()
            || save.request.revision != self.design.revision()
            || save.request.digest != self.design.digest()
            || save.request.channel_id != self.design.selection().channel_id
            || save.selection != *self.design.selection()
            || save.artifact_version != TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION
            || save.artifact_digest != self.artifact_digest
        {
            return Err(TeletextPublicationValidationError::Association);
        }
        if Instant::now() >= self.deadline {
            return Err(TeletextPublicationValidationError::TimedOut);
        }
        Ok(())
    }
}

async fn fingerprint(
    design: RestoredOriginalTeletextDesign,
    version: u16,
    deadline: Instant,
    hold: ersatzrs_core::locking::TeletextWorkHold,
) -> Result<(RestoredOriginalTeletextDesign, String), NativeTeletextGenerationError> {
    super::teletext_work::spawn_blocking(hold, move || {
        let design = if version == TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION {
            design.with_resource_lifecycle_variants(deadline)?
        } else {
            design
        };
        let digest = artifact_digest_for_version(
            design
                .encoded()
                .ok_or(NativeTeletextGenerationError::ArtifactMismatch)?,
            version,
            deadline,
        )?;
        Ok((design, digest))
    })
    .await
    .map_err(|_| NativeTeletextGenerationError::WorkerFailed)?
}

/// Existing explicit acceptance target plus a channel-scoped route fence.
/// Absence is used only by the compatible historical public entrypoint.
pub(crate) struct TeletextGenerationAcceptanceTarget {
    pub(super) target: TeletextGenerationTarget,
    pub(super) expected_channel_id: Option<EntityId>,
}

/// Explicitly accept frozen originals, recompiling under a fresh operation bound.
/// Packages never run here. Current pending/selection/head/generation CAS is
/// repeated atomically after native validation. This cannot promote guide content
/// until current-role freshness is implemented; it is not an authoring restriction.
/// # Errors
/// Native/compiler/storage failures are redacted; typed rejections write nothing.
pub async fn accept_original_teletext_generation(
    application: &ApplicationServices,
    target: TeletextGenerationTarget,
    budget: TeletextDesignDocumentBudget,
    policy: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
) -> Result<M<AcceptedTeletextOutputCandidate>, NativeTeletextGenerationError> {
    check_deadline(deadline)?;
    let guard = super::teletext_work::begin(application, Some(deadline))
        .await
        .map_err(NativeTeletextDesignError::from)?;
    accept_original_teletext_generation_with_hold(
        application,
        TeletextGenerationAcceptanceTarget {
            target,
            expected_channel_id: None,
        },
        budget,
        policy,
        deadline,
        guard.hold_work(),
    )
    .await
}

/// Accept one exact static pending target within the controller's admission.
/// No guide-freshness or atomic repository fence is bypassed.
/// # Errors
/// Preserves existing native/CAS failures; route mismatch cannot mutate output.
pub(super) async fn accept_original_teletext_generation_with_hold(
    application: &ApplicationServices,
    target: TeletextGenerationAcceptanceTarget,
    budget: TeletextDesignDocumentBudget,
    policy: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
    hold: ersatzrs_core::locking::TeletextWorkHold,
) -> Result<M<AcceptedTeletextOutputCandidate>, NativeTeletextGenerationError> {
    check_deadline(deadline)?;
    let TeletextGenerationAcceptanceTarget {
        target,
        expected_channel_id,
    } = target;
    if expected_channel_id
        .is_some_and(|channel_id| channel_id <= 0 || target.request.channel_id != channel_id)
    {
        return Ok(M::Rejected(R::Publication(P::InvalidValues)));
    }
    let Some(design) = reload_original_teletext_design_revision_with_hold(
        application,
        target.request.design_id,
        target.request.revision,
        budget,
        policy,
        deadline,
        hold.clone(),
    )
    .await?
    else {
        return Ok(M::Rejected(R::Publication(P::MissingRevision)));
    };
    if expected_channel_id.is_some_and(|channel_id| design.selection().channel_id != channel_id) {
        return Ok(M::Rejected(R::Publication(P::InvalidValues)));
    }
    if design.digest() != target.request.digest {
        return Ok(M::Rejected(R::Publication(P::DigestConflict)));
    }
    if !frozen_original(&design) {
        return Ok(M::Rejected(R::GuideFreshnessRequired));
    }
    if design.encoded().is_none() {
        return Ok(M::Rejected(R::Publication(P::InvalidValues)));
    }
    let (design, artifact_digest) = fingerprint(
        design,
        TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
        deadline,
        hold.clone(),
    )
    .await?;
    let save = TeletextGenerationSave {
        request: target.request,
        expected_design_head: target.expected_design_head,
        expected_generation_id: target.expected_generation_id,
        selection: design.selection().clone(),
        artifact_version: TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION,
        artifact_digest,
    };
    let selection = save.selection.clone();
    let validation_digest = save.artifact_digest.clone();
    let validator = NativeGenerationConfirmation {
        design: &design,
        artifact_digest: &validation_digest,
        deadline,
    };
    let mutation = application
        .accept_teletext_generation(save, &validator, budget.max_serialized_bytes)
        .await?;
    drop(hold);
    Ok(match mutation {
        M::Accepted(generation) => M::Accepted(AcceptedTeletextOutputCandidate {
            generation,
            selection,
            guide: None,
            service: Arc::new(
                design
                    .into_encoded_service()
                    .ok_or(NativeTeletextGenerationError::ArtifactMismatch)?,
            ),
        }),
        M::Rejected(reason) => M::Rejected(reason),
    })
}

/// Recover only recorded selected output; pending requests are never consumed.
/// Recompile exact originals, compare the complete artifact, then recheck accepted
/// identity and effective channel selection in one fresh read snapshot. New draft
/// heads or pending requests do not change accepted output. No package runs.
/// # Errors
/// Missing state returns None; corrupt or changed native artifacts are errors.
pub async fn reload_accepted_teletext_generation(
    application: &ApplicationServices,
    channel_id: EntityId,
    budget: TeletextDesignDocumentBudget,
    policy: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
) -> Result<Option<AcceptedTeletextOutputCandidate>, NativeTeletextGenerationError> {
    let Some(prepared) =
        prepare_accepted_teletext_generation(application, channel_id, budget, policy, deadline)
            .await?
    else {
        return Ok(None);
    };
    prepared
        .confirm(application, budget.max_serialized_bytes, deadline)
        .await
}

/// Reconstruct one independent accepted Base artifact without runtime admission.
/// The actual native workers retain the existing bounded work holds; only a
/// later fresh confirmation can turn the private result into accepted output.
pub(crate) async fn prepare_accepted_teletext_generation(
    application: &ApplicationServices,
    channel_id: EntityId,
    budget: TeletextDesignDocumentBudget,
    policy: TeletextChannelDocumentEncodingPolicy,
    deadline: Instant,
) -> Result<Option<PreparedTeletextOutputCandidate>, NativeTeletextGenerationError> {
    check_deadline(deadline)?;
    // A viewer can arrive while a different channel is refreshing. Only
    // wait for its work slot, keeping the original playback deadline.
    let guard = super::teletext_work::begin_cached_confirmation(
        application,
        deadline,
        std::time::Duration::from_secs(1),
    )
    .await
    .map_err(NativeTeletextDesignError::from)?;
    let hold = guard.hold_work();
    let Some(generation) = application.accepted_teletext_generation(channel_id).await? else {
        return Ok(None);
    };
    if !matches!(
        generation.artifact_version,
        TELETEXT_GENERATION_ARTIFACT_VERSION | TELETEXT_LIFECYCLE_GENERATION_ARTIFACT_VERSION
    ) {
        return Err(NativeTeletextGenerationError::ArtifactMismatch);
    }
    let Some(design) = reload_original_teletext_design_revision_with_hold(
        application,
        generation.request.design_id,
        generation.request.revision,
        budget,
        policy,
        deadline,
        hold.clone(),
    )
    .await?
    else {
        return Err(NativeTeletextGenerationError::ArtifactMismatch);
    };
    if design.digest() != generation.request.digest || design.selection().channel_id != channel_id {
        return Err(NativeTeletextGenerationError::ArtifactMismatch);
    }
    if !frozen_original(&design) {
        return Err(NativeTeletextGenerationError::GuideFreshnessRequired);
    }
    let (design, actual) = fingerprint(design, generation.artifact_version, deadline, hold).await?;
    if actual != generation.artifact_digest {
        return Err(NativeTeletextGenerationError::ArtifactMismatch);
    }
    let selection = design.selection().clone();
    check_deadline(deadline)?;
    Ok(Some(PreparedTeletextOutputCandidate {
        generation,
        selection,
        guide: None,
        service: Arc::new(
            design
                .into_encoded_service()
                .ok_or(NativeTeletextGenerationError::ArtifactMismatch)?,
        ),
    }))
}
