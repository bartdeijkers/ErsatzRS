//! Read-only current guide raster from the ordinary output's sealed service.

use std::time::Instant;

use ersatzrs_app::ApplicationServices;
use ersatzrs_domain::{
    TeletextColourPixelOptions, TeletextFlashPhase, TeletextNavigationLink,
    TeletextOutputGenerationObservation, TeletextPageAddress,
};
use ersatzrs_ffmpeg::teletext::TeletextRaster;
use ersatzrs_infra::db::DbPool;

use super::{
    teletext_authoring::{TeletextAuthoringError, TeletextAuthoringStatus},
    teletext_preview::project_teletext_preview,
    teletext_runtime_policy::{
        parse_native_teletext_authoring_policy, parse_native_teletext_runtime_policy,
        NATIVE_TELETEXT_AUTHORING_POLICY_SETTING, NATIVE_TELETEXT_RUNTIME_POLICY_SETTING,
    },
    teletext_work,
};

pub(crate) struct CurrentGuidePreview {
    pub(crate) generation: TeletextOutputGenerationObservation,
    pub(crate) hits: crate::admin::server_fns::teletext_atlas::AtlasHitMap,
    pub(crate) raster: TeletextRaster,
    pub(crate) cycle_seconds: Option<u16>,
    pub(crate) pages: Vec<TeletextPageAddress>,
    pub(crate) navigation: Vec<TeletextNavigationLink>,
}

impl super::state::AppState {
    /// Read the same selected generation and native service as a new viewer.
    /// No producer runs. An admission failure provides no evidence of absence.
    pub(crate) async fn guide_maintenance(
        &self,
        channel_id: i64,
    ) -> Option<crate::admin::server_fns::teletext::GuideMaintenance> {
        use crate::{
            admin::server_fns::teletext::{GuideAvailability, GuideMaintenance},
            transport::iptv,
        };
        use ersatzrs_core::repositories::TeletextGuideRefreshFailure as Failure;
        let app = &self.application;
        let raw = app
            .get_optional_setting(NATIVE_TELETEXT_RUNTIME_POLICY_SETTING)
            .await
            .ok()??;
        let policy = parse_native_teletext_runtime_policy(&raw).ok()?;
        if !policy.guide_refresh {
            return None;
        }
        let runtime = iptv::GuideRuntime {
            pool: self.pool.clone(),
            limits: policy.guide_limits?,
            refresh: true,
        };
        let now = ersatzrs_time::Utc::now();
        let deadline = Instant::now().checked_add(policy.recovery_timeout)?;
        let observed = iptv::observe_selected_teletext_output_with_guide(
            app,
            channel_id,
            Some(&runtime),
            policy.design.max_serialized_bytes,
        );
        let meta = tokio::time::timeout_at(deadline.into(), observed)
            .await
            .ok()?
            .ok()?
            .guide_refresh?;
        let result = Box::pin(iptv::recover_current_guide_for_preview(
            app,
            channel_id,
            policy.design,
            policy.encoding,
            deadline,
            &runtime,
            policy.live_updates?.poll_interval(),
        ))
        .await;
        let availability = match result {
            Ok(Some(candidate))
                if candidate.generation() == &meta.seed.generation
                    && candidate
                        .output_observation()
                        .and_then(|o| o.guide_refresh)
                        .is_some_and(|g| g.revision == meta.revision) =>
            {
                if candidate.static_only() {
                    GuideAvailability::Static
                } else if candidate
                    .output_observation()
                    .and_then(|o| o.guide_refresh)
                    .is_some_and(|g| g.stale)
                {
                    GuideAvailability::Stale
                } else {
                    GuideAvailability::Full
                }
            }
            Ok(None) => GuideAvailability::Unavailable,
            _ => GuideAvailability::Unknown,
        };
        let category = if meta.revoked {
            Some("revoked")
        } else {
            meta.failure.map(|f| match f {
                Failure::NeedsReview => "review",
                Failure::SourceUnavailable => "source",
                Failure::PreparationFailed => "preparation",
                Failure::Disabled => "revoked",
            })
        };
        let scheduled = !matches!(category, Some("review" | "revoked"));
        Some(GuideMaintenance {
            availability,
            seed: meta.seed.id,
            revision: meta.revision,
            success: meta.last_success_at.to_rfc3339(),
            failure_at: meta.last_failure_at.map(|v| v.to_rfc3339()),
            next: scheduled.then(|| meta.next_due_at.to_rfc3339()),
            overdue: scheduled
                && now.signed_duration_since(meta.next_due_at)
                    > ersatzrs_time::Duration::minutes(1),
            category: category.map(str::to_owned),
        })
    }

    pub(crate) async fn preview_current_guide<T: Send + 'static>(
        &self,
        channel_id: i64,
        owner: Option<TeletextPageAddress>,
        reveal: bool,
        projection: impl FnOnce(&CurrentGuidePreview) -> Result<T, TeletextAuthoringError>
            + Send
            + 'static,
    ) -> Result<T, TeletextAuthoringError> {
        preview_current_guide(
            &self.application,
            &self.pool,
            channel_id,
            owner,
            reveal,
            projection,
        )
        .await
    }
}

/// Never invokes a producer or changes manual concepts/publication pointers.
/// Recovery, rendering and final current-state confirmation share one deadline;
/// actual rendering workers retain their admission after requester cancellation.
async fn preview_current_guide<T: Send + 'static>(
    application: &ApplicationServices,
    pool: &DbPool,
    channel_id: i64,
    owner: Option<TeletextPageAddress>,
    reveal: bool,
    projection: impl FnOnce(&CurrentGuidePreview) -> Result<T, TeletextAuthoringError> + Send + 'static,
) -> Result<T, TeletextAuthoringError> {
    let started = Instant::now();
    let deadline = started
        .checked_add(ersatzrs_app::teletext_channel_documents::PREPARATION_TIMEOUT)
        .ok_or_else(unavailable)?;
    let work = async {
        if channel_id <= 0 {
            return Err(unavailable());
        }
        let (runtime, authoring, deadline) = configuration(application, started, deadline).await?;
        let guide = crate::transport::iptv::GuideRuntime {
            pool: pool.clone(),
            limits: runtime.guide_limits.ok_or_else(unavailable)?,
            refresh: true,
        };
        let maximum = runtime.design.max_serialized_bytes;
        let cadence = runtime
            .live_updates
            .ok_or_else(unavailable)?
            .poll_interval();
        let recovery = crate::transport::iptv::recover_current_guide_for_preview(
            application,
            channel_id,
            runtime.design,
            runtime.encoding,
            deadline,
            &guide,
            cadence,
        );
        let candidate = tokio::time::timeout_at(deadline.into(), recovery)
            .await
            .map_err(|_| failed_at("recovery"))?
            .map_err(|_| failed_at("recovery"))?
            .ok_or_else(unavailable)?;
        let deadline = candidate
            .next_transition()
            .map_or(deadline, |cap| deadline.min(cap.into_std()));
        let generation = candidate.output_observation().ok_or_else(unavailable)?;
        if generation.guide_refresh.is_none() {
            return Err(unavailable());
        }
        let service = candidate.service().cloned().ok_or_else(unavailable)?;
        let guard = crate::transport::iptv::begin_current_guide_preview_work(
            application,
            deadline,
            cadence,
        )
        .await
        .map_err(|error| {
            tracing::debug!(%error, "current teletext guide preview admission failed");
            failed_at("render_admission")
        })?;
        let worker = teletext_work::spawn_blocking(guard.hold_work(), move || {
            render_current_guide(
                &service,
                owner,
                reveal,
                generation,
                authoring.preview,
                projection,
                deadline,
            )
        });
        let rendered = tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), worker)
            .await
            .map_err(|_| failed_at("render_timeout"))?
            .map_err(|_| failed_at("render_worker"))??;
        if !candidate
            .confirm_guide_preview_with_hold(application, maximum, deadline, guard.hold_work())
            .await
        {
            return Err(failed_at("final_confirmation"));
        }
        drop(guard);
        Ok(rendered)
    };
    tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), Box::pin(work))
        .await
        .map_err(|_| unavailable())?
}

fn render_current_guide<T>(
    service: &ersatzrs_ffmpeg::teletext::EncodedTeletextAuthoredService,
    owner: Option<TeletextPageAddress>,
    reveal: bool,
    generation: TeletextOutputGenerationObservation,
    budget: super::teletext_preview::TeletextPreviewBudget,
    projection: impl FnOnce(&CurrentGuidePreview) -> Result<T, TeletextAuthoringError>,
    deadline: Instant,
) -> Result<T, TeletextAuthoringError> {
    if Instant::now() >= deadline {
        return Err(unavailable());
    }
    let base = service.declared().semantic().base();
    let owner = match owner {
        Some(exact) => exact,
        None => base
            .pages
            .iter()
            .find(|p| p.address.page == base.initial_page)
            .map(|p| p.address)
            .ok_or_else(unavailable)?,
    };
    let cycle_seconds = service
        .subpage_cycles()
        .iter()
        .find(|cycle| cycle.page() == owner.page)
        .map(ersatzrs_domain::TeletextSubpageCycle::seconds);
    let mut preview = project_teletext_preview(
        service,
        owner,
        TeletextColourPixelOptions {
            reveal_concealed: reveal,
            flash_phase: TeletextFlashPhase::Original,
        },
        budget,
    )
    .map_err(|_| failed_at("raster_projection"))?;
    let pages = service
        .declared()
        .semantic()
        .base()
        .pages
        .iter()
        .map(|p| p.address)
        .collect();
    let hits = std::mem::take(&mut preview.hits);
    let (raster, navigation) = preview.into_parts();
    let result = projection(&CurrentGuidePreview {
        generation,
        raster,
        cycle_seconds,
        pages,
        hits,
        navigation: navigation.to_vec(),
    })
    .map_err(|_| failed_at("projection"))?;
    if Instant::now() >= deadline {
        return Err(unavailable());
    }
    Ok(result)
}

async fn configuration(
    application: &ApplicationServices,
    started: Instant,
    deadline: Instant,
) -> Result<
    (
        super::teletext_runtime_policy::NativeTeletextRuntimePolicy,
        super::teletext_runtime_policy::NativeTeletextAuthoringPolicy,
        Instant,
    ),
    TeletextAuthoringError,
> {
    let raw = application
        .get_optional_setting(NATIVE_TELETEXT_RUNTIME_POLICY_SETTING)
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(unavailable)?;
    let runtime = parse_native_teletext_runtime_policy(&raw).map_err(|_| unavailable())?;
    if !runtime.guide_refresh {
        return Err(unavailable());
    }
    let authoring = application
        .get_optional_setting(NATIVE_TELETEXT_AUTHORING_POLICY_SETTING)
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(unavailable)?;
    let authoring =
        parse_native_teletext_authoring_policy(&authoring).map_err(|_| unavailable())?;
    let deadline = started
        .checked_add(authoring.operation_timeout)
        .ok_or_else(unavailable)?
        .min(deadline);
    Ok((runtime, authoring, deadline))
}

fn unavailable() -> TeletextAuthoringError {
    TeletextAuthoringError {
        status: TeletextAuthoringStatus::PreviewFailed,
        location: None,
    }
}

fn failed_at(stage: &'static str) -> TeletextAuthoringError {
    tracing::debug!(stage, "current teletext guide preview failed");
    unavailable()
}
