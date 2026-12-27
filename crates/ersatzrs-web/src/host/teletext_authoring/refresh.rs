//! Reconstruct a selected guide recipe without creating manual authoring state.

use std::time::Instant;

use ersatzrs_app::{
    teletext_design_documents::{
        decode_teletext_design_documents, decode_teletext_effective_design_documents,
        TeletextDesignDocumentBudget, TeletextSavedDocumentSource, TeletextSavedGuideInputs,
        TeletextSavedResourceTransmission, TeletextSavedV1Region,
    },
    ApplicationServices,
};
use ersatzrs_core::{
    locking::TeletextWorkHold,
    repositories::{
        TeletextGuideGenerationCheck, TeletextGuideRefreshClaim, TeletextGuideRefreshRole,
        TeletextGuideRefreshSelection, TeletextGuideSourceCheckLimits,
        TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION,
        TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION,
    },
};
use ersatzrs_domain::{TeletextEffectiveBindingSnapshot, TeletextPageAddress};

use crate::host::{
    teletext_channel_documents::TeletextChannelDocumentEncodingPolicy,
    teletext_designs::encode_original_candidate_document,
    teletext_effective_designs::encode_effective_candidate_document,
    teletext_guide_refresh_native::{FreshGuideBaseline, GuideRefreshNativeError as Error},
    teletext_runtime_policy::{
        parse_native_teletext_authoring_input, NativeTeletextAuthoringPolicy,
    },
    teletext_work,
};

/// A coordinator lends one existing admission from claim through actual cleanup.
/// No preparation allowance or capacity admission is renewed by this context.
pub(crate) struct GuideRefreshPreparationContext {
    policy: NativeTeletextAuthoringPolicy,
    deadline: Instant,
    hold: TeletextWorkHold,
}

impl GuideRefreshPreparationContext {
    /// The host may already have parsed its trusted policy under a separate
    /// settings-read bound. Count that read/admission time in the original
    /// producer operation; never reuse the short viewer-recovery timeout here.
    pub(crate) fn from_policy(
        policy: NativeTeletextAuthoringPolicy,
        started: Instant,
        hold: TeletextWorkHold,
    ) -> Result<Self, Error> {
        if policy.guide_limits.is_none() {
            return Err(Error::InvalidPolicy);
        }
        let deadline = started
            .checked_add(policy.operation_timeout)
            .ok_or(Error::InvalidPolicy)?;
        Error::check_deadline(deadline)?;
        Ok(Self {
            policy,
            deadline,
            hold,
        })
    }

    pub(crate) const fn deadline(&self) -> Instant {
        self.deadline
    }

    pub(crate) const fn design_budget(&self) -> TeletextDesignDocumentBudget {
        self.policy.design
    }

    pub(crate) fn hold(&self) -> TeletextWorkHold {
        self.hold.clone()
    }

    pub(crate) fn guide_limits(&self) -> Result<TeletextGuideSourceCheckLimits, Error> {
        self.policy.guide_limits.ok_or(Error::InvalidPolicy)
    }

    pub(crate) fn source_check(&self) -> Result<TeletextGuideGenerationCheck, Error> {
        Ok(TeletextGuideGenerationCheck {
            limits: self.guide_limits()?,
            deadline: self.deadline,
            hold: self.hold.clone(),
        })
    }

    pub(crate) fn encoding_policy(&self) -> TeletextChannelDocumentEncodingPolicy {
        self.policy.reload_encoding_policy()
    }
}

struct Recipe {
    page_layout: Option<String>,
    entry_addon_id: String,
    entry: TeletextPageAddress,
    region: Option<TeletextSavedV1Region>,
    transmissions: Vec<TeletextSavedResourceTransmission>,
    original_selection: TeletextGuideRefreshSelection,
    custom_pages: Option<ersatzrs_domain::TeletextCustomPagesWire>,
    document_bytes: usize,
}

/// Decoded originals already validate unique producers and source association.
/// Effective callers map through producer bindings so Off members never shift bytes.
fn original_custom_pages<'a>(
    mut sources: impl Iterator<Item = (&'a str, &'a [u8])>,
) -> Result<Option<ersatzrs_domain::TeletextCustomPagesWire>, Error> {
    sources
        .find(|(addon, _)| ersatzrs_domain::is_teletext_custom_pages_producer(addon))
        .map(|(_, bytes)| serde_json::from_slice(bytes).map_err(|_| Error::NeedsReview))
        .transpose()
}

fn guide_page_layout(inputs: Option<&TeletextSavedGuideInputs>) -> Option<String> {
    inputs.and_then(TeletextSavedGuideInputs::page_layout)
}

async fn recipe(
    application: &ApplicationServices,
    seed: &ersatzrs_core::repositories::TeletextGuideRefreshSeed,
    budget: TeletextDesignDocumentBudget,
    deadline: Instant,
    hold: TeletextWorkHold,
) -> Result<Recipe, Error> {
    let request = &seed.generation.request;
    let stored = super::before(
        deadline,
        application.teletext_design_revision(
            request.design_id,
            request.revision,
            budget.max_serialized_bytes,
        ),
    )
    .await
    .map_err(|error| Error::from_authoring(&error))?
    .map_err(|_| Error::Unavailable)?
    .ok_or(Error::NeedsReview)?;
    if stored.design_id != request.design_id
        || stored.revision != request.revision
        || stored.digest != request.digest
    {
        return Err(Error::NeedsReview);
    }
    let seed = seed.clone();
    teletext_work::spawn_blocking(hold, move || {
        Error::check_deadline(deadline)?;
        if crate::host::teletext_guide_refresh_native::digest(&stored.document)
            != seed.generation.request.digest
        {
            return Err(Error::NeedsReview);
        }
        let document_bytes = stored.document.len();
        let result = match seed.role {
            TeletextGuideRefreshRole::Base => {
                if seed.generation.artifact_version != TELETEXT_GUIDE_GENERATION_ARTIFACT_VERSION {
                    return Err(Error::NeedsReview);
                }
                let parts = decode_teletext_design_documents(&stored.document, budget)
                    .map_err(|_| Error::NeedsReview)?
                    .into_parts();
                if parts.selection.channel_id != request_channel(&seed)
                    || parts.guide_source.as_ref() != Some(&seed.qualification.source)
                {
                    return Err(Error::NeedsReview);
                }
                Ok(Recipe {
                    page_layout: guide_page_layout(parts.guide_inputs.as_ref()),
                    custom_pages: original_custom_pages(
                        parts
                            .selection
                            .bindings
                            .iter()
                            .map(|binding| binding.addon_id.as_str())
                            .zip(parts.sources.iter().map(TeletextSavedDocumentSource::bytes)),
                    )?,
                    entry_addon_id: parts.entry_addon_id.ok_or(Error::NeedsReview)?,
                    entry: parts.entry.ok_or(Error::NeedsReview)?,
                    region: parts.v1_region,
                    transmissions: parts.resource_transmissions,
                    original_selection: TeletextGuideRefreshSelection::Base(parts.selection),
                    document_bytes,
                })
            }
            TeletextGuideRefreshRole::Effective => {
                if seed.generation.artifact_version
                    != TELETEXT_EFFECTIVE_GUIDE_GENERATION_ARTIFACT_VERSION
                {
                    return Err(Error::NeedsReview);
                }
                let parts = decode_teletext_effective_design_documents(&stored.document, budget)
                    .map_err(|_| Error::NeedsReview)?
                    .into_parts();
                if parts.selection.channel_id != request_channel(&seed)
                    || parts.guide_source.as_ref() != Some(&seed.qualification.source)
                {
                    return Err(Error::NeedsReview);
                }
                let custom_pages = original_custom_pages(
                    parts
                        .producer_bindings
                        .iter()
                        .map(|index| parts.selection.bindings[*index].addon_id())
                        .zip(parts.sources.iter().map(TeletextSavedDocumentSource::bytes)),
                )?;
                Ok(Recipe {
                    page_layout: guide_page_layout(parts.guide_inputs.as_ref()),
                    entry_addon_id: parts.entry_addon_id.ok_or(Error::NeedsReview)?,
                    entry: parts.entry.ok_or(Error::NeedsReview)?,
                    region: parts.v1_region,
                    transmissions: parts.resource_transmissions,
                    original_selection: TeletextGuideRefreshSelection::Effective(parts.selection),
                    custom_pages,
                    document_bytes,
                })
            }
        };
        Error::check_deadline(deadline)?;
        result
    })
    .await
    .map_err(|_| Error::WorkerFailed)?
}

/// Only the digest-checked producer document selected by this manual origin.
pub(in crate::host) async fn static_recipe(
    seed: &ersatzrs_core::repositories::TeletextGuideRefreshSeed,
    context: &crate::host::teletext_guide_refresh_native::GuideRefreshReloadContext<'_>,
) -> Result<Option<ersatzrs_domain::TeletextCustomPagesWire>, Error> {
    let saved = recipe(
        context.application,
        seed,
        context.budget,
        context.deadline,
        context.hold.clone(),
    )
    .await?;
    if saved.custom_pages.is_some() && saved.region != Some(TeletextSavedV1Region::WesternLatin) {
        return Err(Error::NeedsReview);
    }
    Ok(saved.custom_pages)
}

/// Read only an immutable seed's bounded configuration; never invoke producers.
/// Charge the exact source document when retaining its decoded selection.
pub(crate) async fn observe_guide_refresh_seed_configuration_with_charge(
    application: &ApplicationServices,
    seed: &ersatzrs_core::repositories::TeletextGuideRefreshSeed,
    budget: TeletextDesignDocumentBudget,
    deadline: Instant,
    hold: TeletextWorkHold,
) -> Result<(TeletextGuideRefreshSelection, usize), Error> {
    let recipe = recipe(application, seed, budget, deadline, hold).await?;
    Ok((recipe.original_selection, recipe.document_bytes))
}

/// Keep fresh installed-profile preparation, with only host membership frozen
/// by the manual original. Adding/removing a real producer still needs review.
fn retain_published_host_membership(
    original: &ersatzrs_domain::TeletextChannelSelectionSnapshot,
    mut current: ersatzrs_domain::TeletextChannelSelectionSnapshot,
) -> Result<ersatzrs_domain::TeletextChannelSelectionSnapshot, Error> {
    let installed = |binding: &&ersatzrs_domain::TeletextSelectionSnapshot| {
        !ersatzrs_domain::is_teletext_custom_pages_producer(&binding.addon_id)
    };
    if original.channel_id != current.channel_id
        || !original
            .bindings
            .iter()
            .filter(installed)
            .map(|binding| &binding.addon_id)
            .eq(current
                .bindings
                .iter()
                .filter(installed)
                .map(|binding| &binding.addon_id))
    {
        return Err(Error::NeedsReview);
    }
    current
        .bindings
        .retain(|binding| !ersatzrs_domain::is_teletext_custom_pages_producer(&binding.addon_id));
    if let Some(host) = original
        .bindings
        .iter()
        .find(|binding| ersatzrs_domain::is_teletext_custom_pages_producer(&binding.addon_id))
    {
        let index = current
            .bindings
            .partition_point(|binding| binding.addon_id < host.addon_id);
        current.bindings.insert(index, host.clone());
    }
    Ok(current)
}

/// Keep fresh real Base profiles, exact Lua origins and the manual host member.
fn retain_published_effective_host_membership(
    original: &ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot,
    mut current: ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot,
) -> Result<ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot, Error> {
    let installed = |binding: &&TeletextEffectiveBindingSnapshot| {
        !ersatzrs_domain::is_teletext_custom_pages_producer(binding.addon_id())
    };
    if !same_original_scope(original, &current)
        || !original
            .bindings
            .iter()
            .filter(installed)
            .map(TeletextEffectiveBindingSnapshot::addon_id)
            .eq(current
                .bindings
                .iter()
                .filter(installed)
                .map(TeletextEffectiveBindingSnapshot::addon_id))
    {
        return Err(Error::NeedsReview);
    }
    current
        .bindings
        .retain(|binding| !ersatzrs_domain::is_teletext_custom_pages_producer(binding.addon_id()));
    if let Some(host) = original
        .bindings
        .iter()
        .find(|binding| ersatzrs_domain::is_teletext_custom_pages_producer(binding.addon_id()))
    {
        let index = current
            .bindings
            .partition_point(|binding| binding.addon_id() < host.addon_id());
        current.bindings.insert(index, host.clone());
    }
    Ok(current)
}

fn request_channel(seed: &ersatzrs_core::repositories::TeletextGuideRefreshSeed) -> i64 {
    seed.generation.request.channel_id
}

pub(in crate::host) async fn prepare_baseline(
    application: &ApplicationServices,
    pool: &ersatzrs_infra::db::DbPool,
    claim: &TeletextGuideRefreshClaim,
    context: &GuideRefreshPreparationContext,
) -> Result<FreshGuideBaseline, Error> {
    let recipe = recipe(
        application,
        &claim.seed,
        context.policy.design,
        context.deadline,
        context.hold.clone(),
    )
    .await?;
    let mut input = serde_json::json!({
        "input_version": 2,
        "channel_id": request_channel(&claim.seed),
        "entry_addon_id": recipe.entry_addon_id,
        "entry": recipe.entry,
        // The mandatory factory field is unused for native-only V2/V3 input.
        // A newly required V1 lift below must match an actual saved region.
        "v1_region": recipe.region.unwrap_or(TeletextSavedV1Region::WesternLatin),
        "resource_transmissions": recipe.transmissions,
        "guide_channel_ids": claim.seed.qualification.source.channel_ids,
    });
    if let Some(layout) = recipe.page_layout.as_deref() {
        input["input_version"] = 3.into();
        input["page_layout"] = layout.into();
    }
    let input = parse_native_teletext_authoring_input(&input.to_string(), &context.policy)
        .map_err(|_| Error::NeedsReview)?;
    let preparation = super::guide::GuidePreparationContext {
        policy: &context.policy,
        deadline: context.deadline,
        hold: context.hold.clone(),
        custom_page_source:
            ersatzrs_app::teletext_channel_documents::TeletextCustomPageSource::Published(
                recipe.custom_pages.as_ref(),
            ),
    };
    match claim.seed.role {
        TeletextGuideRefreshRole::Base => {
            let selection = super::observed_published_selection(
                application,
                request_channel(&claim.seed),
                context.deadline,
            )
            .await
            .map_err(|error| Error::from_authoring(&error))?;
            let TeletextGuideRefreshSelection::Base(original) = &recipe.original_selection else {
                return Err(Error::NeedsReview);
            };
            let selection = retain_published_host_membership(original, selection)?;
            let (candidate, qualification) = super::guide::prepare_base_current(
                application,
                pool,
                &input,
                &selection,
                &preparation,
            )
            .await
            .map_err(|error| report_candidate_failure(claim, &error))?;
            if candidate.v1_region().is_some() && recipe.region.is_none() {
                return Err(Error::NeedsReview);
            }
            let budget = context.policy.design;
            let deadline = context.deadline;
            let (document, _) = teletext_work::spawn_blocking(context.hold.clone(), move || {
                encode_original_candidate_document(&candidate, budget, deadline)
            })
            .await
            .map_err(|_| Error::WorkerFailed)?
            .map_err(Error::from_design)?;
            Ok(FreshGuideBaseline {
                document_version: document.version(),
                document: document.into_bytes(),
                qualification,
                selection: TeletextGuideRefreshSelection::Base(selection),
            })
        }
        TeletextGuideRefreshRole::Effective => {
            prepare_effective_baseline(
                application,
                pool,
                claim,
                &input,
                &recipe,
                context,
                &preparation,
            )
            .await
        }
    }
}

fn report_candidate_failure(
    claim: &TeletextGuideRefreshClaim,
    error: &super::TeletextAuthoringError,
) -> Error {
    let classified = Error::from_authoring(error);
    tracing::warn!(channel_id = request_channel(&claim.seed), seed_id = claim.seed.id,
        stage = "candidate", reason = ?error.status, failure = ?classified.failure(),
        "guide refresh could not prepare current pages");
    classified
}

async fn prepare_effective_baseline(
    application: &ApplicationServices,
    pool: &ersatzrs_infra::db::DbPool,
    claim: &TeletextGuideRefreshClaim,
    input: &crate::host::teletext_runtime_policy::NativeTeletextAuthoringInput,
    recipe: &Recipe,
    context: &GuideRefreshPreparationContext,
    preparation: &super::guide::GuidePreparationContext<'_>,
) -> Result<FreshGuideBaseline, Error> {
    let ersatzrs_core::repositories::TeletextProfileMutation::Saved(selection) = super::before(
        context.deadline,
        application.observe_published_effective_teletext_dependencies(
            request_channel(&claim.seed),
            ersatzrs_time::Utc::now(),
        ),
    )
    .await
    .map_err(|error| Error::from_authoring(&error))?
    .map_err(|_| Error::Unavailable)?
    else {
        return Err(Error::NeedsReview);
    };
    let TeletextGuideRefreshSelection::Effective(original) = &recipe.original_selection else {
        return Err(Error::NeedsReview);
    };
    let selection = retain_published_effective_host_membership(original, selection)?;
    let (candidate, qualification) =
        super::guide::prepare_effective_current(application, pool, input, &selection, preparation)
            .await
            .map_err(|error| report_candidate_failure(claim, &error))?;
    if candidate.v1_region().is_some() && recipe.region.is_none() {
        return Err(Error::NeedsReview);
    }
    let budget = context.policy.design;
    let deadline = context.deadline;
    let (document, _) = teletext_work::spawn_blocking(context.hold.clone(), move || {
        encode_effective_candidate_document(&candidate, budget, deadline)
    })
    .await
    .map_err(|_| Error::WorkerFailed)?
    .map_err(Error::from_design)?;
    Ok(FreshGuideBaseline {
        document_version: document.version(),
        document: document.into_bytes(),
        qualification,
        selection: TeletextGuideRefreshSelection::Effective(selection),
    })
}

fn same_original_scope(
    original: &ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot,
    current: &ersatzrs_domain::TeletextEffectiveChannelSelectionSnapshot,
) -> bool {
    original.channel_id == current.channel_id
        && original.valid_until == current.valid_until
        && original
            .valid_until
            .is_some_and(|until| ersatzrs_time::Utc::now() < until)
        && original
            .bindings
            .iter()
            .filter_map(|binding| match binding {
                TeletextEffectiveBindingSnapshot::Scripted(value) => Some(value),
                TeletextEffectiveBindingSnapshot::Base(_) => None,
            })
            .eq(current.bindings.iter().filter_map(|binding| match binding {
                TeletextEffectiveBindingSnapshot::Scripted(value) => Some(value),
                TeletextEffectiveBindingSnapshot::Base(_) => None,
            }))
}

#[cfg(test)]
mod published_host_tests {
    use super::*;
    use ersatzrs_domain::{teletext_custom_pages_selection, TeletextChannelSelectionSnapshot};
    use ersatzrs_time::Utc;

    #[test]
    fn base_guide_keeps_published_host_membership_and_current_installed_profiles() {
        let host = teletext_custom_pages_selection(1);
        let mut addon = host.clone();
        addon.addon_id = "org.example.guide".to_owned();
        addon.installation.addon_id.clone_from(&addon.addon_id);
        let original = TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings: vec![host.clone(), addon.clone()],
        };
        addon.profile_revision += 1;
        let current = TeletextChannelSelectionSnapshot {
            channel_id: 1,
            bindings: vec![addon.clone()],
        };
        let retained = retain_published_host_membership(&original, current.clone()).unwrap();
        assert_eq!(retained.bindings, [host, addon]);
        let absent = retain_published_host_membership(&current, retained).unwrap();
        assert_eq!(absent, current);
        let mut removed = current.clone();
        removed.bindings.clear();
        assert!(matches!(
            retain_published_host_membership(&original, removed),
            Err(Error::NeedsReview)
        ));
        let mut wrong_channel = current;
        wrong_channel.channel_id = 2;
        assert!(matches!(
            retain_published_host_membership(&original, wrong_channel),
            Err(Error::NeedsReview)
        ));
    }

    #[test]
    fn effective_guide_retains_host_recipe_but_never_rewrites_lua_scope() {
        use ersatzrs_domain::{
            TeletextEffectiveChannelSelectionSnapshot, TeletextOverrideInterval,
            TeletextOverrideState, TeletextPublishedOverride,
        };
        let until = Utc::now() + ersatzrs_time::Duration::minutes(10);
        let host = teletext_custom_pages_selection(1);
        let mut addon = host.clone();
        addon.addon_id = "org.example.guide".to_owned();
        addon.installation.addon_id.clone_from(&addon.addon_id);
        let original = TeletextEffectiveChannelSelectionSnapshot {
            channel_id: 1,
            bindings: vec![
                TeletextEffectiveBindingSnapshot::Base(host.clone()),
                TeletextEffectiveBindingSnapshot::Base(addon.clone()),
                TeletextEffectiveBindingSnapshot::Scripted(TeletextPublishedOverride {
                    playout_id: 10,
                    interval: TeletextOverrideInterval {
                        start: Utc::now() - ersatzrs_time::Duration::minutes(1),
                        finish: until,
                        state: TeletextOverrideState::Off {
                            channel_id: 1,
                            addon_id: "org.example.off".to_owned(),
                        },
                    },
                }),
            ],
            valid_until: Some(until),
        };
        let mut current = original.clone();
        current.bindings.remove(0);
        let TeletextEffectiveBindingSnapshot::Base(base) = &mut current.bindings[0] else {
            unreachable!()
        };
        base.profile_revision += 1;
        let retained =
            retain_published_effective_host_membership(&original, current.clone()).unwrap();
        assert_eq!(
            retained.bindings[0],
            TeletextEffectiveBindingSnapshot::Base(host)
        );
        assert_eq!(retained.bindings[1..], current.bindings);
        assert_eq!(
            retain_published_effective_host_membership(&current, retained).unwrap(),
            current
        );
        for change in ["owner", "boundary", "member", "channel", "expired"] {
            let mut invalid = current.clone();
            match change {
                "owner" => {
                    let TeletextEffectiveBindingSnapshot::Scripted(scope) =
                        &mut invalid.bindings[1]
                    else {
                        unreachable!()
                    };
                    scope.playout_id += 1;
                }
                "boundary" => invalid.valid_until = None,
                "member" => {
                    invalid.bindings.remove(0);
                }
                "channel" => invalid.channel_id += 1,
                "expired" => {
                    invalid.valid_until = Some(Utc::now() - ersatzrs_time::Duration::seconds(1));
                }
                _ => unreachable!(),
            }
            assert!(
                matches!(
                    retain_published_effective_host_membership(&original, invalid),
                    Err(Error::NeedsReview)
                ),
                "{change}"
            );
        }
    }
}
