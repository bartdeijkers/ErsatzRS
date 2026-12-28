//! Static original-draft authoring with one admission and immutable previews.
//! Configuration observations are optimistic fences, never publication tokens.

use std::{
    fmt::{self, Write as _},
    time::Instant,
};

use ersatzrs_app::{
    teletext_channel_documents::ChannelTeletextDocumentError,
    teletext_generations::TeletextGenerationStoreError,
    teletext_guide::SuppliedTeletextGuideContext,
    teletext_publications::{TeletextPublicationStoreError, TeletextPublicationValidationError},
    ApplicationServices,
};
use ersatzrs_core::repositories::{
    TeletextDesignMutation, TeletextGenerationMutation, TeletextGenerationRejection,
    TeletextPublicationMutation, TeletextPublicationRejection,
};
use ersatzrs_core::{
    locking::{TeletextWorkGuard, TeletextWorkHold},
    programme::ProgrammeClock,
};
use ersatzrs_domain::{
    validate_teletext_profile_values, TeletextChannelSelectionSnapshot, TeletextColourPixelOptions,
    TeletextEffectiveChannelSelectionSnapshot, TeletextFlashPhase, TeletextNavigationLink,
    TeletextPageAddress, TeletextProfileValue, TeletextPublicationRequest,
    TeletextResourceIdentity, TeletextSecretReferenceKind, MAX_TELETEXT_DESIGN_NAME_BYTES,
    TELETEXT_DESIGN_DOCUMENT_VERSION, TELETEXT_EFFECTIVE_DESIGN_DOCUMENT_VERSION,
};
use ersatzrs_ffmpeg::teletext::{
    TeletextAuthoredServiceEncodingFailure, TeletextCompiledDisplayPageEncodingFailure,
    TeletextComposedMainEncodingError, TeletextEncodingError, TeletextMainCompositionSource,
    TeletextNativeDefaultPageEncodingFailure, TeletextNormalizedMainProgramFailure, TeletextRaster,
};
use ersatzrs_time::{DateTime, Utc};
use sha2::{Digest, Sha256};

use super::teletext_channel_documents::{
    prepare_channel_teletext_document_candidate_with_hold, ChannelTeletextDocumentEncodingError,
    TeletextChannelDocumentPreparation,
};
use super::teletext_designs::{
    reload_original_teletext_design_revision_with_hold, request_original_publication_with_hold,
    save_original_teletext_design_candidate_with_hold, NativeTeletextDesignError,
    NativeTeletextPublicationError, RestoredOriginalTeletextDesign,
    TeletextOriginalPublicationTarget,
};
use super::teletext_generations::{
    accept_original_teletext_generation_with_hold, frozen_original, NativeTeletextGenerationError,
    TeletextGenerationAcceptanceTarget, TeletextGenerationTarget,
};
use super::teletext_preview::{project_teletext_preview, TeletextPreviewFailure};
use super::teletext_runtime_policy::{
    parse_native_teletext_authoring_input, parse_native_teletext_authoring_policy,
    NativeTeletextAuthoringPolicy, NATIVE_TELETEXT_AUTHORING_POLICY_SETTING,
};
use super::teletext_work::{self, TeletextWorkError};

pub(crate) mod atlas;
mod effective;
mod guide;
mod refresh;
pub(crate) use refresh::{
    observe_guide_refresh_seed_configuration_with_charge, GuideRefreshPreparationContext,
};
pub(super) use refresh::{prepare_baseline as prepare_guide_refresh_baseline, static_recipe};
mod metadata;
mod object_choices;
mod object_removals;
pub use crate::admin::server_fns::teletext_drafts::{
    TeletextMainCallChoiceObservation, TeletextObjectCallChoiceObservation,
    TeletextObjectChoicesObservation, TeletextObjectDefinitionChoiceObservation,
    TeletextObjectPageChoiceObservation, TeletextObjectPageRoleObservation,
};
mod scope;
pub use metadata::TeletextAuthoringPageMetadata;
pub use scope::{
    observe_effective_teletext_authoring_selection, TeletextAuthoringEffectiveObservation,
};

/// Draft preparation intent; stored revision versions independently determine
/// every preview/publication role and cannot be relabelled by a submitted form.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum TeletextAuthoringScope {
    #[default]
    Base,
    Effective,
}

enum AuthoringSelection {
    Base(TeletextChannelSelectionSnapshot),
    Effective(TeletextEffectiveChannelSelectionSnapshot),
}

/// No source/configuration strings enter operator error formatting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeletextAuthoringStatus {
    TimedOut,
    Busy,
    WorkConfiguration,
    Unavailable,
    MissingPolicy,
    InvalidPolicy,
    InvalidInput,
    ResourceLimit,
    GuideReadLimit(ersatzrs_core::repositories::GuideReadLimit),
    GuideSourceChanged,
    SelectionChanged,
    SelectionUnavailable,
    Off,
    MissingDesign,
    WrongChannel,
    InvalidPages,
    ProducerFailed,
    EncodingFailed,
    PreviewFailed,
    StorageFailed,
    WorkerFailed,
    /// At least one switched-on custom page cannot go out; the channel page
    /// names the reason per page (ADR 0120 amendment).
    CustomPagesBlocked,
}

/// Original numeric engine locations; no offending text or setting values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeletextAuthoringLocation {
    pub owner: Option<TeletextPageAddress>,
    pub resource: Option<TeletextResourceIdentity>,
    pub position: Option<(u16, u16)>,
    pub source: Option<TeletextMainCompositionSource>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeletextAuthoringError {
    pub status: TeletextAuthoringStatus,
    pub location: Option<TeletextAuthoringLocation>,
}
impl fmt::Display for TeletextAuthoringError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "teletext authoring {:?}", self.status)
    }
}
impl TeletextAuthoringError {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self.status {
            TeletextAuthoringStatus::TimedOut => "expired",
            TeletextAuthoringStatus::Busy => "busy",
            TeletextAuthoringStatus::MissingPolicy => "missing-policy",
            TeletextAuthoringStatus::InvalidPolicy => "invalid-policy",
            TeletextAuthoringStatus::InvalidInput => "invalid-input",
            TeletextAuthoringStatus::GuideSourceChanged
            | TeletextAuthoringStatus::SelectionChanged => "conflict",
            TeletextAuthoringStatus::Off => "off",
            TeletextAuthoringStatus::MissingDesign => "missing-design",
            TeletextAuthoringStatus::WrongChannel => "foreign-channel",
            TeletextAuthoringStatus::WorkerFailed => "worker",
            TeletextAuthoringStatus::PreviewFailed => "preview",
            TeletextAuthoringStatus::ResourceLimit | TeletextAuthoringStatus::GuideReadLimit(_) => {
                "limit"
            }
            TeletextAuthoringStatus::CustomPagesBlocked => "custom-pages",
            TeletextAuthoringStatus::InvalidPages
            | TeletextAuthoringStatus::ProducerFailed
            | TeletextAuthoringStatus::EncodingFailed => "encoding",
            _ => "unavailable",
        }
    }
}
impl std::error::Error for TeletextAuthoringError {}
fn failure(status: TeletextAuthoringStatus) -> TeletextAuthoringError {
    TeletextAuthoringError {
        status,
        location: None,
    }
}

/// Checked at submission, then rechecked inside the existing invocation path.
/// Deliberately no Debug: names, input bytes and observation are private data.
pub struct TeletextAuthoringPrepare {
    pub scope: TeletextAuthoringScope,
    pub channel_id: i64,
    pub selection_digest: String,
    pub input_json: String,
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeletextAuthoringIdentity {
    pub channel_id: i64,
    pub design_id: i64,
    pub revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeletextAuthoringPreviewRequest {
    pub channel_id: i64,
    pub design_id: i64,
    pub revision: i64,
    pub owner: Option<TeletextPageAddress>,
}

/// The raster owns its located diagnostics; navigation is copied only after
/// native preview admission from the same exact compiled original service.
pub struct TeletextAuthoringPreview {
    pub identity: TeletextAuthoringIdentity,
    digest: String,
    static_original: bool,
    guide_original: bool,
    selection: AuthoringSelection,
    publication: Option<TeletextAuthoringPublicationObservation>,
    pub(crate) hits: crate::admin::server_fns::teletext_atlas::AtlasHitMap,
    raster: Option<TeletextRaster>,
    navigation: Vec<TeletextNavigationLink>,
    pages: Vec<TeletextPageAddress>,
    resource_objects: Vec<ersatzrs_domain::TeletextObjectIdentity>,
    removable_resource_objects: Vec<ersatzrs_domain::TeletextObjectIdentity>,
    object_resources: Vec<TeletextResourceIdentity>,
    object_choices: TeletextObjectChoicesObservation,
    authoring: Vec<TeletextAuthoringPageMetadata>,
    hold: TeletextWorkHold,
    deadline: Instant,
}
impl TeletextAuthoringPreview {
    /// Missing observation means unavailable metadata, never absent pointers.
    #[must_use]
    pub const fn publication(&self) -> Option<&TeletextAuthoringPublicationObservation> {
        self.publication.as_ref()
    }
    #[must_use]
    pub const fn raster(&self) -> Option<&TeletextRaster> {
        self.raster.as_ref()
    }
    #[must_use]
    pub const fn is_absent(&self) -> bool {
        self.raster.is_none()
    }
    #[must_use]
    pub const fn scope(&self) -> TeletextAuthoringScope {
        match &self.selection {
            AuthoringSelection::Base(_) => TeletextAuthoringScope::Base,
            AuthoringSelection::Effective(_) => TeletextAuthoringScope::Effective,
        }
    }
    #[must_use]
    pub const fn valid_until(&self) -> Option<DateTime<Utc>> {
        match &self.selection {
            AuthoringSelection::Base(_) => None,
            AuthoringSelection::Effective(selection) => selection.valid_until,
        }
    }
    #[must_use]
    pub fn navigation(&self) -> &[TeletextNavigationLink] {
        &self.navigation
    }
    #[must_use]
    pub fn pages(&self) -> &[TeletextPageAddress] {
        &self.pages
    }
    /// Bounded checked resource identities; these observations grant no edit authority.
    #[must_use]
    pub fn resource_objects(&self) -> &[ersatzrs_domain::TeletextObjectIdentity] {
        &self.resource_objects
    }
    /// Unused added definitions in this historical preview, never removal authority.
    #[must_use]
    pub fn removable_resource_objects(&self) -> &[ersatzrs_domain::TeletextObjectIdentity] {
        &self.removable_resource_objects
    }
    /// Retained POP/GPOP and DRCS/GDRCS banks, including empty object companions.
    /// Observation establishes neither addition nor publication authority.
    #[must_use]
    pub fn object_resources(&self) -> &[TeletextResourceIdentity] {
        &self.object_resources
    }
    /// Complete native selected-role, resource-call and definition observations.
    /// These values are descriptive; mutations independently authenticate fresh receipts.
    #[must_use]
    pub const fn object_choices(&self) -> &TeletextObjectChoicesObservation {
        &self.object_choices
    }
    /// Selected-owner declarations from the immutable original producer, never
    /// current package/profile state or imported permission authority.
    #[must_use]
    pub fn authoring(&self) -> &[TeletextAuthoringPageMetadata] {
        &self.authoring
    }
    /// Project this owned raster off async workers under its original admission.
    /// The host callback must enforce its own derived output-storage limits.
    /// # Errors
    /// Preserves typed callback failures and rejects expiry or a failed worker.
    pub async fn project<T: Send + 'static>(
        self,
        projection: impl FnOnce(&Self) -> Result<T, TeletextAuthoringError> + Send + 'static,
    ) -> Result<T, TeletextAuthoringError> {
        let deadline = self.deadline;
        teletext_work::spawn_blocking(self.hold.clone(), move || {
            check_deadline(deadline)?;
            let output = projection(&self)?;
            check_deadline(deadline)?;
            Ok(output)
        })
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))?
    }
}
impl fmt::Debug for TeletextAuthoringPreview {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TeletextAuthoringPreview")
            .field("identity", &self.identity)
            .field("owner", &self.raster.as_ref().map(TeletextRaster::owner))
            .field("width", &self.raster.as_ref().map(TeletextRaster::width))
            .field("scope", &self.scope())
            .field("valid_until", &self.valid_until())
            .field("pages", &self.pages.len())
            .field(
                "diagnostics",
                &self
                    .raster
                    .as_ref()
                    .map(|raster| raster.diagnostics().len()),
            )
            .finish_non_exhaustive()
    }
}

/// An admitted save is retained even if its subsequent preview cannot finish.
/// Retrying a failed preview must use this exact identity, not create a new draft.
#[derive(Debug)]
pub struct TeletextAuthoringSaved {
    pub identity: TeletextAuthoringIdentity,
    pub preview: Result<TeletextAuthoringPreview, TeletextAuthoringError>,
}

/// Optimistic publication metadata; no read field grants mutation authority.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TeletextAuthoringPublicationState {
    Unrequested,
    Pending,
    Selected,
    Unavailable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeletextAuthoringPublicationObservation {
    pub digest: String,
    pub current_design_head: i64,
    pub current_pending_id: Option<i64>,
    pub current_accepted_id: Option<i64>,
    pub state: TeletextAuthoringPublicationState,
    pub can_request: bool,
    pub can_publish: bool,
    pub replaces_pending: bool,
}

/// Exact immutable target plus the rendered head and pending-pointer fences.
/// Requesting intent cannot change the independent accepted pointer.
#[derive(Clone, PartialEq, Eq)]
pub struct TeletextAuthoringPublicationTarget {
    pub identity: TeletextAuthoringIdentity,
    pub digest: String,
    pub expected_design_head: i64,
    pub expected_request_id: Option<i64>,
}
impl TeletextAuthoringPublicationTarget {
    fn validate(&self) -> Result<(), TeletextAuthoringError> {
        if self.identity.channel_id <= 0
            || self.identity.design_id <= 0
            || self.identity.revision <= 0
            || self.expected_design_head <= 0
            || self.expected_request_id.is_some_and(|id| id <= 0)
            || self.digest.len() != 64
            || !self
                .digest
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(failure(TeletextAuthoringStatus::InvalidInput));
        }
        Ok(())
    }
}

/// Publish alone carries the independently observed accepted-pointer fence.
pub struct TeletextAuthoringPublishTarget {
    pub publication: TeletextAuthoringPublicationTarget,
    pub expected_generation_id: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeletextAuthoringPending {
    pub identity: TeletextAuthoringIdentity,
    pub request_id: i64,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeletextAuthoringSelected {
    pub identity: TeletextAuthoringIdentity,
    pub request_id: i64,
    pub generation_id: i64,
}

/// Create pending intent for an exact static original; selected output is unchanged.
/// No package runs, and submitted head/pending fences are never recaptured.
/// # Errors
/// Preserves located native failures and rejects stale fences without mutation.
pub async fn request_static_teletext_publication(
    application: &ApplicationServices,
    target: TeletextAuthoringPublicationTarget,
    deadline: Instant,
) -> Result<TeletextAuthoringPending, TeletextAuthoringError> {
    target.validate()?;
    let operation = Operation::begin(application, deadline).await?;
    Box::pin(request_publication_with_operation(
        application,
        target,
        &operation,
        false,
    ))
    .await
}

/// Request the exact saved original under its stored static or source-bound role.
/// Guide policy permits historical source checking, never live output by itself.
/// No producer runs and no submitted field can choose the native authority role.
/// # Errors
/// Preserves source, native, owner and CAS rejection without writing a draft.
pub async fn request_teletext_publication(
    state: &super::state::AppState,
    target: TeletextAuthoringPublicationTarget,
    deadline: Instant,
) -> Result<TeletextAuthoringPending, TeletextAuthoringError> {
    target.validate()?;
    let operation = Operation::begin(&state.application, deadline).await?;
    Box::pin(request_publication_with_operation(
        &state.application,
        target,
        &operation,
        true,
    ))
    .await
}

async fn request_publication_with_operation(
    application: &ApplicationServices,
    target: TeletextAuthoringPublicationTarget,
    operation: &Operation,
    allow_source: bool,
) -> Result<TeletextAuthoringPending, TeletextAuthoringError> {
    let (scope, source_bound) = if allow_source {
        stored_publication_role(application, target.identity, operation).await?
    } else {
        (
            stored_scope(application, target.identity, operation).await?,
            false,
        )
    };
    let source_limits = source_bound
        .then_some(operation.policy.guide_limits)
        .flatten();
    if source_bound && source_limits.is_none() {
        return Err(failure(TeletextAuthoringStatus::SelectionUnavailable));
    }
    if scope == TeletextAuthoringScope::Effective {
        return if source_bound {
            effective::request_guide_publication(application, target, operation).await
        } else {
            effective::request_publication(application, target, operation).await
        };
    }
    let identity = target.identity;
    let mutation = request_original_publication_with_hold(
        application,
        TeletextOriginalPublicationTarget {
            design_id: identity.design_id,
            revision: identity.revision,
            expected_digest: target.digest,
            expected_design_head: target.expected_design_head,
            expected_request_id: target.expected_request_id,
            expected_channel_id: Some(identity.channel_id),
            require_static_original: !source_bound,
        },
        operation.policy.design,
        operation.policy.reload_encoding_policy(),
        source_limits,
        operation.deadline,
        operation.guard.hold_work(),
    )
    .await
    .map_err(publication_error)?;
    match mutation {
        TeletextPublicationMutation::Requested(requested) => Ok(TeletextAuthoringPending {
            identity,
            request_id: requested.request().id,
        }),
        TeletextPublicationMutation::Rejected(reason) => Err(publication_rejection(reason)),
    }
}

/// Explicitly select exact pending output for compatible consumers.
/// Version-2 live output may adopt it at its existing safe boundary; this
/// metadata selection does not acknowledge application by any stream.
/// # Errors
/// Rejects pending/accepted/head/selection races using existing atomic acceptance.
pub async fn publish_static_teletext_generation(
    application: &ApplicationServices,
    target: TeletextAuthoringPublishTarget,
    deadline: Instant,
) -> Result<TeletextAuthoringSelected, TeletextAuthoringError> {
    target.publication.validate()?;
    if target.expected_generation_id.is_some_and(|id| id <= 0)
        || target.publication.expected_request_id.is_none()
    {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    let operation = Operation::begin(application, deadline).await?;
    Box::pin(publish_generation_with_operation(
        application,
        None,
        target,
        &operation,
    ))
    .await
}

/// Explicitly accept the exact pending original under its stored publication role.
/// A guide uses fresh native/source qualification; no producer runs or rewrites
/// the previewed revision, generation inputs, template or page content.
/// # Errors
/// Rejects missing guide policy, expired proof and every independent CAS fence.
pub async fn publish_teletext_generation(
    state: &super::state::AppState,
    target: TeletextAuthoringPublishTarget,
    deadline: Instant,
) -> Result<TeletextAuthoringSelected, TeletextAuthoringError> {
    target.publication.validate()?;
    if target.expected_generation_id.is_some_and(|id| id <= 0)
        || target.publication.expected_request_id.is_none()
    {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    let operation = Operation::begin(&state.application, deadline).await?;
    Box::pin(publish_generation_with_operation(
        &state.application,
        Some(state),
        target,
        &operation,
    ))
    .await
}

async fn publish_generation_with_operation(
    application: &ApplicationServices,
    state: Option<&super::state::AppState>,
    target: TeletextAuthoringPublishTarget,
    operation: &Operation,
) -> Result<TeletextAuthoringSelected, TeletextAuthoringError> {
    let (scope, source_bound) = if state.is_some() {
        stored_publication_role(application, target.publication.identity, operation).await?
    } else {
        (
            stored_scope(application, target.publication.identity, operation).await?,
            false,
        )
    };
    if source_bound && operation.policy.guide_limits.is_none() {
        return Err(failure(TeletextAuthoringStatus::SelectionUnavailable));
    }
    if scope == TeletextAuthoringScope::Effective {
        return if let Some(state) = state.filter(|_| source_bound) {
            effective::publish_guide_generation(state, target, operation).await
        } else {
            effective::publish_generation(application, target, operation).await
        };
    }
    let publication = target.publication;
    let request = before(
        operation.deadline,
        application.teletext_publication_request(publication.identity.channel_id),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?
    .filter(|request| Some(request.id) == publication.expected_request_id)
    .ok_or_else(|| failure(TeletextAuthoringStatus::SelectionChanged))?;
    if !matches_original(&request, publication.identity, &publication.digest) {
        return Err(failure(TeletextAuthoringStatus::SelectionChanged));
    }
    let acceptance = TeletextGenerationAcceptanceTarget {
        target: TeletextGenerationTarget {
            request,
            expected_design_head: publication.expected_design_head,
            expected_generation_id: target.expected_generation_id,
        },
        expected_channel_id: Some(publication.identity.channel_id),
    };
    let mutation = if let Some(state) = state.filter(|_| source_bound) {
        super::teletext_guide_generations::accept_original_guide_teletext_generation_with_hold(
            guide_generation_context(state, operation)?,
            acceptance,
        )
        .await
    } else {
        accept_original_teletext_generation_with_hold(
            application,
            acceptance,
            operation.policy.design,
            operation.policy.reload_encoding_policy(),
            operation.deadline,
            operation.guard.hold_work(),
        )
        .await
    }
    .map_err(generation_error)?;
    match mutation {
        TeletextGenerationMutation::Accepted(accepted) => Ok(TeletextAuthoringSelected {
            identity: publication.identity,
            request_id: accepted.generation().request.id,
            generation_id: accepted.generation().id,
        }),
        TeletextGenerationMutation::Rejected(reason) => Err(match reason {
            TeletextGenerationRejection::Publication(reason) => publication_rejection(reason),
            TeletextGenerationRejection::GuideFreshnessRequired => {
                failure(TeletextAuthoringStatus::SelectionUnavailable)
            }
            TeletextGenerationRejection::GenerationConflict
            | TeletextGenerationRejection::AlreadyAccepted => {
                failure(TeletextAuthoringStatus::SelectionChanged)
            }
        }),
    }
}

fn guide_generation_context<'a>(
    state: &'a super::state::AppState,
    operation: &Operation,
) -> Result<super::teletext_guide_generations::GuideGenerationContext<'a>, TeletextAuthoringError> {
    Ok(super::teletext_guide_generations::GuideGenerationContext {
        application: &state.application,
        pool: &state.pool,
        budget: operation.policy.design,
        encoding: operation.policy.reload_encoding_policy(),
        limits: operation
            .policy
            .guide_limits
            .ok_or_else(|| failure(TeletextAuthoringStatus::SelectionUnavailable))?,
        deadline: operation.deadline,
        hold: operation.guard.hold_work(),
    })
}

fn matches_original(
    request: &TeletextPublicationRequest,
    identity: TeletextAuthoringIdentity,
    digest: &str,
) -> bool {
    request.channel_id == identity.channel_id
        && request.design_id == identity.design_id
        && request.revision == identity.revision
        && request.digest == digest
}

async fn publication_observation(
    application: &ApplicationServices,
    preview: &TeletextAuthoringPreview,
    deadline: Instant,
) -> Result<TeletextAuthoringPublicationObservation, TeletextAuthoringError> {
    let head = before(
        deadline,
        application.teletext_design_head(preview.identity.design_id),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?
    .ok_or_else(|| failure(TeletextAuthoringStatus::MissingDesign))?;
    let pending = before(deadline, async {
        match preview.scope() {
            TeletextAuthoringScope::Base => {
                application
                    .teletext_publication_request(preview.identity.channel_id)
                    .await
            }
            TeletextAuthoringScope::Effective => {
                application
                    .effective_teletext_publication_request(preview.identity.channel_id)
                    .await
            }
        }
    })
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?;
    let accepted = before(deadline, async {
        match preview.scope() {
            TeletextAuthoringScope::Base => {
                application
                    .accepted_teletext_generation(preview.identity.channel_id)
                    .await
            }
            TeletextAuthoringScope::Effective => {
                application
                    .effective_teletext_accepted_generation(preview.identity.channel_id)
                    .await
            }
        }
    })
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?;
    let selection_current = preview_selection_current(application, preview, deadline).await?;
    let pending_matches = pending
        .as_ref()
        .is_some_and(|request| matches_original(request, preview.identity, &preview.digest));
    let selected = accepted.as_ref().is_some_and(|generation| {
        matches_original(&generation.request, preview.identity, &preview.digest)
    });
    let already_accepted_request = pending.as_ref().is_some_and(|request| {
        accepted
            .as_ref()
            .is_some_and(|generation| &generation.request == request)
    });
    let eligible =
        (preview.static_original || preview.guide_original) && !head.deleted && selection_current;
    let state = if !selection_current {
        TeletextAuthoringPublicationState::Unavailable
    } else if selected {
        TeletextAuthoringPublicationState::Selected
    } else if pending_matches {
        TeletextAuthoringPublicationState::Pending
    } else if eligible {
        TeletextAuthoringPublicationState::Unrequested
    } else {
        TeletextAuthoringPublicationState::Unavailable
    };
    Ok(TeletextAuthoringPublicationObservation {
        digest: preview.digest.clone(),
        current_design_head: head.revision,
        current_pending_id: pending.as_ref().map(|request| request.id),
        current_accepted_id: accepted.as_ref().map(|generation| generation.id),
        state,
        can_request: eligible && !pending_matches,
        can_publish: eligible && pending_matches && !already_accepted_request,
        replaces_pending: pending.is_some() && !pending_matches,
    })
}

async fn preview_selection_current(
    application: &ApplicationServices,
    preview: &TeletextAuthoringPreview,
    deadline: Instant,
) -> Result<bool, TeletextAuthoringError> {
    Ok(match &preview.selection {
        AuthoringSelection::Base(selection) => match before(
            deadline,
            application.observe_channel_teletext_document_selection(preview.identity.channel_id),
        )
        .await?
        {
            Ok(current) => current == *selection,
            Err(ChannelTeletextDocumentError::SelectionRejected(_)) => false,
            Err(_) => return Err(failure(TeletextAuthoringStatus::StorageFailed)),
        },
        AuthoringSelection::Effective(selection) => match before(
            deadline,
            application.observe_effective_channel_teletext_selection(
                preview.identity.channel_id,
                Utc::now(),
            ),
        )
        .await?
        {
            Ok(ersatzrs_core::repositories::TeletextProfileMutation::Saved(current)) => {
                current == *selection && current.valid_until.is_some_and(|until| until > Utc::now())
            }
            Ok(ersatzrs_core::repositories::TeletextProfileMutation::Rejected(_)) => false,
            Err(_) => return Err(failure(TeletextAuthoringStatus::StorageFailed)),
        },
    })
}

fn publication_rejection(reason: TeletextPublicationRejection) -> TeletextAuthoringError {
    failure(match reason {
        TeletextPublicationRejection::InvalidValues => TeletextAuthoringStatus::InvalidInput,
        TeletextPublicationRejection::MissingDesign
        | TeletextPublicationRejection::MissingRevision => TeletextAuthoringStatus::MissingDesign,
        TeletextPublicationRejection::DesignConflict
        | TeletextPublicationRejection::DigestConflict
        | TeletextPublicationRejection::SelectionChanged
        | TeletextPublicationRejection::RequestConflict
        | TeletextPublicationRejection::DeletedDesign => TeletextAuthoringStatus::SelectionChanged,
        TeletextPublicationRejection::GuideTimedOut => TeletextAuthoringStatus::TimedOut,
        _ => TeletextAuthoringStatus::SelectionUnavailable,
    })
}
fn publication_error(error: NativeTeletextPublicationError) -> TeletextAuthoringError {
    match error {
        NativeTeletextPublicationError::Design(error) => design_error(error),
        NativeTeletextPublicationError::Request(TeletextPublicationStoreError::Validation(
            TeletextPublicationValidationError::TimedOut,
        )) => failure(TeletextAuthoringStatus::TimedOut),
        NativeTeletextPublicationError::Request(TeletextPublicationStoreError::Validation(
            TeletextPublicationValidationError::Association,
        )) => failure(TeletextAuthoringStatus::SelectionChanged),
        NativeTeletextPublicationError::Request(_) => {
            failure(TeletextAuthoringStatus::StorageFailed)
        }
    }
}
pub(super) fn generation_error(error: NativeTeletextGenerationError) -> TeletextAuthoringError {
    match error {
        NativeTeletextGenerationError::Design(error) => design_error(error),
        NativeTeletextGenerationError::Storage(TeletextGenerationStoreError::Validation(
            TeletextPublicationValidationError::TimedOut,
        )) => failure(TeletextAuthoringStatus::TimedOut),
        NativeTeletextGenerationError::Storage(TeletextGenerationStoreError::Validation(
            TeletextPublicationValidationError::Association,
        ))
        | NativeTeletextGenerationError::ArtifactMismatch => {
            failure(TeletextAuthoringStatus::SelectionChanged)
        }
        NativeTeletextGenerationError::Storage(_) => {
            failure(TeletextAuthoringStatus::StorageFailed)
        }
        NativeTeletextGenerationError::GuideFreshnessRequired => {
            failure(TeletextAuthoringStatus::SelectionUnavailable)
        }
        NativeTeletextGenerationError::WorkerFailed => {
            failure(TeletextAuthoringStatus::WorkerFailed)
        }
        NativeTeletextGenerationError::ResourceLifecycle(error) => failure(
            if matches!(
                error,
                ersatzrs_ffmpeg::teletext::TeletextResourceLifecycleError::TimedOut
            ) {
                TeletextAuthoringStatus::TimedOut
            } else {
                TeletextAuthoringStatus::EncodingFailed
            },
        ),
    }
}

struct Operation {
    deadline: Instant,
    guard: TeletextWorkGuard,
    policy: NativeTeletextAuthoringPolicy,
}
impl Operation {
    async fn begin(
        application: &ApplicationServices,
        deadline: Instant,
    ) -> Result<Self, TeletextAuthoringError> {
        let started = Instant::now();
        check_deadline(deadline)?;
        let guard = teletext_work::begin(application, Some(deadline))
            .await
            .map_err(|error| work_error(&error))?;
        let raw = before(
            deadline,
            application.get_optional_setting(NATIVE_TELETEXT_AUTHORING_POLICY_SETTING),
        )
        .await?
        .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))?
        .ok_or_else(|| failure(TeletextAuthoringStatus::MissingPolicy))?;
        let policy = parse_native_teletext_authoring_policy(&raw)
            .map_err(|_| failure(TeletextAuthoringStatus::InvalidPolicy))?;
        let deadline = deadline.min(
            started
                .checked_add(policy.operation_timeout)
                .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidPolicy))?,
        );
        check_deadline(deadline)?;
        Ok(Self {
            deadline,
            guard,
            policy,
        })
    }
}

/// Render a single library sheet with the channel compiler. This preview has no
/// channel selection, invokes no add-on and never creates a revision or receipt.
pub(crate) async fn preview_element_body(
    application: &ApplicationServices,
    page: ersatzrs_domain::TeletextCustomPageWire,
) -> Option<String> {
    use ersatzrs_app::teletext_profile_documents::TeletextProfileDocument;
    use ersatzrs_domain::{
        TeletextCustomPagesDocument, TeletextCustomPagesWire, TELETEXT_CUSTOM_PAGES_SCHEMA,
    };
    let deadline = Instant::now() + std::time::Duration::from_secs(5);
    let operation = Operation::begin(application, deadline).await.ok()?;
    let deadline = operation.deadline;
    let policy = operation.policy.reload_encoding_policy();
    let budget = operation.policy.preview;
    let image = teletext_work::spawn_blocking(operation.guard.hold_work(), move || {
        let document = TeletextCustomPagesDocument::from_wire(
            TeletextCustomPagesWire {
                schema: TELETEXT_CUSTOM_PAGES_SCHEMA.into(),
                generation: "preview".into(),
                pages: vec![page],
            },
            "preview",
        )
        .ok()?;
        let owner = document.draft().pages.first()?.address;
        let compiled = super::teletext_channel_documents::encode_original_producer_documents(
            Some(0),
            vec![TeletextProfileDocument::CustomPages(Box::new(document))],
            Vec::new(),
            deadline,
            Some(policy.v1_region),
            policy,
        )
        .ok()?;
        let (raster, ..) = render_service(compiled.encoded.as_ref()?, owner, budget).ok()?;
        crate::admin::server_fns::teletext_drafts::raster_image(&raster).ok()
    })
    .await
    .ok()??;
    (Instant::now() < deadline).then_some(image)
}

/// Render one opaque full-enabled-membership fence without producer invocation.
/// Raw unresolved settings are framed into the digest, never returned to HTML.
/// # Errors
/// Rejects unavailable policy/storage, limits, Off, invalid configuration or expiry.
pub async fn observe_teletext_authoring_selection(
    application: &ApplicationServices,
    channel_id: i64,
    deadline: Instant,
) -> Result<String, TeletextAuthoringError> {
    let operation = Operation::begin(application, deadline).await?;
    let selection = observed_selection(application, channel_id, operation.deadline).await?;
    let maximum = operation.policy.maximum_producers();
    teletext_work::spawn_blocking(operation.guard.hold_work(), move || {
        selection_digest(&selection, maximum, operation.deadline)
    })
    .await
    .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))?
}

/// Display eligibility only; submission rereads the complete trusted policy.
/// Missing/invalid guide configuration never disables static authoring or Off.
pub(crate) async fn guide_preparation_configured(application: &ApplicationServices) -> bool {
    application
        .get_optional_setting(NATIVE_TELETEXT_AUTHORING_POLICY_SETTING)
        .await
        .ok()
        .flatten()
        .and_then(|raw| parse_native_teletext_authoring_policy(&raw).ok())
        .is_some_and(|policy| policy.guide_limits.is_some())
}

/// Invoke explicitly selected installed profiles with channels:[], validate,
/// save NEW immutable originals and recompile/render that exact stored revision.
/// One hold covers policy I/O, every native stage and the joined raster worker.
/// Saving grants no publication, package activation or settings authority.
/// # Errors
/// Pre-save failures return no draft; post-save failures retain its identity.
pub async fn prepare_static_teletext_design(
    application: &ApplicationServices,
    request: TeletextAuthoringPrepare,
    deadline: Instant,
) -> Result<TeletextAuthoringSaved, TeletextAuthoringError> {
    // Keep the optional guide state machine out of existing static callers'
    // async frames. This owns no task or additional admission.
    Box::pin(prepare_design_inner(application, None, request, deadline)).await
}

/// Prepare a native admin draft, optionally from explicitly selected SQL guide
/// channels under versioned policy/input. Saving never selects live output.
/// # Errors
/// Preserves admission, configuration, source, encoding and storage fences.
pub async fn prepare_teletext_design(
    state: &super::state::AppState,
    request: TeletextAuthoringPrepare,
    deadline: Instant,
) -> Result<TeletextAuthoringSaved, TeletextAuthoringError> {
    Box::pin(prepare_design_inner(
        &state.application,
        Some(&state.pool),
        request,
        deadline,
    ))
    .await
}

/// A selected jukebox producer reads the output channel even when the TV guide is off.
async fn requires_source_capture(
    pool: Option<&ersatzrs_infra::db::DbPool>,
    input: Option<&super::teletext_runtime_policy::NativeTeletextAuthoringInput>,
    deadline: Instant,
) -> Result<bool, TeletextAuthoringError> {
    let Some(input) = input else {
        return Ok(false);
    };
    let guide = input.guide_channel_ids();
    if guide.is_some_and(|ids| !ids.is_empty()) {
        return Ok(true);
    }
    let bound = if let Some(pool) = pool {
        before(deadline, async {
            let mut connection = pool
                .acquire()
                .await
                .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))?;
            ersatzrs_infra::jukebox_viewer::teletext_source(
                &mut connection,
                input.channel_id(),
                Utc::now(),
            )
            .await
            .map(|source| source.is_some())
            .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))
        })
        .await??
    } else {
        false
    };
    if guide.is_some() && !bound {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    Ok(bound)
}

async fn prepare_design_inner(
    application: &ApplicationServices,
    pool: Option<&ersatzrs_infra::db::DbPool>,
    request: TeletextAuthoringPrepare,
    deadline: Instant,
) -> Result<TeletextAuthoringSaved, TeletextAuthoringError> {
    check_deadline(deadline)?;
    // The repository's existing design-name rule allows line breaks. The
    // stricter profile-name rule would silently reject previously valid names.
    if request.name.trim().is_empty()
        || request.name.len() > MAX_TELETEXT_DESIGN_NAME_BYTES
        || request.name.contains('\0')
    {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    let operation = Operation::begin(application, deadline).await?;
    if request.scope == TeletextAuthoringScope::Effective {
        return effective::prepare_design(application, request, &operation, pool).await;
    }
    let input = parse_native_teletext_authoring_input(&request.input_json, &operation.policy)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    if request.channel_id <= 0 || input.channel_id() != request.channel_id {
        return Err(failure(TeletextAuthoringStatus::WrongChannel));
    }
    let owner = input.entry();
    let selection = observed_selection(application, request.channel_id, operation.deadline).await?;
    let selection = checked_selection(selection, &request.selection_digest, &operation).await?;
    Box::pin(check_custom_pages(
        application,
        &selection,
        input.page_layout.as_deref(),
    ))
    .await?;
    let candidate = if requires_source_capture(pool, Some(&input), operation.deadline).await? {
        guide::prepare_base(
            application,
            pool.ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?,
            &input,
            &selection,
            &operation,
        )
        .await?
    } else {
        prepare_static_candidate(application, &input, &selection, &operation).await?
    };
    if candidate.encoded().is_none() {
        return Err(failure(TeletextAuthoringStatus::Off));
    }
    let saved = save_original_teletext_design_candidate_with_hold(
        application,
        request.name,
        None,
        candidate,
        operation.policy.design,
        operation.deadline,
        operation.guard.hold_work(),
    )
    .await
    .map_err(design_error)?;
    let TeletextDesignMutation::Saved(saved) = saved else {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    };
    let identity = TeletextAuthoringIdentity {
        channel_id: request.channel_id,
        design_id: saved.head().id,
        revision: saved.head().revision,
    };
    // The complete preparation candidate is no longer needed while historical
    // reload builds its independently checked model. Keep only durable identity.
    drop(saved);
    let preview = preview_with_operation(
        application,
        TeletextAuthoringPreviewRequest {
            channel_id: identity.channel_id,
            design_id: identity.design_id,
            revision: identity.revision,
            owner: Some(owner),
        },
        &operation,
    )
    .await;
    Ok(TeletextAuthoringSaved { identity, preview })
}

/// Name the blocked custom pages before any producer runs, so Check reports
/// the per-page reasons the channel page shows instead of a producer failure.
async fn check_custom_pages(
    application: &ApplicationServices,
    selection: &TeletextChannelSelectionSnapshot,
    guide_layout: Option<&str>,
) -> Result<(), TeletextAuthoringError> {
    if !selection
        .bindings
        .iter()
        .any(|binding| ersatzrs_domain::is_teletext_custom_pages_producer(&binding.addon_id))
    {
        return Ok(());
    }
    let plan = application
        .plan_teletext_custom_pages_with_layout(selection.channel_id, Utc::now(), guide_layout)
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))?;
    if plan.is_ready() {
        Ok(())
    } else {
        Err(failure(TeletextAuthoringStatus::CustomPagesBlocked))
    }
}

async fn prepare_static_candidate(
    application: &ApplicationServices,
    input: &super::teletext_runtime_policy::NativeTeletextAuthoringInput,
    selection: &TeletextChannelSelectionSnapshot,
    operation: &Operation,
) -> Result<
    super::teletext_channel_documents::EncodedChannelTeletextDocumentCandidate,
    TeletextAuthoringError,
> {
    let locale_raw = before(
        operation.deadline,
        application.get_optional_setting("pages.language"),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))?;
    let locale = super::teletext_guide::resolve_locale(locale_raw.as_deref())
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    let clock =
        ProgrammeClock::system().map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    let timezone = clock
        .iana_name()
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?;
    let locales = super::teletext_guide::supported_locales();
    let generation = uuid::Uuid::new_v4().to_string();
    let context = SuppliedTeletextGuideContext {
        page_layout: None,
        generation: &generation,
        locale,
        supported_locales: &locales,
        timezone,
        captured_at: Utc::now(),
        channels: &[],
    };
    let policy = operation
        .policy
        .encoding_policy(input)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    prepare_channel_teletext_document_candidate_with_hold(
        application,
        input.channel_id(),
        Some(input.entry_addon_id()),
        TeletextChannelDocumentPreparation {
            context: &context,
            expected_selection: Some(selection),
            custom_page_source:
                ersatzrs_app::teletext_channel_documents::TeletextCustomPageSource::Current,
            deadline: operation.deadline,
        },
        policy,
        operation.guard.hold_work(),
    )
    .await
    .map_err(channel_error)
}

/// Recompile a historical immutable revision without invoking any package.
/// Exact channel and page/subcode are checked; no first-page fallback exists.
/// # Errors
/// Rejects policy, ownership, missing revisions, bounds, worker or render failures.
pub async fn preview_original_teletext_design(
    application: &ApplicationServices,
    request: TeletextAuthoringPreviewRequest,
    deadline: Instant,
) -> Result<TeletextAuthoringPreview, TeletextAuthoringError> {
    let operation = Operation::begin(application, deadline).await?;
    preview_with_operation(application, request, &operation).await
}

async fn preview_with_operation(
    application: &ApplicationServices,
    request: TeletextAuthoringPreviewRequest,
    operation: &Operation,
) -> Result<TeletextAuthoringPreview, TeletextAuthoringError> {
    if request.channel_id <= 0 || request.design_id <= 0 || request.revision <= 0 {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    check_deadline(operation.deadline)?;
    if stored_scope(
        application,
        TeletextAuthoringIdentity {
            channel_id: request.channel_id,
            design_id: request.design_id,
            revision: request.revision,
        },
        operation,
    )
    .await?
        == TeletextAuthoringScope::Effective
    {
        let preview = effective::preview_design(application, request, operation).await?;
        return finish_preview_observation(
            application,
            preview,
            operation.deadline,
            operation.policy.guide_limits.is_some(),
        )
        .await;
    }
    let restored = reload_original_teletext_design_revision_with_hold(
        application,
        request.design_id,
        request.revision,
        operation.policy.design,
        operation.policy.reload_encoding_policy(),
        operation.deadline,
        operation.guard.hold_work(),
    )
    .await
    .map_err(design_error)?
    .ok_or_else(|| failure(TeletextAuthoringStatus::MissingDesign))?;
    if restored.selection().channel_id != request.channel_id {
        return Err(failure(TeletextAuthoringStatus::WrongChannel));
    }
    let budget = operation.policy.preview;
    let deadline = operation.deadline;
    let hold = operation.guard.hold_work();
    let preview = teletext_work::spawn_blocking(hold.clone(), move || {
        render_original(&restored, request, budget, deadline, hold)
    })
    .await
    .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))??;
    finish_preview_observation(
        application,
        preview,
        deadline,
        operation.policy.guide_limits.is_some(),
    )
    .await
}

async fn finish_preview_observation(
    application: &ApplicationServices,
    mut preview: TeletextAuthoringPreview,
    deadline: Instant,
    guide_enabled: bool,
) -> Result<TeletextAuthoringPreview, TeletextAuthoringError> {
    // This optimistic read flag is never a source/clock acceptance token.
    // Submission independently validates the exact saved original again.
    preview.guide_original &= guide_enabled;
    // Optional metadata gets at most half the remaining original operation bound.
    // A failed read preserves the historical raster and never invents None IDs.
    let now = Instant::now();
    let observation_deadline = deadline
        .checked_duration_since(now)
        .and_then(|remaining| now.checked_add(remaining / 2));
    if let Some(observation_deadline) = observation_deadline {
        preview.publication =
            publication_observation(application, &preview, observation_deadline.min(deadline))
                .await
                .ok();
    }
    Ok(preview)
}

fn render_original(
    restored: &RestoredOriginalTeletextDesign,
    request: TeletextAuthoringPreviewRequest,
    budget: super::teletext_preview::TeletextPreviewBudget,
    deadline: Instant,
    hold: TeletextWorkHold,
) -> Result<TeletextAuthoringPreview, TeletextAuthoringError> {
    check_deadline(deadline)?;
    let service = restored
        .encoded()
        .ok_or_else(|| failure(TeletextAuthoringStatus::Off))?;
    let owner = request
        .owner
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?;
    let (raster, navigation, pages, hits) = render_service(service, owner, budget)?;
    check_deadline(deadline)?;
    Ok(TeletextAuthoringPreview {
        identity: TeletextAuthoringIdentity {
            channel_id: request.channel_id,
            design_id: request.design_id,
            revision: request.revision,
        },
        digest: restored.digest().to_owned(),
        static_original: frozen_original(restored),
        guide_original: restored.guide_source().is_some() && restored.encoded().is_some(),
        selection: AuthoringSelection::Base(restored.selection().clone()),
        publication: None,
        hits,
        raster: Some(raster),
        navigation,
        pages,
        resource_objects: resource_objects(service),
        removable_resource_objects: object_removals::observe(
            service,
            restored.added_resource_objects(),
            deadline,
        )?,
        object_resources: object_resources(service),
        object_choices: object_choices::observe(
            service,
            restored.object_page_attachments(),
            deadline,
        )?,
        authoring: metadata::base(restored, owner, deadline)?,
        hold,
        deadline,
    })
}

// The native service already admits the complete catalogue's object budget.
// Listing identities must not add a stricter preview condition or truncate it.
fn resource_objects(
    service: &ersatzrs_ffmpeg::teletext::EncodedTeletextAuthoredService,
) -> Vec<ersatzrs_domain::TeletextObjectIdentity> {
    service
        .declared()
        .semantic()
        .objects()
        .definitions()
        .iter()
        .filter(|definition| definition.identity.resource().is_some())
        .map(|definition| definition.identity)
        .collect()
}

fn object_resources(
    service: &ersatzrs_ffmpeg::teletext::EncodedTeletextAuthoredService,
) -> Vec<TeletextResourceIdentity> {
    service
        .declared()
        .resource_inventory()
        .iter()
        .filter(|resource| {
            matches!(
                resource.kind(),
                ersatzrs_domain::TeletextResourceKind::Pop
                    | ersatzrs_domain::TeletextResourceKind::Gpop
                    | ersatzrs_domain::TeletextResourceKind::Drcs
                    | ersatzrs_domain::TeletextResourceKind::Gdrcs
            )
        })
        .copied()
        .collect()
}

fn render_service(
    service: &ersatzrs_ffmpeg::teletext::EncodedTeletextAuthoredService,
    owner: TeletextPageAddress,
    budget: super::teletext_preview::TeletextPreviewBudget,
) -> Result<
    (
        TeletextRaster,
        Vec<TeletextNavigationLink>,
        Vec<TeletextPageAddress>,
        crate::admin::server_fns::teletext_atlas::AtlasHitMap,
    ),
    TeletextAuthoringError,
> {
    let mut preview = project_teletext_preview(
        service,
        owner,
        TeletextColourPixelOptions {
            reveal_concealed: false,
            flash_phase: TeletextFlashPhase::Original,
        },
        budget,
    )
    .map_err(|error| {
        let status = match error.reason {
            TeletextPreviewFailure::Budget { .. } | TeletextPreviewFailure::Size => {
                TeletextAuthoringStatus::ResourceLimit
            }
            _ => TeletextAuthoringStatus::PreviewFailed,
        };
        TeletextAuthoringError {
            status,
            location: Some(TeletextAuthoringLocation {
                owner: Some(error.owner),
                resource: None,
                position: None,
                source: None,
            }),
        }
    })?;
    let hits = std::mem::take(&mut preview.hits);
    let (raster, navigation) = preview.into_parts();
    let pages = service
        .declared()
        .semantic()
        .base()
        .pages
        .iter()
        .map(|page| page.address)
        .collect();
    Ok((raster, navigation.to_vec(), pages, hits))
}

async fn stored_scope(
    application: &ApplicationServices,
    identity: TeletextAuthoringIdentity,
    operation: &Operation,
) -> Result<TeletextAuthoringScope, TeletextAuthoringError> {
    let revision = before(
        operation.deadline,
        application.teletext_design_revision(
            identity.design_id,
            identity.revision,
            operation.policy.design.max_serialized_bytes,
        ),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?
    .ok_or_else(|| failure(TeletextAuthoringStatus::MissingDesign))?;
    match revision.document_version {
        TELETEXT_DESIGN_DOCUMENT_VERSION => Ok(TeletextAuthoringScope::Base),
        TELETEXT_EFFECTIVE_DESIGN_DOCUMENT_VERSION => Ok(TeletextAuthoringScope::Effective),
        _ => Err(failure(TeletextAuthoringStatus::InvalidInput)),
    }
}

/// A bounded dispatch hint only. The selected native operation independently
/// validates the complete stored original, source association and exact digest.
async fn stored_publication_role(
    application: &ApplicationServices,
    identity: TeletextAuthoringIdentity,
    operation: &Operation,
) -> Result<(TeletextAuthoringScope, bool), TeletextAuthoringError> {
    let revision = before(
        operation.deadline,
        application.teletext_design_revision(
            identity.design_id,
            identity.revision,
            operation.policy.design.max_serialized_bytes,
        ),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::StorageFailed))?
    .ok_or_else(|| failure(TeletextAuthoringStatus::MissingDesign))?;
    let scope = match revision.document_version {
        TELETEXT_DESIGN_DOCUMENT_VERSION => TeletextAuthoringScope::Base,
        TELETEXT_EFFECTIVE_DESIGN_DOCUMENT_VERSION => TeletextAuthoringScope::Effective,
        _ => return Err(failure(TeletextAuthoringStatus::InvalidInput)),
    };
    let deadline = operation.deadline;
    teletext_work::spawn_blocking(operation.guard.hold_work(), move || {
        #[derive(serde::Deserialize)]
        struct SourceHint {
            #[serde(default)]
            guide_source: Option<serde::de::IgnoredAny>,
        }
        check_deadline(deadline)?;
        let hint: SourceHint = serde_json::from_slice(&revision.document)
            .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
        check_deadline(deadline)?;
        Ok((scope, hint.guide_source.is_some()))
    })
    .await
    .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))?
}

async fn observed_selection(
    application: &ApplicationServices,
    channel_id: i64,
    deadline: Instant,
) -> Result<TeletextChannelSelectionSnapshot, TeletextAuthoringError> {
    if channel_id <= 0 {
        return Err(failure(TeletextAuthoringStatus::WrongChannel));
    }
    before(
        deadline,
        application.observe_channel_teletext_document_selection(channel_id),
    )
    .await?
    .map_err(|error| preparation_error(&error))
}

/// Published guide preparation observes real dependencies without current host edits.
async fn observed_published_selection(
    application: &ApplicationServices,
    channel_id: i64,
    deadline: Instant,
) -> Result<TeletextChannelSelectionSnapshot, TeletextAuthoringError> {
    if channel_id <= 0 {
        return Err(failure(TeletextAuthoringStatus::WrongChannel));
    }
    before(
        deadline,
        application.observe_published_channel_teletext_dependencies(channel_id),
    )
    .await?
    .map_err(|error| preparation_error(&error))
}

async fn checked_selection(
    selection: TeletextChannelSelectionSnapshot,
    expected: &str,
    operation: &Operation,
) -> Result<TeletextChannelSelectionSnapshot, TeletextAuthoringError> {
    if expected.len() != 64
        || !expected
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    let maximum = operation.policy.maximum_producers();
    let deadline = operation.deadline;
    let (selection, digest) =
        teletext_work::spawn_blocking(operation.guard.hold_work(), move || {
            let digest = selection_digest(&selection, maximum, deadline)?;
            Ok::<_, TeletextAuthoringError>((selection, digest))
        })
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))??;
    if digest != expected {
        return Err(failure(TeletextAuthoringStatus::SelectionChanged));
    }
    Ok(selection)
}

fn selection_digest(
    selection: &TeletextChannelSelectionSnapshot,
    maximum: usize,
    deadline: Instant,
) -> Result<String, TeletextAuthoringError> {
    check_deadline(deadline)?;
    if selection.bindings.is_empty() {
        return Err(failure(TeletextAuthoringStatus::Off));
    }
    if selection.bindings.len() > maximum {
        return Err(failure(TeletextAuthoringStatus::ResourceLimit));
    }
    let mut hash = Sha256::new();
    hash.update(b"ErsatzRS.Teletext.AuthoringSelection.v1\0");
    hash.update(selection.channel_id.to_be_bytes());
    hash.update(
        u64::try_from(selection.bindings.len())
            .unwrap_or(u64::MAX)
            .to_be_bytes(),
    );
    for binding in &selection.bindings {
        check_deadline(deadline)?;
        if validate_teletext_profile_values("observed selection", &binding.effective_settings)
            .is_err()
        {
            return Err(failure(TeletextAuthoringStatus::SelectionUnavailable));
        }
        hash.update(binding.contract.schema_version().to_be_bytes());
        for value in [
            binding.channel_id,
            binding.binding_revision,
            binding.profile_id,
            binding.profile_revision,
        ] {
            hash.update(value.to_be_bytes());
        }
        let pin = &binding.installation;
        for value in [
            &binding.addon_id,
            &pin.addon_id,
            &pin.state_revision,
            &pin.version,
            &pin.package_sha256,
            &pin.content_sha256,
            &pin.manifest_sha256,
        ] {
            frame(&mut hash, value.as_bytes());
        }
        let mut settings: Vec<_> = binding.effective_settings.iter().collect();
        settings.sort_unstable_by(|left, right| left.key.cmp(&right.key));
        hash.update(
            u64::try_from(settings.len())
                .unwrap_or(u64::MAX)
                .to_be_bytes(),
        );
        for setting in settings {
            frame(&mut hash, setting.key.as_bytes());
            let (kind, value) = match &setting.value {
                TeletextProfileValue::Literal(value) => (0, value),
                TeletextProfileValue::SecretReference {
                    kind: TeletextSecretReferenceKind::Environment,
                    reference,
                } => (1, reference),
                TeletextProfileValue::SecretReference {
                    kind: TeletextSecretReferenceKind::File,
                    reference,
                } => (2, reference),
            };
            hash.update([kind]);
            frame(&mut hash, value.as_bytes());
        }
    }
    check_deadline(deadline)?;
    let digest = hash.finalize();
    let mut result = String::with_capacity(64);
    for byte in digest {
        write!(result, "{byte:02x}").map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))?;
    }
    Ok(result)
}
fn frame(hash: &mut Sha256, value: &[u8]) {
    hash.update(u64::try_from(value.len()).unwrap_or(u64::MAX).to_be_bytes());
    hash.update(value);
}

fn check_deadline(deadline: Instant) -> Result<(), TeletextAuthoringError> {
    if Instant::now() >= deadline {
        Err(failure(TeletextAuthoringStatus::TimedOut))
    } else {
        Ok(())
    }
}
async fn before<T>(
    deadline: Instant,
    work: impl std::future::Future<Output = T>,
) -> Result<T, TeletextAuthoringError> {
    check_deadline(deadline)?;
    let result = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), work)
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::TimedOut))?;
    check_deadline(deadline)?;
    Ok(result)
}
fn work_error(error: &TeletextWorkError) -> TeletextAuthoringError {
    failure(match error {
        TeletextWorkError::TimedOut => TeletextAuthoringStatus::TimedOut,
        TeletextWorkError::Saturated => TeletextAuthoringStatus::Busy,
        TeletextWorkError::InvalidConfiguration => TeletextAuthoringStatus::WorkConfiguration,
        TeletextWorkError::ConfigurationUnavailable => TeletextAuthoringStatus::Unavailable,
    })
}
fn preparation_error(error: &ChannelTeletextDocumentError) -> TeletextAuthoringError {
    failure(match error {
        ChannelTeletextDocumentError::TimedOut => TeletextAuthoringStatus::TimedOut,
        ChannelTeletextDocumentError::SelectionChanged => TeletextAuthoringStatus::SelectionChanged,
        ChannelTeletextDocumentError::SelectionRejected(_) => {
            TeletextAuthoringStatus::SelectionUnavailable
        }
        ChannelTeletextDocumentError::StorageUnavailable => TeletextAuthoringStatus::Unavailable,
        ChannelTeletextDocumentError::Runtime { .. } => TeletextAuthoringStatus::ProducerFailed,
        ChannelTeletextDocumentError::ProducerBudget { .. }
        | ChannelTeletextDocumentError::BindingCount => TeletextAuthoringStatus::ResourceLimit,
        ChannelTeletextDocumentError::Document { .. } => TeletextAuthoringStatus::InvalidPages,
        _ => TeletextAuthoringStatus::InvalidInput,
    })
}
pub(crate) fn design_error(error: NativeTeletextDesignError) -> TeletextAuthoringError {
    match error {
        NativeTeletextDesignError::Work(error) => work_error(&error),
        NativeTeletextDesignError::Encoding(error) => channel_error(*error),
        NativeTeletextDesignError::TimedOut => failure(TeletextAuthoringStatus::TimedOut),
        NativeTeletextDesignError::WorkerFailed => failure(TeletextAuthoringStatus::WorkerFailed),
        NativeTeletextDesignError::Storage(_) => failure(TeletextAuthoringStatus::StorageFailed),
        _ => failure(TeletextAuthoringStatus::InvalidPages),
    }
}
pub(super) fn channel_error(error: ChannelTeletextDocumentEncodingError) -> TeletextAuthoringError {
    match error {
        ChannelTeletextDocumentEncodingError::Work(error) => work_error(&error),
        ChannelTeletextDocumentEncodingError::Preparation(error) => preparation_error(&error),
        ChannelTeletextDocumentEncodingError::TimedOut => {
            failure(TeletextAuthoringStatus::TimedOut)
        }
        ChannelTeletextDocumentEncodingError::WorkerFailed => {
            failure(TeletextAuthoringStatus::WorkerFailed)
        }
        ChannelTeletextDocumentEncodingError::Timing(error)
            if matches!(
                error.as_ref(),
                ersatzrs_ffmpeg::teletext::TeletextTransportError::CycleTiming { .. }
                    | ersatzrs_ffmpeg::teletext::TeletextTransportError::SubpageCapacity
            ) =>
        {
            failure(TeletextAuthoringStatus::ResourceLimit)
        }
        ChannelTeletextDocumentEncodingError::Encoding(error) => {
            let mut location = TeletextAuthoringLocation {
                owner: error.display,
                resource: error.resource,
                position: None,
                source: None,
            };
            authored_location(&error.reason, &mut location);
            if let Some(TeletextMainCompositionSource::BaseCell { position, .. }) = location.source
            {
                location.position = Some((u16::from(position.row()), u16::from(position.column())));
            }
            let status = match error.reason {
                TeletextAuthoredServiceEncodingFailure::TimedOut => {
                    TeletextAuthoringStatus::TimedOut
                }
                TeletextAuthoredServiceEncodingFailure::Budget { .. }
                | TeletextAuthoredServiceEncodingFailure::Size { .. } => {
                    TeletextAuthoringStatus::ResourceLimit
                }
                _ => TeletextAuthoringStatus::EncodingFailed,
            };
            TeletextAuthoringError {
                status,
                location: Some(location),
            }
        }
        _ => failure(TeletextAuthoringStatus::EncodingFailed),
    }
}
fn authored_location(
    reason: &TeletextAuthoredServiceEncodingFailure,
    location: &mut TeletextAuthoringLocation,
) {
    match reason {
        TeletextAuthoredServiceEncodingFailure::Layout(error) => layout_location(error, location),
        TeletextAuthoredServiceEncodingFailure::Composition(error) => {
            location.owner = Some(error.owner);
            location.source = error.location;
        }
        TeletextAuthoredServiceEncodingFailure::Native(error) => {
            if let TeletextNativeDefaultPageEncodingFailure::Base(error) = &error.reason {
                layout_location(error, location);
            }
        }
        TeletextAuthoredServiceEncodingFailure::Compiled(error) => match &error.reason {
            TeletextCompiledDisplayPageEncodingFailure::Base(error) => {
                layout_location(error, location);
            }
            TeletextCompiledDisplayPageEncodingFailure::Normalization(error) => {
                if let TeletextNormalizedMainProgramFailure::Original(error) = &error.reason {
                    match error.as_ref() {
                        TeletextComposedMainEncodingError::Composition(error) => {
                            location.owner = Some(error.owner);
                            location.source = error.location;
                        }
                        TeletextComposedMainEncodingError::Packing(error) => {
                            location.owner = Some(error.owner);
                            location.source = error.location;
                        }
                        TeletextComposedMainEncodingError::Resource(_) => (),
                    }
                }
            }
            _ => (),
        },
        _ => (),
    }
}
fn layout_location(error: &TeletextEncodingError, location: &mut TeletextAuthoringLocation) {
    match error {
        TeletextEncodingError::Character {
            address,
            row,
            column,
            ..
        }
        | TeletextEncodingError::ControlCells {
            address,
            row,
            column,
        }
        | TeletextEncodingError::BaseTextSpelling {
            address,
            row,
            column,
        }
        | TeletextEncodingError::BlackForeground {
            address,
            row,
            column,
        }
        | TeletextEncodingError::HiddenContent {
            address,
            row,
            column,
        } => {
            location.owner = Some(*address);
            location.position = Some((u16::from(*row), u16::from(*column)));
        }
        _ => (),
    }
}

/// Resolve existing operator-owned authoring bounds for an HTTP editor transfer.
/// No admission is retained: export/import have their own existing work owners.
/// Transfer caps constrain storage/TTI bounds without inventing engine defaults.
/// # Errors
/// Rejects unavailable/invalid policy, zero bounds or the original deadline.
pub(crate) async fn editorial_teletext_policy(
    application: &ApplicationServices,
    deadline: Instant,
    max_transfer_bytes: usize,
) -> Result<
    (
        super::teletext_design_exports::NativeTeletextExportPolicy,
        Instant,
    ),
    TeletextAuthoringError,
> {
    let started = Instant::now();
    check_deadline(deadline)?;
    if max_transfer_bytes == 0 {
        return Err(failure(TeletextAuthoringStatus::InvalidInput));
    }
    let raw = before(
        deadline,
        application.get_optional_setting(NATIVE_TELETEXT_AUTHORING_POLICY_SETTING),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::Unavailable))?
    .ok_or_else(|| failure(TeletextAuthoringStatus::MissingPolicy))?;
    let policy = parse_native_teletext_authoring_policy(&raw)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidPolicy))?;
    let deadline = deadline.min(
        started
            .checked_add(policy.operation_timeout)
            .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidPolicy))?,
    );
    check_deadline(deadline)?;
    let encoding = policy.reload_encoding_policy();
    let mut document = policy.design;
    document.max_serialized_bytes = document.max_serialized_bytes.min(max_transfer_bytes);
    let project = ersatzrs_app::teletext_export_project::TeletextExportProjectBudget {
        max_bytes: document.max_serialized_bytes,
        max_files: encoding.encoding.max_units,
        max_producers: document.max_documents,
        max_file_bytes: document.max_serialized_bytes,
        max_units: encoding.encoding.max_units,
    };
    let tti = ersatzrs_app::teletext_tti::TeletextTtiBudget {
        max_bytes: document.max_serialized_bytes,
        max_records: encoding.encoding.max_units,
    };
    Ok((
        super::teletext_design_exports::NativeTeletextExportPolicy {
            document,
            encoding,
            project,
            tti,
        },
        deadline,
    ))
}

/// Join bounded editor transfer work using its caller's real admission hold.
/// The hold stays with the actual worker after cancellation; no native export or
/// import admission is nested here. Callbacks perform no durable mutations.
pub(crate) async fn editorial_transfer_work<T: Send + 'static>(
    hold: TeletextWorkHold,
    deadline: Instant,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, TeletextAuthoringError> {
    teletext_work::spawn_blocking(hold, move || {
        check_deadline(deadline)?;
        let result = work();
        check_deadline(deadline)?;
        Ok(result)
    })
    .await
    .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))?
}

#[cfg(test)]
mod base_spelling_location_tests {
    use super::*;
    #[test]
    fn native_base_spelling_error_retains_exact_page_subpage_and_cell() {
        let owner = ersatzrs_domain::TeletextPageAddress {
            page: ersatzrs_domain::TeletextPageNumber::new(124).unwrap(),
            subcode: ersatzrs_domain::TeletextSubcode::new(32).unwrap(),
        };
        let mut location = TeletextAuthoringLocation {
            owner: None,
            resource: None,
            position: None,
            source: None,
        };
        layout_location(
            &TeletextEncodingError::BaseTextSpelling {
                address: owner,
                row: 3,
                column: 8,
            },
            &mut location,
        );
        assert_eq!(location.owner, Some(owner));
        assert_eq!(location.position, Some((3, 8)));
    }
}
