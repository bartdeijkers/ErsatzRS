//! Session-owned ordinary installed producers; no independent probe or script fallback.
use ersatzrs_time::{DateTime, Utc};
use std::collections::BTreeMap;
type ProducerTiming = (
    std::time::Duration,
    RemoteStreamLiveness,
    BTreeMap<u32, bool>,
);
use ersatzrs_core::repositories::{RepositoryError, Result};
use ersatzrs_domain::RemoteStreamLiveness;
use tokio::{sync::oneshot, time::Instant};

use super::{
    dynamic_projection::Snapshot,
    host::{NextHost, NextStart},
    protocol,
    remote_projection::ProducerContext,
    remote_text::{text_input, Input as TextInput},
    retained_host::{install_fresh_tracks, PendingClaim},
    session_transfers::{PreparedTransferMedia, TransferBinding},
};
use crate::{
    ffprobe::FfprobeExtractor,
    remote_stream::{
        PreparedRemoteStreamInput, RemoteStreamError, RemoteStreamSource, RemoteStreamSpawnContext,
    },
};

// An ordinary managed producer may have no catalogue tracks until the
// session-owned probe completes. The validated descriptor already binds
// these preferences. Never reinterpret a pin, custom selection or a
// previously published audio choice as an automatic request.
pub(super) struct AutomaticAudio {
    language: Option<String>,
    title: Option<String>,
}

impl AutomaticAudio {
    pub(super) fn new(
        channel: &ersatzrs_domain::Channel,
        item: &ersatzrs_domain::PlayoutItem,
        preferences: &crate::ffmpeg_config::PlaybackLanguagePreferences,
    ) -> Option<Self> {
        if item.pinned_stream_selection.is_some()
            || channel.stream_selector_mode != ersatzrs_domain::ChannelStreamSelectorMode::Default
        {
            return None;
        }
        let title = item
            .preferred_audio_title
            .as_ref()
            .or(channel.preferred_audio_title.as_ref())
            .cloned();
        let language = preferences.audio_language(
            item.preferred_audio_language_code.as_deref(),
            channel.preferred_audio_language_code.as_deref(),
            title.as_deref(),
            ersatzrs_domain::StreamingMode::HttpLiveStreamingSegmenter,
        );
        Some(Self { language, title })
    }

    fn apply(
        &self,
        tracks: &mut protocol::Tracks,
        probe: &crate::ffprobe::FfprobeMediaVersion,
        source: protocol::Source,
    ) -> Result<()> {
        if let Some(index) = self.select(probe)? {
            tracks.audio = Some(protocol::Track {
                source: Some(source),
                stream_index: Some(index),
            });
        }
        Ok(())
    }

    fn select(&self, probe: &crate::ffprobe::FfprobeMediaVersion) -> Result<Option<u32>> {
        let streams = crate::playback::source_audio_streams_from_probe(probe)?;
        crate::playback::select_playback_audio_stream_index(
            &streams,
            self.language.as_deref(),
            self.title.as_deref(),
        )
        .or_else(|| streams.first().map(|stream| stream.index))
        .map(|index| u32::try_from(index).map_err(|_| unavailable()))
        .transpose()
    }
}

enum ProducerCaption {
    Embedded(crate::playback::PlaybackSubtitle),
    Generated(protocol::Track),
    Sidecar(Option<protocol::Track>),
}

fn embedded_text(
    projection: &super::selection::DeferredProjection,
) -> Result<crate::playback::PlaybackSubtitle> {
    let mut selected = projection
        .selected_subtitle
        .as_ref()
        .filter(|selected| {
            selected.subtitle_kind == crate::metadata::subtitle_kind::EMBEDDED
                && !selected.is_image()
        })
        .cloned()
        .ok_or_else(unavailable)?;
    // The catalogue can use file extensions. The fresh prefix uses FFprobe names.
    match selected.codec.as_deref() {
        Some("srt") => selected.codec = Some("subrip".into()),
        Some("vtt") => selected.codec = Some("webvtt".into()),
        _ => {}
    }
    Ok(selected)
}

impl NextHost {
    #[allow(
        clippy::too_many_arguments,
        reason = "Producer resolution carries the source, session, selected tracks, and deadline."
    )]
    pub(super) async fn resolve_producer(
        &self,
        before: Snapshot,
        context: ProducerContext,
        request: &NextStart,
        instance: uuid::Uuid,
        audio: Option<usize>,
        now: DateTime<Utc>,
        deadline: Instant,
        single_use: bool,
    ) -> Result<protocol::PlayoutItem> {
        let (image, sidecar) =
            producer_subtitles(&before.projection, &context.media.path, now, deadline).await?;
        let generated = context.origin.credits_at(&before.projection, now)?;
        let caption = if let Some(selected) = image {
            ProducerCaption::Embedded(selected)
        } else if let Some(track) = generated {
            ProducerCaption::Generated(track)
        } else {
            ProducerCaption::Sidecar(sidecar)
        };
        self.publish_producer(
            &before, &context, request, instance, audio, now, deadline, caption, single_use, Ok,
        )
        .await
    }

    /// Hand one authenticated transfer to the host adapter with global indexes
    /// from that exact producer's prefix. The remaining seek stays on the source.
    #[allow(
        clippy::too_many_arguments,
        reason = "The adapter must use the same session, selection and deadline as Next."
    )]
    pub(super) async fn open_text_producer(
        &self,
        before: &Snapshot,
        context: &ProducerContext,
        request: &NextStart,
        instance: uuid::Uuid,
        audio: Option<usize>,
        now: DateTime<Utc>,
        deadline: Instant,
    ) -> Result<TextInput> {
        self.publish_producer(
            before,
            context,
            request,
            instance,
            audio,
            now,
            deadline,
            ProducerCaption::Embedded(embedded_text(&before.projection)?),
            // The adapter consumes the original stream. No Next packet-start hint is needed.
            false,
            text_input,
        )
        .await
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "Both consumers share one preparation, selection and cancellation boundary."
    )]
    async fn publish_producer<T>(
        &self,
        before: &Snapshot,
        context: &ProducerContext,
        request: &NextStart,
        instance: uuid::Uuid,
        audio: Option<usize>,
        now: DateTime<Utc>,
        deadline: Instant,
        caption: ProducerCaption,
        single_use: bool,
        publish: fn(protocol::PlayoutItem) -> Result<T>,
    ) -> Result<T> {
        let seek = (context.media.item.in_point + (now - context.media.item.start))
            .to_std()
            .map_err(|_| unavailable())?;
        let transfers = self
            .dynamic_contexts
            .lock()
            .await
            .get(&instance)
            .map(|context| context.transfers.clone())
            .ok_or_else(unavailable)?;
        let binding = producer_binding(before, context);
        let preparation_deadline = deadline - std::time::Duration::from_secs(6);
        let preparation = ProducerPreparation {
            pool: self.pool.clone(),
            media_id: super::remote_projection::remote_owner(&context.media)?,
            ffmpeg: request.ffmpeg.to_str().ok_or_else(unavailable)?.into(),
            ffprobe: request.ffprobe.to_str().ok_or_else(unavailable)?.into(),
            number: request.number.clone(),
            max_height: context.max_height,
            seek,
            deadline: preparation_deadline,
            single_use,
        };
        let (timing_tx, timing_rx) = oneshot::channel();
        let ready = Box::pin(transfers.prepare(
            binding,
            preparation_deadline,
            deadline + std::time::Duration::from_secs(10),
            move |cancel| preparation.run(cancel, timing_tx),
        ))
        .await
        .map_err(|_| unavailable())?;
        let mut pending = PendingClaim {
            transfers: transfers.clone(),
            id: Some(ready.id),
        };
        let result = async {
            let (remaining_seek, liveness, starts) = timing_rx.await.map_err(|_| unavailable())?;
            let source = self.producer_source(
                instance,
                ready.id,
                &ready.probe,
                liveness,
                remaining_seek,
                single_use.then_some(starts),
            )?;
            let subtitle = match caption {
                ProducerCaption::Embedded(selected) => Some(embedded_tracks::project(
                    &selected,
                    &ready.probe,
                    source.clone(),
                )?),
                ProducerCaption::Generated(generated) => {
                    super::live_subtitles::prepare_generated_for_source(
                        &self.burn_cache,
                        &generated,
                        &source,
                        &before.identity.descriptor,
                        before.projection.item.finish,
                        deadline,
                    )
                    .await?
                }
                ProducerCaption::Sidecar(sidecar) => sidecar,
            };
            let automatic = self
                .validate_producer_publication(before, context, request, instance, audio)
                .await?;
            let mut item = install_fresh_tracks(
                before.projection.item.clone(),
                &ready.probe,
                &context.previous_audio,
                audio,
                source.clone(),
                None,
                now,
            )?;
            let tracks = item.tracks.as_mut().ok_or_else(unavailable)?;
            if let Some(choice) = automatic {
                choice.apply(tracks, &ready.probe, source)?;
            }
            tracks.subtitle = subtitle;
            publish(item)
        }
        .await;
        if result.is_err() {
            transfers
                .cancel(ready.id)
                .await
                .map_err(|_| unavailable())?;
        } else {
            pending.id = None;
        }
        result
    }
    pub(super) async fn validate_producer_publication(
        &self,
        before: &Snapshot,
        context: &ProducerContext,
        request: &NextStart,
        instance: uuid::Uuid,
        audio: Option<usize>,
    ) -> Result<Option<AutomaticAudio>> {
        let after = Box::pin(context.origin.clone().snapshot(
            &self.pool,
            &self.locker,
            request.channel_id,
            &context.media.item,
            audio,
        ))
        .await?;
        if after.identity.descriptor != before.identity.descriptor
            || after.prepared
            || after.retained
            || !self.dynamic_contexts.lock().await.contains_key(&instance)
        {
            return Err(unavailable());
        }
        Ok(if audio.is_none() && context.previous_audio.is_empty() {
            after.automatic_audio
        } else {
            None
        })
    }

    fn producer_source(
        &self,
        instance: uuid::Uuid,
        id: uuid::Uuid,
        probe: &crate::ffprobe::FfprobeMediaVersion,
        liveness: RemoteStreamLiveness,
        remaining_seek: std::time::Duration,
        starts: Option<BTreeMap<u32, bool>>,
    ) -> Result<protocol::Source> {
        let mut hint = super::probe_hint::producer(probe).map_err(|_| unavailable())?;
        hint.single_use = starts
            .filter(|_| !hint.video.is_empty())
            .map(|first_video_packets| protocol::SingleUseInputHint {
                version: 1,
                first_video_packets: first_video_packets
                    .into_iter()
                    .map(
                        |(stream_index, is_keyframe)| protocol::SingleUseVideoStart {
                            stream_index,
                            is_keyframe,
                        },
                    )
                    .collect(),
            });
        let mut source = self.media.prepared_source(
            instance,
            id,
            hint,
            liveness == RemoteStreamLiveness::Live,
        )?;
        if !remaining_seek.is_zero() {
            let protocol::Source::Http { in_point_ms, .. } = &mut source else {
                return Err(unavailable());
            };
            *in_point_ms =
                Some(u64::try_from(remaining_seek.as_millis()).map_err(|_| unavailable())?);
        }
        Ok(source)
    }
}

fn producer_binding(before: &Snapshot, context: &ProducerContext) -> TransferBinding {
    TransferBinding {
        media_item_id: context.media.item.media_item_id,
        playout_item_id: context.media.item.id,
        media_version_id: context.media.media_version_id,
        media_file_id: context.media.media_file_id,
        publication: before.identity.descriptor.clone(),
        start: before.projection.item.start,
        finish: before.projection.item.finish,
    }
}

async fn producer_subtitles(
    projection: &super::selection::DeferredProjection,
    media_path: &str,
    now: DateTime<Utc>,
    deadline: Instant,
) -> Result<(
    Option<crate::playback::PlaybackSubtitle>,
    Option<protocol::Track>,
)> {
    let image = projection.selected_subtitle.as_ref().filter(|subtitle| {
        subtitle.is_image() && subtitle.subtitle_kind == crate::metadata::subtitle_kind::EMBEDDED
    });
    if let Some(image) = image {
        Ok((Some(image.clone()), None))
    } else {
        Ok((
            None,
            producer_subtitle(projection, media_path, now, deadline).await?,
        ))
    }
}

async fn producer_subtitle(
    projection: &super::selection::DeferredProjection,
    media_path: &str,
    now: DateTime<Utc>,
    deadline: Instant,
) -> Result<Option<protocol::Track>> {
    let timed =
        super::dynamic_item::resolve_at(&projection.item, now).map_err(|_| unavailable())?;
    let Some(selected) = projection.selected_subtitle.as_ref() else {
        return Ok(None);
    };
    // Legacy extracted caches are item/index keyed, not source/version bound.
    if selected.subtitle_kind == crate::metadata::subtitle_kind::EMBEDDED {
        return Err(RepositoryError::unavailable(
            "Next producer subtitles",
            "selected embedded text must use the single-read producer adapter",
        ));
    }
    let input = crate::playback::subtitle_input_for_stream(
        selected,
        media_path,
        ersatzrs_ffmpeg::OutputFormat::MpegTs,
        ersatzrs_domain::StreamingMode::HttpLiveStreamingSegmenter,
    )
    .ok_or_else(unavailable)?;
    let mut track = timed
        .tracks
        .and_then(|tracks| tracks.subtitle)
        .ok_or_else(unavailable)?;
    if input.path.starts_with("http://") || input.path.starts_with("https://") {
        return Ok(Some(track));
    }
    let path = tokio::time::timeout_at(deadline, async {
        let path = tokio::fs::canonicalize(&input.path)
            .await
            .map_err(|_| unavailable())?;
        if !tokio::fs::metadata(&path)
            .await
            .map_err(|_| unavailable())?
            .is_file()
        {
            return Err(unavailable());
        }
        let file = tokio::fs::File::open(&path)
            .await
            .map_err(|_| unavailable())?;
        if !file.metadata().await.map_err(|_| unavailable())?.is_file() {
            return Err(unavailable());
        }
        dunce::simplified(&path)
            .to_str()
            .map(str::to_owned)
            .ok_or_else(unavailable)
    })
    .await
    .map_err(|_| unavailable())??;
    let Some(
        protocol::Source::Local {
            in_point_ms,
            out_point_ms,
            ..
        }
        | protocol::Source::Http {
            in_point_ms,
            out_point_ms,
            ..
        },
    ) = track.source
    else {
        return Err(unavailable());
    };
    track.source = Some(protocol::Source::Local {
        path,
        in_point_ms,
        out_point_ms,

        probe_hint: None,
    });
    Ok(Some(track))
}

struct ProducerPreparation {
    pool: crate::db::DbPool,
    media_id: i64,
    ffmpeg: String,
    ffprobe: String,
    number: String,
    max_height: Option<u32>,
    seek: std::time::Duration,
    deadline: Instant,
    single_use: bool,
}

impl ProducerPreparation {
    async fn run(
        self,
        mut cancellation: oneshot::Receiver<()>,
        timing: oneshot::Sender<ProducerTiming>,
    ) -> std::result::Result<PreparedTransferMedia, RemoteStreamError> {
        let runtime = crate::addons::AddonRuntimeContext {
            ffmpeg_path: Some(self.ffmpeg.clone()),
            ffprobe_path: Some(self.ffprobe.clone()),
        };
        let root = crate::file_system_layout::addon_processed_media_folder();
        let preflight = crate::addon_media_list_playback::resolve_persisted_remote_stream(
            &self.pool,
            self.media_id,
            &runtime,
            &root,
        );
        tokio::pin!(preflight);
        let stream = tokio::select! {
            biased;
            _=&mut cancellation=>return Err(RemoteStreamError::PreparedCancelled),
            ()=tokio::time::sleep_until(self.deadline)=>return Err(RemoteStreamError::PreparedTimeout),
            result=&mut preflight=>result.map_err(|_|RemoteStreamError::PreparedProducerFailed)?,
        };
        let stream = if let Some(height) = self.max_height.and_then(|h| u16::try_from(h).ok()) {
            crate::remote_stream::with_remote_stream_video_height_ceiling(&stream, height)
        } else {
            stream
        };
        let RemoteStreamSource::Addon(command) = stream.source else {
            return Err(RemoteStreamError::PreparedProducerFailed);
        };
        let (command, remaining) = command.with_playback_seek(stream.liveness, self.seek);
        let (cancel, receiver) = oneshot::channel();
        let startup = PreparedRemoteStreamInput::start_without_request(
            &command,
            RemoteStreamSpawnContext::hls(self.number),
            self.deadline,
            receiver,
        );
        tokio::pin!(startup);
        let input = tokio::select! {
            biased;
            _=&mut cancellation=> {
                let _=cancel.send(());
                match startup.await {
                    Ok(input)=>input.cancel().await?,
                    Err(RemoteStreamError::PreparedTerminationUnconfirmed)=>return Err(RemoteStreamError::PreparedTerminationUnconfirmed),
                    Err(_)=>{},
                }
                return Err(RemoteStreamError::PreparedCancelled);
            },
            result=&mut startup=>result?,
        };
        let extractor = FfprobeExtractor::new(self.ffprobe);
        let probe = probe_owned(
            &extractor,
            &input,
            self.deadline,
            &mut cancellation,
            self.single_use,
        )
        .await;
        match probe {
            Ok((probe, starts)) => {
                let _ = timing.send((remaining, stream.liveness, starts));
                Ok(PreparedTransferMedia { input, probe })
            }
            Err(error) => {
                input.cancel().await?;
                Err(error)
            }
        }
    }
}

async fn probe_owned(
    extractor: &FfprobeExtractor,
    input: &PreparedRemoteStreamInput,
    deadline: Instant,
    cancellation: &mut oneshot::Receiver<()>,
    single_use: bool,
) -> std::result::Result<
    (crate::ffprobe::FfprobeMediaVersion, BTreeMap<u32, bool>),
    RemoteStreamError,
> {
    let (cancel, receiver) = oneshot::channel();
    let operation = async {
        if single_use {
            extractor
                .extract_producer_start_cancellable(input.prefix(), deadline, receiver)
                .await
        } else {
            extractor
                .extract_producer_prefix_cancellable(input.prefix(), deadline, receiver)
                .await
                .map(|probe| (probe, BTreeMap::new()))
        }
    };
    tokio::pin!(operation);
    tokio::select! {
        biased;
        _=cancellation=>{let _=cancel.send(());let _=operation.await;Err(RemoteStreamError::PreparedCancelled)},
        result=&mut operation=>result.map_err(|_|RemoteStreamError::PreparedProducerFailed),
    }
}

fn unavailable() -> RepositoryError {
    RepositoryError::unavailable(
        "Next producer playback",
        "producer preparation or publication unavailable",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{next_engine::selection::DeferredProjection, playback::PlaybackSubtitle};

    #[test]
    fn producer_audio_uses_first_probe_with_item_then_channel_preferences_and_respects_pins() {
        use ersatzrs_domain::{
            Channel, ChannelStreamSelectorMode, MediaStream, MediaStreamKind,
            PinnedStreamSelection, PlayoutItem,
        };
        let mut probe = super::super::probe_hint::tests::metadata();
        probe.streams = ["eng", "nld"]
            .into_iter()
            .zip([1, 2])
            .map(|(language, index)| MediaStream {
                kind: MediaStreamKind::Audio,
                index,
                language: Some(language.into()),
                ..Default::default()
            })
            .collect();
        let mut channel = Channel {
            preferred_audio_language_code: Some("nl".into()),
            ..Default::default()
        };
        let mut item = PlayoutItem::default();
        let prefs = crate::ffmpeg_config::PlaybackLanguagePreferences::default();
        let choice = AutomaticAudio::new(&channel, &item, &prefs).unwrap();
        assert_eq!(choice.select(&probe).unwrap(), Some(2));
        item.preferred_audio_language_code = Some("eng".into());
        let choice = AutomaticAudio::new(&channel, &item, &prefs).unwrap();
        assert_eq!(choice.select(&probe).unwrap(), Some(1));
        probe.streams.clear();
        assert_eq!(choice.select(&probe).unwrap(), None);
        for audio_stream_index in [None, Some(99)] {
            item.pinned_stream_selection = Some(PinnedStreamSelection {
                media_version_id: 1,
                video_stream_index: 0,
                audio_stream_index,
                subtitle_stream_index: None,
            });
            assert!(AutomaticAudio::new(&channel, &item, &prefs).is_none());
        }
        item.pinned_stream_selection = None;
        channel.stream_selector_mode = ChannelStreamSelectorMode::Custom;
        assert!(AutomaticAudio::new(&channel, &item, &prefs).is_none());
    }

    fn projection(path: &str) -> DeferredProjection {
        let start = Utc::now();
        DeferredProjection {
            source_indexes: None,
            original_source: protocol::Source::Local {
                path: path.into(),
                in_point_ms: Some(6000),
                out_point_ms: Some(36000),
                probe_hint: None,
            },
            song: None,
            canvas: None,
            selected_subtitle: Some(PlaybackSubtitle {
                id: 1,
                subtitle_kind: crate::metadata::subtitle_kind::SIDECAR,
                title: None,
                stream_index: 0,
                codec: Some("subrip".into()),
                default: true,
                forced: false,
                sdh: false,
                language: Some("nld".into()),
                is_extracted: false,
                path: Some(path.into()),
            }),
            pending_burn: None,
            item: protocol::PlayoutItem {
                id: "fixture".into(),
                start,
                finish: start + ersatzrs_time::Duration::seconds(30),
                watermark: None,
                graphics: Vec::new(),
                source: None,
                tracks: Some(protocol::Tracks {
                    video: None,
                    audio: None,
                    subtitle: Some(protocol::Track {
                        source: Some(protocol::Source::Local {
                            path: path.into(),
                            in_point_ms: Some(6000),
                            out_point_ms: Some(36000),

                            probe_hint: None,
                        }),
                        stream_index: Some(0),
                    }),
                }),
            },
        }
    }

    #[test]
    fn text_adapter_uses_one_fresh_selection_and_never_maps_generated_silence_as_stream_zero() {
        let mut projection = projection("unavailable-cache.srt");
        assert!(embedded_text(&projection).is_err());
        let selected = projection.selected_subtitle.as_mut().unwrap();
        selected.subtitle_kind = crate::metadata::subtitle_kind::EMBEDDED;
        selected.is_extracted = true;
        selected.codec = Some("srt".into());
        let selected = embedded_text(&projection).unwrap();
        let mut probe = super::super::probe_hint::tests::metadata();
        let mut subtitle = ersatzrs_domain::MediaStream {
            index: 29,
            kind: ersatzrs_domain::MediaStreamKind::Subtitle,
            codec: Some("subrip".into()),
            default: true,
            language: Some("nl".into()),
            ..Default::default()
        };
        probe.streams.push(subtitle.clone());
        let source = protocol::Source::Http {
            uri: "http://example.test/transfer".into(),
            in_point_ms: Some(1234),
            out_point_ms: None,
            headers: Vec::new(),
            is_live: Some(false),
            probe_hint: None,
            user_agent: None,
            keep_alive: None,
            reconnect: Some(false),
            reconnect_delay_max: None,
            timeout_us: None,
        };
        let mut item = install_fresh_tracks(
            projection.item.clone(),
            &probe,
            &[],
            None,
            source.clone(),
            None,
            projection.item.start,
        )
        .unwrap();
        item.tracks.as_mut().unwrap().subtitle =
            Some(embedded_tracks::project(&selected, &probe, source.clone()).unwrap());
        let (input, video, audio, caption) = text_input(item.clone()).unwrap();
        assert_eq!((video, audio, caption), (17, None, 29));
        assert!(matches!(
            input,
            protocol::Source::Http {
                in_point_ms: Some(1234),
                ..
            }
        ));
        AutomaticAudio {
            language: None,
            title: None,
        }
        .apply(item.tracks.as_mut().unwrap(), &probe, source.clone())
        .unwrap();
        assert_eq!(text_input(item).unwrap().2, Some(23));

        subtitle.index = 30;
        probe.streams.push(subtitle);
        assert!(embedded_tracks::project(&selected, &probe, source.clone()).is_err());
        probe.streams.pop();
        probe.streams.last_mut().unwrap().language = Some("eng".into());
        assert!(embedded_tracks::project(&selected, &probe, source).is_err());
    }

    #[tokio::test]
    async fn embedded_images_use_fresh_streams_while_embedded_text_cache_is_refused() {
        let mut projection = projection("unavailable-cache.srt");
        let now = projection.item.start;
        let deadline = Instant::now() + std::time::Duration::from_secs(5);
        let selected = projection.selected_subtitle.as_mut().unwrap();
        selected.subtitle_kind = crate::metadata::subtitle_kind::EMBEDDED;
        selected.is_extracted = true;
        let Err(error) = producer_subtitles(&projection, "media.mkv", now, deadline).await else {
            panic!("unbound embedded text cache must be refused");
        };
        assert!(error
            .to_string()
            .contains("selected embedded text must use the single-read producer adapter"));
        projection.selected_subtitle.as_mut().unwrap().codec = Some("hdmv_pgs_subtitle".into());
        let (image, sidecar) = producer_subtitles(&projection, "media.mkv", now, deadline)
            .await
            .unwrap();
        assert!(image.is_some());
        assert!(sidecar.is_none());
    }

    #[tokio::test]
    async fn producer_subtitle_preserves_absolute_sidecar_clock_and_refuses_unresolved_selection() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("fixture.nl.srt");
        tokio::fs::write(&path, b"fixture").await.unwrap();
        let path = path.to_str().unwrap();
        let mut projection = projection(path);
        let now = projection.item.start + ersatzrs_time::Duration::seconds(2);
        let subtitle = producer_subtitle(
            &projection,
            path,
            now,
            Instant::now() + std::time::Duration::from_secs(5),
        )
        .await
        .unwrap()
        .unwrap();
        let Some(protocol::Source::Local {
            path: actual,
            in_point_ms,
            out_point_ms,
            ..
        }) = subtitle.source
        else {
            panic!("sidecar source lost")
        };
        assert_eq!(actual, path);
        assert_eq!(in_point_ms, Some(8000));
        assert_eq!(out_point_ms, Some(36000));
        projection.selected_subtitle.as_mut().unwrap().path = Some("fixture.nl.srt".into());
        let relative = producer_subtitle(
            &projection,
            path,
            now,
            Instant::now() + std::time::Duration::from_secs(5),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            matches!(relative.source,Some(protocol::Source::Local {path:resolved,in_point_ms:Some(8000),..}) if resolved==path)
        );
        projection.selected_subtitle.as_mut().unwrap().path =
            Some("relative/fixture.nl.srt".into());
        assert!(producer_subtitle(
            &projection,
            path,
            now,
            Instant::now() + std::time::Duration::from_secs(5)
        )
        .await
        .is_err());
        projection.selected_subtitle.as_mut().unwrap().path =
            Some(root.path().to_str().unwrap().into());
        assert!(
            producer_subtitle(
                &projection,
                path,
                now,
                Instant::now() + std::time::Duration::from_secs(5)
            )
            .await
            .is_err(),
            "a directory is not a readable sidecar file"
        );
        projection.selected_subtitle.as_mut().unwrap().path = Some(path.into());
        projection.selected_subtitle.as_mut().unwrap().subtitle_kind =
            crate::metadata::subtitle_kind::EMBEDDED;
        assert!(producer_subtitle(
            &projection,
            path,
            now,
            Instant::now() + std::time::Duration::from_secs(5)
        )
        .await
        .is_err());
        projection.selected_subtitle.as_mut().unwrap().subtitle_kind =
            crate::metadata::subtitle_kind::SIDECAR;
        projection.item.tracks.as_mut().unwrap().subtitle = None;
        assert!(
            producer_subtitle(
                &projection,
                path,
                now,
                Instant::now() + std::time::Duration::from_secs(5)
            )
            .await
            .is_err(),
            "selected subtitle may not disappear"
        );
        projection.selected_subtitle = None;
        assert!(producer_subtitle(
            &projection,
            path,
            now,
            Instant::now() + std::time::Duration::from_secs(5)
        )
        .await
        .unwrap()
        .is_none());
    }
}

#[path = "producer_images.rs"]
pub(super) mod embedded_tracks;
