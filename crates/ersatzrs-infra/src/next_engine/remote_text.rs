//! Single-open remote text adapter. The dynamic worker requests the next
//! interval only after finishing the previous one (ADR 0154).
mod cues;
mod ingest;

use super::{
    dynamic_projection::Snapshot,
    host::{NextHost, NextStart},
    protocol::{PlayoutItem, Source, Track},
    remote_projection::ProducerContext,
    selection,
};
use crate::remote_stream::RemoteStreamError;
use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_time::{DateTime, Utc};
use std::path::Path;
use tokio::{
    sync::{watch, Mutex},
    time::Instant,
};

pub(super) fn unavailable() -> RepositoryError {
    RepositoryError::unavailable(
        "Next remote text subtitles",
        "the selected embedded text could not be prepared from the active stream",
    )
}

pub(super) fn selected(projection: &selection::DeferredProjection) -> bool {
    projection.selected_subtitle.as_ref().is_some_and(|s| {
        s.subtitle_kind == crate::metadata::subtitle_kind::EMBEDDED && !s.is_image()
    })
}

#[derive(Default)]
pub(super) struct Session {
    current: Mutex<Option<Occurrence>>,
    closed: watch::Sender<bool>,
}

// Reserve before opening. Even an interrupted or failed callback must not
// reopen an ordinary producer on a retry for the same occurrence.
struct Occurrence {
    publication: String,
    id: String,
    start: DateTime<Utc>,
    position: DateTime<Utc>,
    last: Option<PlayoutItem>,
    stream: Option<ingest::Stream>,
}

impl Occurrence {
    fn replaces(&self, item: &PlayoutItem, now: DateTime<Utc>) -> Result<bool> {
        if now < self.position {
            return Err(unavailable());
        }
        Ok(self.id != item.id || self.start != item.start)
    }
}

impl Session {
    pub(super) async fn shutdown(&self) -> std::result::Result<(), RemoteStreamError> {
        self.closed.send_replace(true);
        let mut current = self.current.lock().await;
        if let Some(stream) = current.as_mut().and_then(|c| c.stream.as_mut()) {
            stream.shutdown().await?;
        }
        *current = None;
        Ok(())
    }
}

impl NextHost {
    #[allow(
        clippy::too_many_arguments,
        reason = "Use the same authenticated session, occurrence, selection and deadline as producer playback."
    )]
    pub(super) async fn resolve_remote_text(
        &self,
        before: Snapshot,
        context: ProducerContext,
        request: &NextStart,
        instance: uuid::Uuid,
        audio: Option<usize>,
        now: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<PlayoutItem> {
        let transfers = self
            .dynamic_contexts
            .lock()
            .await
            .get(&instance)
            .map(|c| c.transfers.clone())
            .ok_or_else(unavailable)?;
        let session = &transfers.remote_text;
        let mut closed = session.closed.subscribe();
        let mut current = session.current.lock().await;
        let item = &before.projection.item;
        if *closed.borrow() || now < item.start || now >= item.finish {
            return Err(unavailable());
        }
        let publication = &before.identity.descriptor;
        let validate =
            || self.validate_producer_publication(&before, &context, request, instance, audio);
        let prepare = async {
            let replace = match current.as_ref() {
                None => true,
                Some(previous) => previous.replaces(item, now)?,
            };
            if replace {
                // A schedule edit may replace the programme before its old
                // finish. Validate after waiting for the lock and before
                // retiring the current source, even on a queued callback.
                validate().await?;
                if let Some(stream) = current.as_mut().and_then(|c| c.stream.as_mut()) {
                    stream.shutdown().await.map_err(|_| unavailable())?;
                }
                let occurrence = current.insert(Occurrence {
                    publication: publication.clone(),
                    id: item.id.clone(),
                    start: item.start,
                    position: now,
                    last: None,
                    stream: None,
                });
                let input = if context.direct_live {
                    text_input(before.projection.item.clone())?
                } else {
                    Box::pin(self.open_text_producer(
                        &before, &context, request, instance, audio, now, deadline,
                    ))
                    .await?
                };
                occurrence.stream = Some(ingest::Stream::start(
                    &request.ffmpeg,
                    input,
                    item.finish - now,
                )?);
            }
            let occurrence = current.as_mut().ok_or_else(unavailable)?;
            if &occurrence.publication != publication {
                return Err(unavailable());
            }
            // A retry after a lost response must see the same files without
            // consuming the following interval or restarting the producer.
            if let Some(last) = &occurrence.last {
                if last.start == now {
                    validate().await?;
                    return Ok(last.clone());
                }
                if last.finish != now {
                    return Err(unavailable());
                }
            }
            let first = occurrence.last.take().is_none();
            let stream = occurrence.stream.as_mut().ok_or_else(unavailable)?;
            let mut cancel = stream.cancel_on_drop();
            let window = stream.window(&request.ffmpeg, deadline).await?;
            if first && context.direct_live {
                stream
                    .helpers
                    .scope(window.verify_tracks(request, &before.projection, &context, audio))
                    .await?;
            }
            let result = window.project(item, now)?;
            // A live window can take seconds. Never hand a stale track or
            // source to the worker after a schedule edit or session teardown.
            validate().await?;
            occurrence.position = now;
            occurrence.last = Some(result.clone());
            cancel.disarm();
            Ok(result)
        };
        tokio::select! {
            biased;
            _=closed.changed()=>Err(unavailable()),
            result=prepare=>result,
        }
    }
}

pub(super) type Input = (Source, u32, Option<u32>, u32);

/// Keep global indexes from the same input. A generated silence track
/// has no corresponding index in the multiplexed source.
pub(super) fn text_input(item: PlayoutItem) -> Result<Input> {
    let tracks = item.tracks.ok_or_else(unavailable)?;
    let video = tracks.video.ok_or_else(unavailable)?;
    let Some(source @ (Source::Http { .. } | Source::Rtsp { .. })) = video.source else {
        return Err(unavailable());
    };
    let audio = tracks.audio.ok_or_else(unavailable)?;
    let audio = match audio.source {
        Some(Source::Http { .. } | Source::Rtsp { .. }) => {
            Some(audio.stream_index.ok_or_else(unavailable)?)
        }
        Some(Source::Lavfi { .. }) => None,
        _ => return Err(unavailable()),
    };
    Ok((
        source,
        video.stream_index.ok_or_else(unavailable)?,
        audio,
        tracks
            .subtitle
            .and_then(|t| t.stream_index)
            .ok_or_else(unavailable)?,
    ))
}

struct Window {
    video: std::path::PathBuf,
    subtitle: Option<std::path::PathBuf>,
    audio: bool,
    start_ms: u64,
    end_ms: u64,
}

impl Window {
    // Direct live URLs cannot be probed independently. Check the first
    // closed remux before trusting a potentially stale published index.
    async fn verify_tracks(
        &self,
        request: &NextStart,
        projection: &selection::DeferredProjection,
        context: &ProducerContext,
        audio: Option<usize>,
    ) -> Result<()> {
        use ersatzrs_domain::MediaStreamKind;
        let probe = crate::ffprobe::FfprobeExtractor::new(
            request.ffprobe.to_str().ok_or_else(unavailable)?,
        )
        .extract(&self.video)
        .await
        .map_err(|_| unavailable())?;
        let track = |index, kind| {
            probe
                .streams
                .iter()
                .find(|s| s.index == index && s.kind == kind)
                .ok_or_else(unavailable)
        };
        track(0, MediaStreamKind::Video)?;
        let subtitle = projection
            .selected_subtitle
            .as_ref()
            .ok_or_else(unavailable)?;
        let actual = track(if self.audio { 2 } else { 1 }, MediaStreamKind::Subtitle)?;
        if !super::producer_host::embedded_tracks::same_selection(subtitle, actual) {
            return Err(unavailable());
        }
        if let Some(index) = audio {
            let expected = context
                .previous_audio
                .iter()
                .find(|s| s.index == index)
                .ok_or_else(unavailable)?;
            check_audio_identity(
                expected.language.as_deref(),
                expected.title.as_deref(),
                track(1, MediaStreamKind::Audio)?,
            )?;
        }
        Ok(())
    }

    fn project(&self, original: &PlayoutItem, now: DateTime<Utc>) -> Result<PlayoutItem> {
        let mut item = original.clone();
        let remaining =
            u64::try_from((item.finish - now).num_milliseconds()).map_err(|_| unavailable())?;
        let duration = self.end_ms.saturating_sub(self.start_ms).min(remaining);
        if duration == 0 {
            return Err(unavailable());
        }
        // Next caches Convert results by returned item ID, independently of
        // the immutable dynamic parent ID used to request the next interval.
        item.id = format!("{}-{}", item.id, uuid::Uuid::new_v4());
        item.start = now;
        if duration < remaining {
            item.finish = now
                + ersatzrs_time::Duration::milliseconds(
                    i64::try_from(duration).map_err(|_| unavailable())?,
                );
        }
        item.source = None;
        let tracks = item.tracks.as_mut().ok_or_else(unavailable)?;
        let local = |path: &Path, index, subtitle: bool| -> Result<Track> {
            Ok(Track {
                stream_index: Some(index),
                source: Some(Source::Local {
                    path: dunce::simplified(path)
                        .to_str()
                        .ok_or_else(unavailable)?
                        .to_owned(),
                    in_point_ms: Some(self.start_ms),
                    out_point_ms: Some(self.start_ms + duration),
                    probe_hint: if subtitle {
                        super::probe_hint::text_subtitle(Some("srt"))
                    } else {
                        None
                    },
                }),
            })
        };
        tracks.video = Some(local(&self.video, 0, false)?);
        tracks.audio = Some(if self.audio {
            local(&self.video, 1, false)?
        } else {
            selection::silent_audio(duration)
        });
        tracks.subtitle = self
            .subtitle
            .as_deref()
            .map(|p| local(p, 0, true))
            .transpose()?;
        Ok(item)
    }
}

fn check_audio_identity(
    language: Option<&str>,
    title: Option<&str>,
    actual: &ersatzrs_domain::MediaStream,
) -> Result<()> {
    let normalize = |s: &str| {
        ersatzrs_core::language_codes::canonical_language_code(s.trim())
            .unwrap_or_else(|| s.trim().to_ascii_lowercase())
    };
    if language
        .filter(|s| !s.trim().is_empty())
        .is_some_and(|s| Some(normalize(s)) != actual.language.as_deref().map(normalize))
        || title.filter(|s| !s.trim().is_empty()).is_some_and(|s| {
            !actual
                .title
                .as_deref()
                .is_some_and(|t| s.trim().eq_ignore_ascii_case(t.trim()))
        })
    {
        return Err(unavailable());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_replacement_can_start_before_the_previous_finish_without_replaying_old_callbacks() {
        let start = Utc::now();
        let now = start + ersatzrs_time::Duration::seconds(4);
        let current = Occurrence {
            publication: "digest".into(),
            id: "first".into(),
            start,
            position: now,
            stream: None,
            last: None,
        };
        let mut item = PlayoutItem {
            id: "first".into(),
            start,
            finish: start + ersatzrs_time::Duration::seconds(20),
            tracks: None,
            source: None,
            watermark: None,
            graphics: vec![],
        };
        assert!(!current.replaces(&item, now).unwrap());
        item.id = "second".into();
        assert!(current.replaces(&item, now).unwrap());
        assert!(current.replaces(&item, start).is_err());
    }

    #[test]
    fn live_audio_must_still_match_the_published_language_and_title() {
        let stream = ersatzrs_domain::MediaStream {
            language: Some("nld".into()),
            title: Some("Dutch".into()),
            ..Default::default()
        };
        check_audio_identity(Some("nl"), Some("Dutch"), &stream).unwrap();
        assert!(check_audio_identity(Some("eng"), None, &stream).is_err());
        assert!(check_audio_identity(Some("nl"), Some("Commentary"), &stream).is_err());
    }
}
