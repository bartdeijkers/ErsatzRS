//! Explicit selected SQL-guide inputs under the author's existing work lease.
//! A source-bound concept remains historical data, never live guide authority.

use super::{
    channel_error, failure, prepare_channel_teletext_document_candidate_with_hold, work_error,
    ApplicationServices, Operation, TeletextAuthoringError, TeletextAuthoringStatus,
    TeletextChannelDocumentPreparation, TeletextChannelSelectionSnapshot,
    TeletextEffectiveChannelSelectionSnapshot, Utc,
};
use crate::host::{
    teletext_channel_documents::EncodedChannelTeletextDocumentCandidate,
    teletext_effective_channel_documents::{
        prepare_effective_channel_teletext_document_candidate_checked_with_hold,
        prepare_effective_channel_teletext_document_candidate_for_refresh,
        EncodedEffectiveChannelTeletextDocumentCandidate,
    },
    teletext_guide::{
        capture_source_bound_teletext_guide_with_hold, CapturedTeletextGuide,
        TeletextGuideCaptureError,
    },
    teletext_runtime_policy::{NativeTeletextAuthoringInput, NativeTeletextAuthoringPolicy},
};
use ersatzrs_app::{
    teletext_channel_documents::TeletextCustomPageSource,
    teletext_effective_channel_documents::TeletextEffectiveChannelDocumentRefresh,
};
use ersatzrs_core::{
    locking::TeletextWorkHold, repositories::TeletextGuideGenerationQualification,
};
use ersatzrs_infra::{
    db::DbPool,
    xmltv::{
        GuideExpansionLimits, GuideReadBudget, GuideReadLimits, GuideSnapshotDigestLimits,
        GuideSnapshotFailure,
    },
};
use std::time::Instant;

/// Borrow trusted bounds and an already admitted operation; never reacquire work.
pub(super) struct GuidePreparationContext<'a> {
    pub(super) policy: &'a NativeTeletextAuthoringPolicy,
    pub(super) deadline: Instant,
    pub(super) hold: TeletextWorkHold,
    pub(super) custom_page_source: TeletextCustomPageSource<'a>,
}

impl<'a> GuidePreparationContext<'a> {
    fn from_operation(operation: &'a Operation) -> Self {
        Self {
            policy: &operation.policy,
            deadline: operation.deadline,
            hold: operation.guard.hold_work(),
            custom_page_source: TeletextCustomPageSource::Current,
        }
    }
}

fn snapshot_status(reason: GuideSnapshotFailure) -> TeletextAuthoringStatus {
    use ersatzrs_infra::external_json::snapshot::{
        AcceptedSnapshotError as Accepted, SnapshotError as Snapshot,
    };
    use GuideSnapshotFailure as Reason;
    match reason {
        Reason::Database
        | Reason::MissingAccepted
        | Reason::Accepted(Accepted::Snapshot(Snapshot::Database)) => {
            TeletextAuthoringStatus::Unavailable
        }
        Reason::Accepted(Accepted::Snapshot(
            Snapshot::ChangedSource | Snapshot::Superseded | Snapshot::Expired,
        )) => TeletextAuthoringStatus::GuideSourceChanged,
        // These are explicit document/read limits, distinct from a busy worker.
        Reason::ReadLimit(limit) => TeletextAuthoringStatus::GuideReadLimit(limit),
        Reason::Admission
        | Reason::Accepted(
            Accepted::Budget { .. } | Accepted::Size | Accepted::Snapshot(Snapshot::TooLarge),
        ) => TeletextAuthoringStatus::ResourceLimit,
        Reason::InvalidValue
        | Reason::MissingExpansion
        | Reason::InvalidWindow
        | Reason::DuplicateChannel
        | Reason::MissingChannel
        | Reason::Accepted(Accepted::Snapshot(Snapshot::Invalid)) => {
            TeletextAuthoringStatus::InvalidInput
        }
    }
}

fn capture_error(error: TeletextGuideCaptureError) -> TeletextAuthoringError {
    use TeletextGuideCaptureError as E;
    let status = match error {
        E::Work(error) => return work_error(&error),
        E::Candidate(error) => return channel_error(error),
        E::TimedOut => TeletextAuthoringStatus::TimedOut,
        E::SourceChanged { .. } => TeletextAuthoringStatus::GuideSourceChanged,
        E::Digest(ersatzrs_infra::xmltv::GuideSnapshotDigestError::Limit {
            dimension,
            count,
            maximum,
        }) => {
            use ersatzrs_core::repositories::{GuideReadCounter, GuideReadLimit};
            let counter = match dimension {
                "fields" => GuideReadCounter::DigestFields,
                "bytes" => GuideReadCounter::DigestBytes,
                _ => return failure(TeletextAuthoringStatus::ResourceLimit),
            };
            TeletextAuthoringStatus::GuideReadLimit(GuideReadLimit {
                counter,
                attempted: count,
                maximum,
            })
        }
        E::ChannelLimit | E::Digest(_) => TeletextAuthoringStatus::ResourceLimit,
        E::Snapshot(error) => snapshot_status(error.reason),
        E::Worker => TeletextAuthoringStatus::WorkerFailed,
        E::Clock | E::CalendarWindow | E::Locale | E::Database => {
            TeletextAuthoringStatus::Unavailable
        }
        E::Association | E::Request(_) => TeletextAuthoringStatus::InvalidInput,
    };
    failure(status)
}

async fn capture(
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    operation: &GuidePreparationContext<'_>,
) -> Result<(CapturedTeletextGuide, GuideReadBudget), TeletextAuthoringError> {
    let limits = operation
        .policy
        .guide_limits
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidPolicy))?;
    let ids = input.guide_channel_ids().unwrap_or(&[]);
    let mut read = GuideReadBudget::new_with_expansion(
        GuideReadLimits {
            max_records: limits.max_records,
            max_source_bytes: limits.max_source_bytes,
        },
        GuideExpansionLimits {
            max_nodes: limits.max_model_nodes,
            max_bytes: limits.max_model_bytes,
        },
    );
    let captured = capture_source_bound_teletext_guide_with_hold(
        pool,
        crate::host::teletext_guide::GuideChannels {
            ids,
            output: Some(input.channel_id()),
        },
        Utc::now(),
        &mut read,
        operation.deadline,
        GuideSnapshotDigestLimits {
            max_fields: limits.max_digest_fields,
            max_bytes: limits.max_digest_bytes,
        },
        operation.hold.clone(),
    )
    .await
    .map_err(capture_error)?;
    Ok((captured, read))
}

pub(super) async fn prepare_base(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextChannelSelectionSnapshot,
    operation: &Operation,
) -> Result<EncodedChannelTeletextDocumentCandidate, TeletextAuthoringError> {
    let context = GuidePreparationContext::from_operation(operation);
    let (candidate, _) = Box::pin(prepare_base_inner(
        application,
        pool,
        input,
        selection,
        &context,
    ))
    .await?;
    Ok(candidate)
}

pub(super) async fn preview_base(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selected: &TeletextChannelSelectionSnapshot,
    operation: &Operation,
    elements: &[ersatzrs_domain::TeletextAtlasElement],
) -> Result<EncodedChannelTeletextDocumentCandidate, TeletextAuthoringError> {
    let plan = super::before(
        operation.deadline,
        application.preview_teletext_instances(
            input.channel_id(),
            elements,
            input.page_layout.as_deref(),
            Utc::now(),
        ),
    )
    .await?
    .map_err(|_| failure(TeletextAuthoringStatus::CustomPagesBlocked))?;
    if !plan.is_ready() {
        return Err(failure(TeletextAuthoringStatus::CustomPagesBlocked));
    }
    let wire = (!plan.pages.is_empty()).then(|| ersatzrs_domain::TeletextCustomPagesWire {
        schema: ersatzrs_domain::TELETEXT_CUSTOM_PAGES_SCHEMA.into(),
        generation: "preview".into(),
        pages: plan.pages,
    });
    let mut selected = selected.clone();
    selected
        .bindings
        .retain(|b| !ersatzrs_domain::is_teletext_custom_pages_producer(&b.addon_id));
    if wire.is_some() {
        selected
            .bindings
            .push(ersatzrs_domain::teletext_custom_pages_selection(
                input.channel_id(),
            ));
        selected
            .bindings
            .sort_by(|a, b| a.addon_id.cmp(&b.addon_id));
    }
    let mut context = GuidePreparationContext::from_operation(operation);
    context.custom_page_source = TeletextCustomPageSource::Published(wire.as_ref());
    let (candidate, _) = Box::pin(prepare_base_inner(
        application,
        pool,
        input,
        &selected,
        &context,
    ))
    .await?;
    Ok(candidate)
}

/// Produce the same V3 document before the channel has an enabled binding.
/// The bounded invocation returns only a draft. Its configuration cannot be published.
pub(super) async fn preview_unbound_guide(
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    operation: &Operation,
) -> Result<(Vec<u8>, String), TeletextAuthoringError> {
    let context = GuidePreparationContext::from_operation(operation);
    let (captured, mut read) = capture(pool, input, &context).await?;
    let channels = captured.borrow_channels();
    let locales = super::super::teletext_guide::supported_locales();
    let generation = uuid::Uuid::new_v4().to_string();
    let mut source = captured.context(&generation, &channels, &locales);
    source.page_layout = input.page_layout.as_deref();
    let request = ersatzrs_app::teletext_guide::build_request_for_schema(&source, 3)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    let bytes = ersatzrs_infra::addons::teletext_invocation::preview_atlas_guide(
        pool.clone(),
        input.channel_id(),
        crate::host::addons::runtime_context(),
        request,
        operation.deadline,
        context.hold,
    )
    .await
    .map_err(|_| failure(TeletextAuthoringStatus::ProducerFailed))?;
    captured
        .recheck_context(&mut read)
        .await
        .map_err(capture_error)?;
    Ok((bytes, generation))
}

pub(super) async fn prepare_base_current(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextChannelSelectionSnapshot,
    context: &GuidePreparationContext<'_>,
) -> Result<
    (
        EncodedChannelTeletextDocumentCandidate,
        TeletextGuideGenerationQualification,
    ),
    TeletextAuthoringError,
> {
    let (candidate, captured) = Box::pin(prepare_base_inner(
        application,
        pool,
        input,
        selection,
        context,
    ))
    .await?;
    let deadline = context.deadline;
    let qualification =
        crate::host::teletext_work::spawn_blocking(context.hold.clone(), move || {
            current_qualification(&captured, None, deadline)
        })
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))??;
    Ok((candidate, qualification))
}

// A failed render used to bypass the final source check. When a scan or
// playout rebuild replaced the input during rendering, recapture on the next
// worker pass. Keep the original refusal if the change cannot be proven.
async fn finish_candidate<T>(
    result: Result<T, TeletextAuthoringError>,
    captured: &CapturedTeletextGuide,
    read: &mut GuideReadBudget,
    published: bool,
) -> Result<T, TeletextAuthoringError> {
    match result {
        Ok(candidate) => {
            captured
                .recheck_context(read)
                .await
                .map_err(capture_error)?;
            Ok(candidate)
        }
        Err(error)
            if published
                && matches!(
                    error.status,
                    TeletextAuthoringStatus::EncodingFailed
                        | TeletextAuthoringStatus::ResourceLimit
                ) =>
        {
            if let Err(TeletextGuideCaptureError::SourceChanged { .. }) =
                captured.recheck_context(read).await
            {
                return Err(failure(TeletextAuthoringStatus::GuideSourceChanged));
            }
            Err(error)
        }
        Err(error) => Err(error),
    }
}

async fn prepare_base_inner(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextChannelSelectionSnapshot,
    operation: &GuidePreparationContext<'_>,
) -> Result<
    (
        EncodedChannelTeletextDocumentCandidate,
        CapturedTeletextGuide,
    ),
    TeletextAuthoringError,
> {
    let (captured, mut read) = capture(pool, input, operation).await?;
    captured
        .recheck_context(&mut read)
        .await
        .map_err(capture_error)?;
    let channels = captured.borrow_channels();
    let locales = super::super::teletext_guide::supported_locales();
    let generation = uuid::Uuid::new_v4().to_string();
    let mut context = captured.context(&generation, &channels, &locales);
    context.page_layout = input.page_layout.as_deref();
    let policy = operation
        .policy
        .encoding_policy(input)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    let candidate = prepare_channel_teletext_document_candidate_with_hold(
        application,
        input.channel_id(),
        Some(input.entry_addon_id()),
        TeletextChannelDocumentPreparation {
            context: &context,
            expected_selection: Some(selection),
            custom_page_source: operation.custom_page_source,
            deadline: operation.deadline,
        },
        policy,
        operation.hold.clone(),
    )
    .await
    .map_err(channel_error);
    let candidate = finish_candidate(
        candidate,
        &captured,
        &mut read,
        matches!(
            operation.custom_page_source,
            TeletextCustomPageSource::Published(_)
        ),
    )
    .await?;
    let source = captured
        .guide_source()
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?;
    let candidate = candidate.with_guide_source(source.clone());
    Ok((candidate, captured))
}

pub(super) async fn prepare_effective(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextEffectiveChannelSelectionSnapshot,
    operation: &Operation,
) -> Result<EncodedEffectiveChannelTeletextDocumentCandidate, TeletextAuthoringError> {
    let context = GuidePreparationContext::from_operation(operation);
    let (candidate, _) = Box::pin(prepare_effective_inner(
        application,
        pool,
        input,
        selection,
        &context,
    ))
    .await?;
    Ok(candidate)
}

pub(super) async fn prepare_effective_current(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextEffectiveChannelSelectionSnapshot,
    context: &GuidePreparationContext<'_>,
) -> Result<
    (
        EncodedEffectiveChannelTeletextDocumentCandidate,
        TeletextGuideGenerationQualification,
    ),
    TeletextAuthoringError,
> {
    let (candidate, captured) = Box::pin(prepare_effective_inner(
        application,
        pool,
        input,
        selection,
        context,
    ))
    .await?;
    let deadline = context.deadline;
    let scope_expiry = selection.valid_until;
    let qualification =
        crate::host::teletext_work::spawn_blocking(context.hold.clone(), move || {
            current_qualification(&captured, scope_expiry, deadline)
        })
        .await
        .map_err(|_| failure(TeletextAuthoringStatus::WorkerFailed))??;
    Ok((candidate, qualification))
}

async fn prepare_effective_inner(
    application: &ApplicationServices,
    pool: &DbPool,
    input: &NativeTeletextAuthoringInput,
    selection: &TeletextEffectiveChannelSelectionSnapshot,
    operation: &GuidePreparationContext<'_>,
) -> Result<
    (
        EncodedEffectiveChannelTeletextDocumentCandidate,
        CapturedTeletextGuide,
    ),
    TeletextAuthoringError,
> {
    let (captured, mut read) = capture(pool, input, operation).await?;
    captured
        .recheck_context(&mut read)
        .await
        .map_err(capture_error)?;
    let channels = captured.borrow_channels();
    let locales = super::super::teletext_guide::supported_locales();
    let generation = uuid::Uuid::new_v4().to_string();
    let mut context = captured.context(&generation, &channels, &locales);
    context.page_layout = input.page_layout.as_deref();
    let policy = operation
        .policy
        .encoding_policy(input)
        .map_err(|_| failure(TeletextAuthoringStatus::InvalidInput))?;
    let candidate = match operation.custom_page_source {
        TeletextCustomPageSource::Current => {
            prepare_effective_channel_teletext_document_candidate_checked_with_hold(
                application,
                input.channel_id(),
                Some(input.entry_addon_id()),
                &context,
                policy,
                selection,
                (operation.deadline, operation.hold.clone()),
            )
            .await
            .map_err(channel_error)
        }
        TeletextCustomPageSource::Published(custom_pages) => {
            prepare_effective_channel_teletext_document_candidate_for_refresh(
                application,
                input.channel_id(),
                Some(input.entry_addon_id()),
                &context,
                policy,
                TeletextEffectiveChannelDocumentRefresh {
                    selection,
                    custom_pages,
                    deadline: operation.deadline,
                    hold: operation.hold.clone(),
                },
            )
            .await
            .map_err(channel_error)
        }
    };
    let candidate = finish_candidate(
        candidate,
        &captured,
        &mut read,
        matches!(
            operation.custom_page_source,
            TeletextCustomPageSource::Published(_)
        ),
    )
    .await?;
    let source = captured
        .guide_source()
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?;
    let candidate = candidate.with_guide_source(source.clone());
    Ok((candidate, captured))
}

fn current_qualification(
    captured: &CapturedTeletextGuide,
    scope_expiry: Option<ersatzrs_time::DateTime<Utc>>,
    deadline: Instant,
) -> Result<TeletextGuideGenerationQualification, TeletextAuthoringError> {
    super::check_deadline(deadline)?;
    let source = captured
        .guide_source()
        .ok_or_else(|| failure(TeletextAuthoringStatus::InvalidInput))?;
    let mut qualification = source
        .qualify_current(
            captured
                .snapshot()
                .channels()
                .iter()
                .flat_map(ersatzrs_infra::xmltv::CapturedGuideChannel::occurrences),
            Utc::now(),
        )
        .map_err(qualification_error)?;
    if let Some(expiry) = scope_expiry {
        qualification.valid_until = qualification.valid_until.min(expiry);
    }
    qualification
        .validate_current(Utc::now())
        .map_err(qualification_error)?;
    super::check_deadline(deadline)?;
    Ok(qualification)
}

fn qualification_error(
    error: ersatzrs_core::repositories::TeletextGuideQualificationError,
) -> TeletextAuthoringError {
    use ersatzrs_core::repositories::TeletextGuideQualificationError as Error;
    failure(match error {
        Error::Expired | Error::ClockRewind => TeletextAuthoringStatus::GuideSourceChanged,
        Error::Source(_) | Error::ContextVersion | Error::Boundary => {
            TeletextAuthoringStatus::InvalidInput
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::teletext_guide_refresh_native::GuideRefreshNativeError;
    use ersatzrs_core::repositories::{
        TeletextGuideQualificationError as Error, TeletextGuideRefreshFailure as Failure,
    };

    async fn guide_fixture() -> DbPool {
        use ersatzrs_core::repositories::{ChannelRepository as _, FfmpegProfileRepository as _};
        use ersatzrs_domain::{Channel, FFmpegProfile};
        use ersatzrs_infra::{db, repositories::make_repositories};
        use sqlx::Executor as _;

        let pool = db::init("sqlite::memory:").await.unwrap();
        for sql in [
            r#"INSERT OR IGNORE INTO "Resolution" ("Id","Name","Width","Height") VALUES (1,'Fixture',640,480)"#,
            r#"INSERT OR REPLACE INTO "ConfigElement" ("Key","Value") VALUES ('pages.language','NL_NL')"#,
        ] {
            pool.execute(sql).await.unwrap();
        }
        let repos = make_repositories(pool.clone());
        repos
            .ffmpeg_profile
            .upsert(&FFmpegProfile {
                id: 1,
                name: "Fixture".into(),
                resolution_id: 1,
                ..Default::default()
            })
            .await
            .unwrap();
        repos
            .channel
            .upsert(&Channel {
                id: 1,
                name: "Fixture".into(),
                number: "1".into(),
                ffmpeg_profile_id: 1,
                ..Default::default()
            })
            .await
            .unwrap();
        for sql in [
            r#"INSERT INTO "MediaSource" ("Id") VALUES (10)"#,
            r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (10)"#,
            r#"INSERT INTO "Library" ("Id","MediaKind","MediaSourceId","Name") VALUES (10,1,10,'Fixture')"#,
            r#"INSERT INTO "LocalLibrary" ("Id") VALUES (10)"#,
            r#"INSERT INTO "LibraryPath" ("Id","LibraryId","Path") VALUES (10,10,'media')"#,
            r#"INSERT INTO "MediaItem" ("Id","LibraryPathId") VALUES (20,10)"#,
            r#"INSERT INTO "Movie" ("Id") VALUES (20)"#,
            r#"INSERT INTO "MovieMetadata" ("Id","MovieId","DateAdded","DateUpdated","MetadataKind","Title") VALUES (30,20,'2026-01-01','2026-01-01',0,'Initial')"#,
            r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (20,1,'Classic',0)"#,
        ] {
            pool.execute(sql).await.unwrap();
        }
        pool
    }

    async fn capture_fixture(
        pool: &DbPool,
        now: ersatzrs_time::DateTime<Utc>,
        max_records: usize,
    ) -> (CapturedTeletextGuide, GuideReadBudget) {
        let mut read = GuideReadBudget::new_with_expansion(
            GuideReadLimits {
                max_records,
                max_source_bytes: 1_048_576,
            },
            GuideExpansionLimits {
                max_nodes: 100_000,
                max_bytes: 16_777_216,
            },
        );
        let captured = crate::host::teletext_guide::capture_teletext_guide(
            pool,
            &[1],
            now,
            &mut read,
            Instant::now() + std::time::Duration::from_secs(20),
        )
        .await
        .unwrap();
        (captured, read)
    }

    #[tokio::test]
    async fn guide_read_limit_large_profile_covers_capture_and_both_freshness_checks() {
        use crate::host::{
            teletext_capacity::profile,
            teletext_runtime_policy::{
                parse_native_teletext_authoring_input, parse_native_teletext_authoring_policy,
            },
        };
        use ersatzrs_core::locking::{EntityLocker, TeletextWorkGuard};
        use ersatzrs_core::programme::ProgrammeClock;
        use std::num::NonZeroU8;

        // Snapshot reads charge the whole playout before filtering the guide window.
        // Include previous short clips and 48 films across three civil dates so
        // the resulting visible guide also fits the unchanged context limit.
        let pool = guide_fixture().await;
        let (start, _) = ProgrammeClock::system()
            .unwrap()
            .calendar_day_bounds(Utc::now(), NonZeroU8::new(3).unwrap())
            .unwrap();
        sqlx::query(
            r#"WITH RECURSIVE items(i) AS (
                VALUES(-5711) UNION ALL SELECT i+1 FROM items WHERE i+1 < 48
            ), spans AS (
                SELECT i, CASE WHEN i<0 THEN 45 ELSE 5400 END AS seconds FROM items
            )
            INSERT INTO "PlayoutItem" ("PlayoutId","MediaItemId","Start","Finish","InPoint",
                "OutPoint","GuideGroup","FillerKind","DisableWatermarks")
            SELECT 20,20,datetime(?1+i*seconds,'unixepoch'),
                datetime(?1+(i+1)*seconds,'unixepoch'),'00:00:00',time(seconds,'unixepoch'),
                i+5712,0,0 FROM spans"#,
        )
        .bind(start.timestamp())
        .execute(&pool)
        .await
        .unwrap();
        let (authoring, _) = profile("tvguide-16-large").unwrap().documents().unwrap();
        let policy = parse_native_teletext_authoring_policy(&authoring).unwrap();
        let input = parse_native_teletext_authoring_input(
            r#"{"input_version":2,"channel_id":1,"entry_addon_id":"org.ersatzrs.addon.tvguide-teletext",
                "entry":{"page":200,"subcode":16},"v1_region":"western_latin",
                "resource_transmissions":[],"guide_channel_ids":[1]}"#,
            &policy,
        )
        .unwrap();
        let operation = GuidePreparationContext {
            policy: &policy,
            deadline: Instant::now() + policy.operation_timeout,
            hold: TeletextWorkGuard::try_acquire(&EntityLocker::default(), 1)
                .unwrap()
                .hold_work(),
            custom_page_source: TeletextCustomPageSource::Current,
        };
        let (captured, mut read) = capture(&pool, &input, &operation).await.unwrap();
        assert_eq!(read.usage().records, 5_763);
        let request = captured.request_bytes("large-guide", 2).unwrap();
        assert!(request.len() < policy.design.max_context_bytes);
        assert!(!captured.borrow_channels()[0].programmes.is_empty());
        captured.recheck_context(&mut read).await.unwrap();
        assert_eq!(read.usage().records, 11_526);
        finish_candidate(Ok(()), &captured, &mut read, true)
            .await
            .unwrap();
        assert_eq!(read.usage().records, 17_289);
    }

    #[tokio::test]
    async fn guide_read_limit_accounts_for_both_checks_and_distinguishes_drift() {
        use ersatzrs_core::repositories::{GuideReadCounter, GuideReadLimit};
        use sqlx::Executor as _;

        let pool = guide_fixture().await;
        let now = Utc::now();
        let (_, probe) = capture_fixture(&pool, now, 1000).await;
        let single = probe.usage().records;
        assert!(single > 1);
        let exact = single * 3;
        let (captured, mut read) = capture_fixture(&pool, now, exact - 1).await;
        captured.recheck_context(&mut read).await.unwrap();
        assert_eq!(read.usage().records, single * 2);
        let error = finish_candidate(Ok(()), &captured, &mut read, true)
            .await
            .unwrap_err();
        assert_eq!(
            GuideRefreshNativeError::from_authoring(&error).failure(),
            Failure::ReadLimit(GuideReadLimit {
                counter: GuideReadCounter::Records,
                attempted: exact,
                maximum: exact - 1
            })
        );

        let (captured, mut read) = capture_fixture(&pool, now, exact).await;
        captured.recheck_context(&mut read).await.unwrap();
        finish_candidate(Ok(()), &captured, &mut read, true)
            .await
            .unwrap();
        assert_eq!(read.usage().records, exact);

        let (captured, mut read) = capture_fixture(&pool, now, exact).await;
        captured.recheck_context(&mut read).await.unwrap();
        pool.execute(r#"UPDATE "Channel" SET "Name"='Updated' WHERE "Id"=1"#)
            .await
            .unwrap();
        let changed = finish_candidate(Ok(()), &captured, &mut read, true)
            .await
            .unwrap_err();
        assert_eq!(
            GuideRefreshNativeError::from_authoring(&changed).failure(),
            Failure::SourceUnavailable
        );
    }

    #[tokio::test]
    async fn refresh_rechecks_failed_render_after_scan_and_playout_changes() {
        use ersatzrs_core::repositories::PlayoutRepository as _;
        use ersatzrs_domain::PlayoutItem;
        use ersatzrs_infra::repositories::make_repositories;
        use sqlx::Executor as _;

        let pool = guide_fixture().await;
        let repos = make_repositories(pool.clone());
        let now = Utc::now();
        let minutes = ersatzrs_time::Duration::minutes;
        let mut item = PlayoutItem {
            id: 40,
            playout_id: 20,
            media_item_id: 20,
            guide_group: 7,
            start: now - minutes(5),
            finish: now + minutes(5),
            out_point: minutes(10),
            ..Default::default()
        };
        repos.playout.upsert_item(&item).await.unwrap();
        let (captured, mut read) = capture_fixture(&pool, now, 1000).await;
        let failed = || Err::<(), _>(failure(TeletextAuthoringStatus::ResourceLimit));
        let classify = |error| GuideRefreshNativeError::from_authoring(&error).failure();
        assert_eq!(
            classify(
                finish_candidate(failed(), &captured, &mut read, true)
                    .await
                    .unwrap_err()
            ),
            Failure::NeedsReview
        );
        // Model the startup interleaving between capture and completion.
        pool.execute(r#"UPDATE "MovieMetadata" SET "Title"='Rescanned' WHERE "Id"=30"#)
            .await
            .unwrap();
        item.finish = now + minutes(6);
        item.out_point = minutes(11);
        repos.playout.upsert_item(&item).await.unwrap();
        assert_eq!(
            classify(
                finish_candidate(failed(), &captured, &mut read, true)
                    .await
                    .unwrap_err()
            ),
            Failure::SourceUnavailable
        );
        assert_eq!(
            classify(
                finish_candidate(failed(), &captured, &mut read, false)
                    .await
                    .unwrap_err()
            ),
            Failure::NeedsReview
        );
        let invalid = Err::<(), _>(failure(TeletextAuthoringStatus::InvalidPages));
        assert_eq!(
            classify(
                finish_candidate(invalid, &captured, &mut read, true)
                    .await
                    .unwrap_err()
            ),
            Failure::NeedsReview
        );
    }

    #[test]
    fn refresh_retries_programme_boundary_and_recapture_drift_only() {
        use ersatzrs_infra::external_json::snapshot::{AcceptedSnapshotError, SnapshotError};
        let classify = |error| GuideRefreshNativeError::from_authoring(&error).failure();
        let external = |error| {
            failure(snapshot_status(GuideSnapshotFailure::Accepted(
                AcceptedSnapshotError::Snapshot(error),
            )))
        };
        for error in [
            external(SnapshotError::Database),
            external(SnapshotError::Superseded),
            failure(snapshot_status(GuideSnapshotFailure::MissingAccepted)),
            qualification_error(Error::Expired),
            capture_error(TeletextGuideCaptureError::SourceChanged {
                channel_id: Some(7),
            }),
            capture_error(TeletextGuideCaptureError::SourceChanged { channel_id: None }),
        ] {
            assert_eq!(classify(error), Failure::SourceUnavailable);
        }
        for error in [
            external(SnapshotError::Invalid),
            failure(snapshot_status(GuideSnapshotFailure::InvalidValue)),
            qualification_error(Error::Boundary),
            failure(TeletextAuthoringStatus::SelectionChanged),
        ] {
            assert_eq!(classify(error), Failure::NeedsReview);
        }
    }
}
