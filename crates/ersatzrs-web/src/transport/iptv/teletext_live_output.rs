//! Response-owned accepted selection on one qualified final MPEG-TS clock.
//!
//! Initially absent output keeps its original PSI and AV. Changes use existing
//! application validation and safe pump boundaries; pending documents never
//! become output. Each response owns its own bounded recovery monitor.

use std::sync::Arc;

use ersatzrs_app::{teletext_design_documents::TeletextDesignDocumentBudget, ApplicationServices};
use ersatzrs_ffmpeg::FfmpegCommand;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    time::Instant,
};

use crate::host::{
    teletext_channel_documents::TeletextChannelDocumentEncodingPolicy,
    teletext_generations::AcceptedTeletextOutputCandidate,
};

use super::{
    teletext_accepted_output::source_error,
    teletext_binding::TeletextOutputBinding,
    teletext_optional_output::{
        forward_live_seeded_attempt, replay_direct_prefix, LiveAttempt, OptionalTeletextOutput,
    },
    teletext_output::TeletextPumpError,
    teletext_selected_output::SelectedTeletextOutputCandidate,
    teletext_source_policy::{TeletextQualifiedSourcePolicy, TeletextSourcePolicy},
    teletext_source_probe::{
        probe_teletext_source_optional, TeletextSourceProbeAdmission, TeletextSourceProbeError,
        TeletextSourceProbeFailure, TeletextSourceProbePolicy,
    },
};

#[path = "teletext_accepted_updates.rs"]
mod updates;
use updates::{start_accepted_updates, TeletextAcceptedUpdatesContext};
pub use updates::{TeletextAcceptedUpdatePolicy, TeletextAcceptedUpdatesConfigurationError};

/// Explicit native dependencies and initial sealed content, without a running
/// task. Forwarding starts a fresh monitor owned by that actual response.
pub struct TeletextLiveOutputIntent {
    trace_id: uuid::Uuid,
    context: TeletextAcceptedUpdatesContext,
    initial: Option<Arc<SelectedTeletextOutputCandidate>>,
}

impl TeletextLiveOutputIntent {
    /// Keep host-selected bounds and optional already accepted native content.
    /// This does not accept, install or invoke a package.
    /// # Errors
    /// Rejects invalid channel/budget and candidates belonging to another channel.
    pub fn new(
        application: Arc<ApplicationServices>,
        channel_id: i64,
        budget: TeletextDesignDocumentBudget,
        encoding: TeletextChannelDocumentEncodingPolicy,
        source: TeletextSourcePolicy,
        timing: TeletextAcceptedUpdatePolicy,
        initial: Option<Arc<AcceptedTeletextOutputCandidate>>,
    ) -> Result<Self, TeletextPumpError> {
        Self::new_selected(
            application,
            channel_id,
            budget,
            encoding,
            source,
            timing,
            initial
                .map(|candidate| Arc::new(SelectedTeletextOutputCandidate::Base(candidate, None))),
        )
    }

    /// Internal ordinary-route selection includes sealed scoped absence.
    pub(crate) fn new_selected(
        application: Arc<ApplicationServices>,
        channel_id: i64,
        budget: TeletextDesignDocumentBudget,
        encoding: TeletextChannelDocumentEncodingPolicy,
        source: TeletextSourcePolicy,
        timing: TeletextAcceptedUpdatePolicy,
        initial: Option<Arc<SelectedTeletextOutputCandidate>>,
    ) -> Result<Self, TeletextPumpError> {
        if channel_id <= 0
            || budget.max_serialized_bytes == 0
            || initial.as_ref().is_some_and(|candidate| {
                candidate.generation().request.channel_id != channel_id
                    || candidate.channel_id() != channel_id
            })
        {
            return Err(TeletextPumpError::Configuration);
        }
        Ok(Self {
            trace_id: uuid::Uuid::new_v4(),
            context: TeletextAcceptedUpdatesContext {
                application,
                channel_id,
                budget,
                encoding,
                source,
                timing,
                guide: None,
            },
            initial,
        })
    }

    /// Opt in to independently bounded guide-source recovery; legacy constructors
    /// remain static-only unless the composition root supplies these dependencies.
    pub(super) fn with_guide_runtime(
        mut self,
        guide: Option<Arc<super::teletext_selected_output::GuideRuntime>>,
    ) -> Self {
        self.context.guide = guide;
        self
    }

    pub(in crate::transport::iptv) const fn trace_id(&self) -> uuid::Uuid {
        self.trace_id
    }

    /// Channel isolation is checked again by the actual route owner.
    #[must_use]
    pub const fn channel_id(&self) -> i64 {
        self.context.channel_id
    }

    async fn probe_with_initial(
        &self,
        source: &mut (impl AsyncRead + Unpin),
        elementary_pid: u16,
        policy: TeletextSourceProbePolicy,
        deadline: Instant,
    ) -> Result<
        (
            TeletextSourceProbeAdmission,
            Option<Arc<updates::NativeCandidate>>,
        ),
        TeletextSourceProbeFailure,
    > {
        let probe = probe_teletext_source_optional(source, None, elementary_pid, policy);
        let Some(candidate) = self.initial.as_ref() else {
            return Ok((probe.await?, None));
        };
        // An absent initial authority starts this output without teletext.
        // Record which fence declined it; the events carry no content.
        let started = Instant::now();
        let declined = |stage: &'static str| {
            tracing::debug!(
                target: "ersatzrs_web::transport::iptv::teletext_provenance",
                event = "initial_authority_declined",
                stage,
                intent_id = %self.trace_id,
                channel_id = self.context.channel_id,
                elapsed_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                remaining_ms = u64::try_from(
                    deadline.saturating_duration_since(Instant::now()).as_millis()
                )
                .unwrap_or(u64::MAX),
                "teletext output starts without its initial authority"
            );
        };
        // Preparing custom fields may take longer than the first packet's delivery
        // allowance. Start it while waiting for FFmpeg's PSI on the original clock.
        let prepare = async {
            if !candidate
                .confirm(
                    &self.context.application,
                    self.context.budget.max_serialized_bytes,
                    deadline.into_std(),
                )
                .await
            {
                declined("confirm-before-prepare");
                return Ok(None);
            }
            let prepared = updates::NativeCandidate::prepare(
                &self.context,
                Arc::clone(candidate),
                None,
                deadline,
            )
            .await
            .inspect_err(|_| declined("prepare"))
            .ok();
            Ok(prepared)
        };
        let (admitted, prepared) = tokio::try_join!(biased; probe, prepare)?;
        let Some(prepared) = prepared else {
            return Ok((admitted, None));
        };
        // Publication or derived fields may have changed while either operation waited.
        let confirmed = candidate
            .confirm(
                &self.context.application,
                self.context.budget.max_serialized_bytes,
                deadline.into_std(),
            )
            .await;
        if !confirmed {
            declined("confirm-after-prepare");
            return Ok((admitted, None));
        }
        if !prepared.fields_current_at(ersatzrs_time::Utc::now()) {
            declined("fields-stale");
            return Ok((admitted, None));
        }
        Ok((admitted, Some(prepared)))
    }
}

fn log_live_rejected(
    intent: &TeletextLiveOutputIntent,
    stage: &'static str,
    error: &TeletextPumpError,
) {
    tracing::debug!(
        target: "ersatzrs_web::transport::iptv::teletext_provenance",
        event = "live_rejected_before_commitment",
        stage,
        intent_id = %intent.trace_id,
        channel_id = intent.context.channel_id,
        %error,
        "live teletext output replays the unchanged source"
    );
}

/// Forward one source and one sink with response-owned accepted-state recovery.
/// Qualification/probe rejection before commitment replays the original prefix.
/// Off remains a qualified absent gate, allowing later explicit accepted output
/// without restarting `FFmpeg` or rebasing source PCR. Dropping this future aborts
/// its monitor; real blocking workers retain their existing admission ownership.
/// # Errors
/// Source and sink errors propagate. Only bounded, recoverable transport shortages retry.
pub async fn forward_live_teletext_output(
    source: &mut (impl AsyncRead + Unpin),
    sink: &mut (impl AsyncWrite + Unpin),
    command: &FfmpegCommand,
    intent: &TeletextLiveOutputIntent,
    deadline: Instant,
) -> Result<OptionalTeletextOutput, TeletextPumpError> {
    let qualified = command
        .mpegts_output_policy()
        .and_then(|command| intent.context.source.qualify(command).ok());
    let Some(qualified) = qualified else {
        log_live_rejected(intent, "qualify", &TeletextPumpError::Configuration);
        return Ok(OptionalTeletextOutput {
            bytes: replay_direct_prefix(source, sink, Vec::new()).await?,
            rejection: Some(TeletextPumpError::Configuration),
        });
    };
    let mut deadline = deadline;
    let mut forwarded = 0_u64;
    let mut last_rejection = None;
    loop {
        let attempt = Box::pin(forward_live_attempt(
            source, sink, qualified, intent, deadline,
        ))
        .await;
        let attempt = match attempt {
            Err(TeletextPumpError::EmptyOutput) if forwarded > 0 => {
                return Ok(OptionalTeletextOutput {
                    bytes: forwarded,
                    rejection: last_rejection,
                });
            }
            result => result?,
        };
        match attempt {
            LiveAttempt::Finished(mut result) => {
                result.bytes = result
                    .bytes
                    .checked_add(forwarded)
                    .ok_or(TeletextPumpError::Configuration)?;
                return Ok(result);
            }
            LiveAttempt::Retry { raw, error } => {
                log_live_rejected(intent, "retry", &error);
                let (written, eof) = pass_until_retry(
                    source,
                    sink,
                    &raw,
                    intent.context.timing.poll_interval(),
                    qualified.limits().first_byte_timeout,
                )
                .await?;
                forwarded = forwarded
                    .checked_add(written)
                    .ok_or(TeletextPumpError::Configuration)?;
                if eof {
                    return Ok(OptionalTeletextOutput {
                        bytes: forwarded,
                        rejection: Some(error),
                    });
                }
                last_rejection = Some(error);
                deadline = Instant::now()
                    .checked_add(qualified.limits().probe_maximum_time)
                    .ok_or(TeletextPumpError::Configuration)?;
            }
        }
    }
}

// Forward the uncommitted journal exactly once. Keep serving the same source
// during backoff, including any fragment up to the next TS packet boundary.
async fn pass_until_retry(
    source: &mut (impl AsyncRead + Unpin),
    sink: &mut (impl AsyncWrite + Unpin),
    prefix: &[u8],
    backoff: std::time::Duration,
    read_timeout: std::time::Duration,
) -> Result<(u64, bool), TeletextPumpError> {
    let retry_at = Instant::now()
        .checked_add(backoff)
        .ok_or(TeletextPumpError::Configuration)?;
    let mut written = prefix.len() as u64;
    sink.write_all(prefix)
        .await
        .map_err(|e| TeletextPumpError::Write(e.kind()))?;
    sink.flush()
        .await
        .map_err(|e| TeletextPumpError::Write(e.kind()))?;
    let mut buffer = vec![0_u8; 188 * 32];
    loop {
        let aligning = Instant::now() >= retry_at;
        let (limit, deadline) = if aligning {
            let partial = (written % 188) as usize;
            if partial == 0 {
                return Ok((written, false));
            }
            (
                188 - partial,
                retry_at
                    .checked_add(read_timeout)
                    .ok_or(TeletextPumpError::Configuration)?,
            )
        } else {
            (buffer.len(), retry_at)
        };
        let n = match tokio::time::timeout_at(deadline, source.read(&mut buffer[..limit])).await {
            Ok(read) => read.map_err(|error| TeletextPumpError::Read(error.kind()))?,
            Err(_) if !aligning => continue,
            Err(_) => return Err(TeletextPumpError::Read(std::io::ErrorKind::TimedOut)),
        };
        if n == 0 {
            return Ok((written, true));
        }
        sink.write_all(&buffer[..n])
            .await
            .map_err(|e| TeletextPumpError::Write(e.kind()))?;
        sink.flush()
            .await
            .map_err(|e| TeletextPumpError::Write(e.kind()))?;
        written = written
            .checked_add(n as u64)
            .ok_or(TeletextPumpError::Configuration)?;
    }
}

async fn forward_live_attempt(
    source: &mut (impl AsyncRead + Unpin),
    sink: &mut (impl AsyncWrite + Unpin),
    qualified: TeletextQualifiedSourcePolicy,
    intent: &TeletextLiveOutputIntent,
    deadline: Instant,
) -> Result<LiveAttempt, TeletextPumpError> {
    let limits = qualified.limits();
    let probe_deadline = Instant::now()
        .checked_add(limits.probe_maximum_time)
        .ok_or(TeletextPumpError::Configuration)?
        .min(deadline);
    // Discover the actual unchanged source independently of optional content.
    // The seeded gate checks authored PMT capacity before its first sink write.
    let (admitted, initial) = match intent
        .probe_with_initial(
            source,
            limits.elementary_pid,
            TeletextSourceProbePolicy {
                maximum_bytes: limits.probe_maximum_bytes,
                deadline: probe_deadline,
                first_byte_timeout: limits.first_byte_timeout,
            },
            deadline,
        )
        .await
    {
        Ok(admitted) => admitted,
        Err(failure) => {
            let retry = matches!(
                failure.reason,
                TeletextSourceProbeError::Capacity | TeletextSourceProbeError::Deadline
            );
            let (error, terminal) = source_error(failure.reason);
            if retry {
                return Ok(LiveAttempt::Retry {
                    raw: failure.raw_prefix,
                    error,
                });
            }
            if terminal {
                return Err(error);
            }
            log_live_rejected(intent, "probe", &error);
            return Ok(LiveAttempt::Finished(OptionalTeletextOutput {
                bytes: replay_direct_prefix(source, sink, failure.raw_prefix).await?,
                rejection: Some(error),
            }));
        }
    };
    let binding = qualified
        .output_config(&admitted.plan)
        .map_err(|_| TeletextPumpError::Configuration)
        .and_then(
            |config| match initial.as_ref().and_then(|candidate| candidate.service()) {
                Some(service) => TeletextOutputBinding::new_authored_shared(
                    config,
                    Arc::clone(service),
                    limits.first_byte_timeout,
                ),
                None => TeletextOutputBinding::new_absent(config, limits.first_byte_timeout),
            },
        );
    let binding = match binding {
        Ok(binding) => binding,
        Err(error) => {
            log_live_rejected(intent, "binding", &error);
            return Ok(LiveAttempt::Finished(OptionalTeletextOutput {
                bytes: replay_direct_prefix(source, sink, admitted.prefix.into_bytes()).await?,
                rejection: Some(error),
            }));
        }
    };
    let (control, _owner) = start_accepted_updates(intent.context.clone(), initial)
        .map_err(|_| TeletextPumpError::Configuration)?;
    tracing::debug!(
        target: "ersatzrs_web::transport::iptv::teletext_provenance",
        event = "monitor_owner_link",
        intent_id = %intent.trace_id(),
        proposal_slot = %control.trace_id(),
        channel_id = intent.channel_id(),
        "teletext monitor belongs to this live output intent"
    );
    let binding = binding.with_control(control);
    forward_live_seeded_attempt(
        source,
        sink,
        &binding,
        admitted.prefix,
        limits.startup_maximum_bytes,
    )
    .await
}

#[cfg(test)]
#[path = "teletext_live_recovery_tests.rs"]
mod recovery_tests;
