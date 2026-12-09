use crate::{
    closed_gop, copy_all_streams, fast_start, format_time_limit, hide_banner, loglevel_error,
    map_all_streams, mpegts_muxrate, mpegts_output, mpegts_pcr_period, no_demux_decode_delay,
    no_scene_detect, no_standard_input, no_stats, pipe_output, standard_format_flags,
    EnvironmentVariable, InputFile, InputKind, MpegTsMuxingOptions, MpegTsOutputPolicy,
    OutputMetadata, PipelineStep, SubtitleMethod, MPEGTS_PCR_PERIOD_MS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegCommand {
    pub executable: String,
    pub environment: Vec<EnvironmentVariable>,
    pub arguments: Vec<String>,
    /// Optional generated output hints; use the getter to check mutable argv.
    pub mpegts_output: Option<MpegTsOutputPolicy>,
}

impl FfmpegCommand {
    #[must_use]
    pub fn new(environment: Vec<EnvironmentVariable>, arguments: Vec<String>) -> Self {
        Self {
            executable: crate::ffmpeg_path(),
            environment,
            arguments,
            mpegts_output: None,
        }
    }

    /// Build a command with an explicit `ffmpeg` executable path, bypassing the
    /// process-wide resolved-path holder. Used where the caller has already
    /// resolved the path (e.g. from DB config).
    #[must_use]
    pub fn new_with_executable(
        executable: impl Into<String>,
        environment: Vec<EnvironmentVariable>,
        arguments: Vec<String>,
    ) -> Self {
        Self {
            executable: executable.into(),
            environment,
            arguments,
            mpegts_output: None,
        }
    }

    /// Borrow generated final-TS hints only while argv still matches its seal.
    /// Executable/environment identity and actual source PSI/PCR remain the
    /// caller's responsibility; mutations never re-infer policy from raw argv.
    #[must_use]
    pub fn mpegts_output_policy(&self) -> Option<&MpegTsOutputPolicy> {
        self.mpegts_output
            .as_ref()
            .filter(|policy| policy.matches(&self.arguments))
    }
}

/// Build the MPEG-TS hybrid wrapper command used by ErsatzTV's
/// `FFmpegLibraryProcessService.WrapSegmenter`.
///
/// The input is the live HLS segmenter URL. The wrapper does not transcode; it
/// paces reads from the segmenter playlist, copies every stream, and may use a
/// channel-derived constant mux rate so the MPEG-TS muxer emits regular PCR.
#[must_use]
pub fn build_mpegts_segmenter_wrapper_command(
    hls_url: impl Into<String>,
    metadata: &OutputMetadata,
    aac_latm_audio: bool,
    muxrate_bps: Option<i64>,
) -> FfmpegCommand {
    segmenter_wrapper_command(
        hls_url,
        metadata,
        aac_latm_audio,
        muxrate_bps,
        WrapperInput::Ordinary,
    )
}

/// Keep source teletext PES timestamps as the HLS demuxer opens each TS segment.
/// The caller must check this managed `FFmpeg` capability before using the flag.
#[must_use]
pub fn build_mpegts_segmenter_wrapper_command_for_teletext(
    hls_url: impl Into<String>,
    metadata: &OutputMetadata,
    aac_latm_audio: bool,
    muxrate_bps: Option<i64>,
) -> FfmpegCommand {
    segmenter_wrapper_command(
        hls_url,
        metadata,
        aac_latm_audio,
        muxrate_bps,
        WrapperInput::Teletext,
    )
}

/// Remux an already-paced native bitmap segment producer without a second
/// stream-progress readrate limiter. Sparse caption progress must not pause AV.
/// Preserve supplied packet DTS rather than asking the HLS demuxer to rebuild it.
///
/// The caller must establish the typed bitmap producer, source pacing and
/// bounded final delivery; this command grants none of those admission facts.
/// Every stream map, codec, mux bound and generated output seal remains shared
/// with [`build_mpegts_segmenter_wrapper_command`].
#[must_use]
pub fn build_mpegts_segmenter_wrapper_command_for_paced_bitmap(
    hls_url: impl Into<String>,
    metadata: &OutputMetadata,
    aac_latm_audio: bool,
    muxrate_bps: Option<i64>,
) -> FfmpegCommand {
    segmenter_wrapper_command(
        hls_url,
        metadata,
        aac_latm_audio,
        muxrate_bps,
        WrapperInput::PacedBitmap,
    )
}

#[derive(Clone, Copy)]
enum WrapperInput {
    Ordinary,
    Teletext,
    PacedBitmap,
}

fn segmenter_wrapper_command(
    hls_url: impl Into<String>,
    metadata: &OutputMetadata,
    aac_latm_audio: bool,
    muxrate_bps: Option<i64>,
    policy: WrapperInput,
) -> FfmpegCommand {
    let mut input = InputFile::video(hls_url);
    if aac_latm_audio {
        input
            .input_options
            .extend(["-c:a".to_owned(), "aac_latm".to_owned()]);
    }
    if !matches!(policy, WrapperInput::PacedBitmap) {
        input.add_readrate("1.0");
        // Match the six-second HLS remux burst in upstream v26.11.3; keep it
        // below the Next producer's twelve-second lookahead, then resume pacing.
        input
            .input_options
            .extend(["-readrate_initial_burst".to_owned(), "6".to_owned()]);
    }

    let mut steps = vec![
        no_standard_input(),
        PipelineStep::global("threads", ["-threads", "1"]),
        hide_banner(),
        loglevel_error(),
        no_stats(),
        match policy {
            // Upstream c7be907d: the wrapper keeps segment DTS (no `igndts`)
            // so video does not lag behind audio after transitions.
            WrapperInput::Ordinary => PipelineStep::global(
                "segmenter_wrapper_format_flags",
                ["-fflags", "+genpts+discardcorrupt"],
            ),
            WrapperInput::Teletext => PipelineStep::global(
                "source_teletext_format_flags",
                ["-fflags", "+genpts+discardcorrupt+preserve_teletext_pts"],
            ),
            WrapperInput::PacedBitmap => PipelineStep::global(
                "paced_bitmap_format_flags",
                ["-fflags", "+genpts+discardcorrupt"],
            ),
        },
        map_all_streams(),
        copy_all_streams(),
        sparse_subtitle_interleave(),
    ];
    if let Some(muxrate_bps) = muxrate_bps {
        let muxing = MpegTsMuxingOptions {
            muxrate_bps,
            pcr_period_ms: MPEGTS_PCR_PERIOD_MS,
        };
        steps.push(mpegts_muxrate(muxing));
        steps.push(mpegts_pcr_period(muxing));
    }
    add_service_metadata_steps(&mut steps, metadata);
    steps.push(mpegts_output(false));
    steps.push(pipe_output());

    CommandGenerator::generate_command(&[input], &steps, false)
}

/// Build the MPEG-TS legacy concat command used by ErsatzTV's
/// `FFmpegLibraryProcessService.ConcatChannel`.
///
/// The input URL is the internal `ffconcat` playlist endpoint. `FFmpeg` loops the
/// concat playlist, paces reads in realtime, copies every stream, and emits an
/// MPEG-TS stdout pipe.
#[must_use]
pub fn build_mpegts_concat_command(
    concat_url: impl Into<String>,
    metadata: &OutputMetadata,
    muxrate_bps: Option<i64>,
) -> FfmpegCommand {
    let mut input = InputFile::concat(concat_url);
    input.add_readrate("1.0");
    // Open the next finite source before the preceding programme drains.
    // Source-caption initialization otherwise stalls the paced concat input
    // at every boundary. Final output retains its own bounded backpressure,
    // clock and delivery deadlines; this never changes source timestamps.
    input.input_options.extend([
        "-readrate_initial_burst".to_owned(),
        "2".to_owned(),
        "-stream_loop".to_owned(),
        "-1".to_owned(),
    ]);

    let mut steps = vec![
        no_standard_input(),
        hide_banner(),
        no_stats(),
        loglevel_error(),
        standard_format_flags(),
        no_demux_decode_delay(),
        fast_start(),
        closed_gop(),
        no_scene_detect(0),
        // ADR 0121 requires source captions and alternate audio to survive the
        // final remux. EncoderCopyAll alone still uses FFmpeg's default stream
        // selection in ErsatzTV's legacy Concat pipeline.
        map_all_streams(),
        copy_all_streams(),
        sparse_subtitle_interleave(),
        // Keep the channel's global metadata separate from source language and
        // subtitle descriptors; FFmpeg 9's unscoped negative map drops both.
        PipelineStep::generic("no_metadata", ["-map_metadata:g", "-1"]),
    ];
    add_service_metadata_steps(&mut steps, metadata);
    if let Some(muxrate_bps) = muxrate_bps {
        let muxing = MpegTsMuxingOptions {
            muxrate_bps,
            pcr_period_ms: MPEGTS_PCR_PERIOD_MS,
        };
        steps.push(mpegts_muxrate(muxing));
        steps.push(mpegts_pcr_period(muxing));
    }
    steps.push(mpegts_output(true));
    steps.push(pipe_output());

    CommandGenerator::generate_command(&[input], &steps, false)
}

/// Sparse subtitle packets must not hold live audiovisual output in the native
/// muxer's ten-second default interleave queue (ADR 0121).
#[must_use]
pub fn sparse_subtitle_interleave() -> PipelineStep {
    PipelineStep::generic(
        "sparse_subtitle_interleave",
        ["-max_interleave_delta", "100000"],
    )
}

fn add_service_metadata_steps(steps: &mut Vec<PipelineStep>, metadata: &OutputMetadata) {
    if let Some(service_provider) = metadata.service_provider.as_deref() {
        steps.push(PipelineStep::generic(
            "metadata_service_provider",
            [
                "-metadata".to_owned(),
                format!("service_provider=\"{service_provider}\""),
            ],
        ));
    }

    if let Some(service_name) = metadata.service_name.as_deref() {
        steps.push(PipelineStep::generic(
            "metadata_service_name",
            [
                "-metadata".to_owned(),
                format!("service_name=\"{service_name}\""),
            ],
        ));
    }
}

pub struct CommandGenerator;

impl CommandGenerator {
    #[must_use]
    pub fn generate_environment_variables(
        pipeline_steps: &[PipelineStep],
    ) -> Vec<EnvironmentVariable> {
        pipeline_steps
            .iter()
            .flat_map(PipelineStep::environment_variables)
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn generate_arguments(
        inputs: &[InputFile],
        pipeline_steps: &[PipelineStep],
        is_intel_vaapi_or_qsv: bool,
    ) -> Vec<String> {
        let prefix = input_prefix_options(pipeline_steps);
        let mut arguments = prefix.clone();
        let owners = crate::physical_inputs::physical_inputs(inputs, is_intel_vaapi_or_qsv);
        for (index, input) in owners.iter().enumerate() {
            arguments.extend(physical_input_options(
                inputs,
                &owners,
                index,
                is_intel_vaapi_or_qsv,
                &prefix,
            ));
            arguments.extend(["-i".to_owned(), input.path.clone()]);
        }

        for step in pipeline_steps {
            arguments.extend(step.filter_options().iter().cloned());
        }

        let mut sorted_steps: Vec<&PipelineStep> = pipeline_steps
            .iter()
            .filter(|step| !step.is_reordered_out_of_output_pass())
            .collect();
        if let Some(complex) = pipeline_steps
            .iter()
            .find(|step| matches!(step, PipelineStep::ComplexFilter { .. }))
        {
            let insert_index = sorted_steps
                .iter()
                .position(|step| step.is_video_encoder())
                .map_or(sorted_steps.len(), |index| index + 1);
            sorted_steps.insert(insert_index, complex);
        }

        for step in sorted_steps {
            arguments.extend(step.output_options().iter().cloned());
        }

        arguments
    }

    #[must_use]
    pub fn generate_command(
        inputs: &[InputFile],
        pipeline_steps: &[PipelineStep],
        is_intel_vaapi_or_qsv: bool,
    ) -> FfmpegCommand {
        let mut command = FfmpegCommand::new(
            Self::generate_environment_variables(pipeline_steps),
            Self::generate_arguments(inputs, pipeline_steps, is_intel_vaapi_or_qsv),
        );
        command.mpegts_output =
            MpegTsOutputPolicy::from_generated(pipeline_steps, &command.arguments);
        command
    }
}

pub(crate) fn input_prefix_options(steps: &[PipelineStep]) -> Vec<String> {
    let mut options = steps
        .iter()
        .flat_map(PipelineStep::global_options)
        .cloned()
        .collect::<Vec<_>>();
    for step in steps {
        if let PipelineStep::StreamSeek { position } = step {
            options.extend(["-ss".to_owned(), format_time_limit(*position)]);
        }
    }
    options
}

pub(crate) fn physical_input_options(
    inputs: &[InputFile],
    owners: &[&InputFile],
    index: usize,
    intel: bool,
    prefix: &[String],
) -> Vec<String> {
    let input = owners[index];
    let mut options = physical_input_base_options(inputs, input, intel);
    if !owners[..index]
        .iter()
        .any(|owner| owner.source_key() == input.source_key())
    {
        let copy_original_teletext = inputs.iter().any(|subtitle| {
            subtitle.subtitle_method == Some(SubtitleMethod::Copy)
                && subtitle.subtitle_image_format == Some(crate::SubtitleImageFormat::DvbTeletext)
                && subtitle.teletext_timestamp_policy == crate::TeletextTimestampPolicy::OriginalPes
                && subtitle.source_key() == input.source_key()
        });
        if copy_original_teletext
            || selected_bitmap_burn_input(inputs).is_some_and(|subtitle| {
                subtitle.teletext_timestamp_policy == crate::TeletextTimestampPolicy::OriginalPes
                    && subtitle
                        .streams
                        .first()
                        .is_some_and(|stream| stream.source_teletext_page.is_some())
                    && subtitle.source_key() == input.source_key()
            })
        {
            // Preserve the caller's existing flag value; repeated CLI fflags
            // keys replace each other rather than merging their text.
            let prefix = if index == 0 { prefix } else { &[] };
            let flags = prefix
                .windows(2)
                .chain(options.windows(2))
                .rfind(|pair| pair[0] == "-fflags")
                .map_or("", |pair| pair[1].as_str());
            let flags = format!("{flags}+preserve_teletext_pts");
            options.extend(["-fflags".to_owned(), flags]);
        }
        options.extend(source_teletext_caption_input_options(inputs, input));
        options.extend(selected_subtitle_canvas_input_options(inputs, input));
    }
    options
}

/// Options supplied on physical owners, before generated caption decoder flags.
pub(crate) fn physical_input_base_options(
    inputs: &[InputFile],
    input: &InputFile,
    intel: bool,
) -> Vec<String> {
    let mut options = Vec::new();
    if input.kind == InputKind::Video && same_audio_and_video(inputs) && !intel {
        for audio in inputs.iter().filter(|audio| {
            audio.kind == InputKind::Audio
                && audio.source_key() == input.source_key()
                && !audio.input_options.is_empty()
        }) {
            options.extend(shared_video_audio_input_options(audio));
        }
    }
    options.extend(input.input_options.iter().cloned());
    options
}

pub(crate) fn selected_bitmap_burn_input(inputs: &[InputFile]) -> Option<&InputFile> {
    inputs.iter().find(|subtitle| {
        subtitle.kind == InputKind::Subtitle
            && subtitle.is_image_based_subtitle
            && subtitle.subtitle_method == Some(crate::SubtitleMethod::Burn)
    })
}

fn selected_subtitle_canvas_input_options(inputs: &[InputFile], owner: &InputFile) -> Vec<String> {
    let Some(subtitle) = selected_bitmap_burn_input(inputs) else {
        return Vec::new();
    };
    if subtitle.source_key() != owner.source_key() {
        return Vec::new();
    }
    let Some(crate::SubtitleImageFormat::Pgs) = subtitle.subtitle_image_format else {
        return Vec::new();
    };
    let Some(stream) = subtitle.streams.first() else {
        return Vec::new();
    };
    // Next0.2.3 unknown_pgs_canvas_size: do not scale a video-sized transparent
    // canvas on every 4K frame before the first PGS presentation arrives.
    // Bind to the actual source stream and the first owning physical demuxer.
    vec![
        format!("-canvas_size:{}", stream.index),
        "1920x1080".to_owned(),
    ]
}

fn source_teletext_caption_input_options(inputs: &[InputFile], owner: &InputFile) -> Vec<String> {
    // ComplexFilter uses one selected bitmap Burn input and its first stream.
    // An unused later logical input must never override that decoder's page.
    let Some(subtitle) = selected_bitmap_burn_input(inputs) else {
        return Vec::new();
    };
    if subtitle.source_key() != owner.source_key() {
        return Vec::new();
    }
    let Some(stream) = subtitle.streams.first() else {
        return Vec::new();
    };
    let Some(page) = stream.source_teletext_page else {
        return Vec::new();
    };
    // Absolute source stream index, not subtitle ordinal or PID.
    // Unknown charset provenance uses the decoder's automatic region.
    vec![
        format!("-txt_page:{}", stream.index),
        page.get().to_string(),
        format!("-txt_format:{}", stream.index),
        "bitmap".to_owned(),
        format!("-txt_default_region:{}", stream.index),
        "-1".to_owned(),
    ]
}

fn same_audio_and_video(inputs: &[InputFile]) -> bool {
    let video_path = inputs
        .iter()
        .find(|input| input.kind == InputKind::Video)
        .map(InputFile::source_key);
    let audio_path = inputs
        .iter()
        .find(|input| input.kind == InputKind::Audio)
        .map(InputFile::source_key);
    video_path.is_some() && video_path == audio_path
}

fn shared_video_audio_input_options(input: &InputFile) -> Vec<String> {
    let mut result = Vec::new();
    let mut options = input.input_options.iter();
    while let Some(option) = options.next() {
        if option == "-readrate" {
            let _ = options.next();
            continue;
        }

        result.push(option.clone());
        if let Some(value) = options.next() {
            result.push(value.clone());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn teletext_caption(path: &str) -> InputFile {
        InputFile::teletext_subtitle(
            path,
            2,
            ersatzrs_domain::TeletextPageNumber::new(888).unwrap(),
        )
    }

    #[test]
    fn source_teletext_caption_keeps_one_shared_pipe_and_stream_scoped_options() {
        let inputs = [
            InputFile::video("pipe:0").with_input_options(["-f", "mpegts"]),
            InputFile::audio("pipe:0").with_input_options(["-c:a", "aac_latm"]),
            teletext_caption("pipe:0"),
        ];
        let args = CommandGenerator::generate_arguments(&inputs, &[], false);
        insta::assert_snapshot!(args.join(" "));
        assert_eq!(args.iter().filter(|arg| *arg == "-i").count(), 1);
        let input_position = args.iter().position(|arg| arg == "-i").unwrap();
        for key in ["-txt_page:2", "-txt_format:2", "-txt_default_region:2"] {
            assert!(args.iter().position(|arg| arg == key).unwrap() < input_position);
        }
        let filter = crate::ComplexFilter::build(&inputs, crate::FilterChain::default(), false);
        assert_eq!(filter.video_label, "0:0");
        assert_eq!(filter.audio_label, "0:1");
    }

    #[test]
    fn source_teletext_caption_uses_first_owner_with_intel_audio_reopen() {
        let inputs = [
            InputFile::video("pipe:0"),
            InputFile::audio("pipe:0"),
            teletext_caption("pipe:0"),
        ];
        let args = CommandGenerator::generate_arguments(&inputs, &[], true);
        insta::assert_snapshot!(args.join(" "));
        assert_eq!(args.iter().filter(|arg| *arg == "-i").count(), 2);
        assert_eq!(args.iter().filter(|arg| *arg == "-txt_page:2").count(), 1);
        assert!(
            args.iter().position(|arg| arg == "-txt_page:2").unwrap()
                < args.iter().position(|arg| arg == "-i").unwrap()
        );
    }

    #[test]
    fn source_teletext_caption_respects_separate_input_instance() {
        let mut subtitle = teletext_caption("same.ts");
        subtitle.input_instance = 1;
        let inputs = [InputFile::video("same.ts"), subtitle];
        let args = CommandGenerator::generate_arguments(&inputs, &[], false);
        insta::assert_snapshot!(args.join(" "));
        assert_eq!(&args[..2], ["-i", "same.ts"]);
        assert_eq!(args.iter().filter(|arg| *arg == "-i").count(), 2);
    }

    #[test]
    fn source_teletext_caption_does_not_modify_an_unrelated_source() {
        let inputs = [
            InputFile::video("other.ts"),
            teletext_caption("captions.ts"),
        ];
        let args = CommandGenerator::generate_arguments(&inputs, &[], false);
        insta::assert_snapshot!(args.join(" "));
        assert_eq!(&args[..2], ["-i", "other.ts"]);
    }

    #[test]
    fn source_teletext_caption_flags_follow_the_current_stream_index() {
        let inputs = [teletext_caption("caption.ts").with_stream_index(4)];
        let args = CommandGenerator::generate_arguments(&inputs, &[], false);
        assert_eq!(args[0], "-txt_page:4");
        assert!(!args.iter().any(|arg| arg.ends_with(":2")));
        assert_eq!(inputs[0].subtitle_method, Some(crate::SubtitleMethod::Burn));
        assert!(inputs[0].is_image_based_subtitle);
    }

    #[test]
    fn source_teletext_caption_leaves_ordinary_bitmap_and_text_inputs_unchanged() {
        for subtitle in [
            InputFile::image_subtitle("pipe:0", crate::SubtitleMethod::Burn),
            InputFile::text_subtitle("sidecar.srt", crate::SubtitleMethod::Burn),
        ] {
            let inputs = [InputFile::video("pipe:0"), subtitle];
            assert_eq!(
                CommandGenerator::generate_arguments(&inputs, &[], false),
                ["-i", "pipe:0"]
            );
        }
    }

    #[test]
    fn source_teletext_caption_matches_the_first_selected_bitmap_and_stream() {
        let first = teletext_caption("pipe:0");
        let mut unused = InputFile::teletext_subtitle(
            "pipe:0",
            2,
            ersatzrs_domain::TeletextPageNumber::new(200).unwrap(),
        );
        unused.streams.push(crate::MediaStream::new(4));
        let inputs = [InputFile::video("pipe:0"), first.clone(), unused];
        assert_eq!(
            CommandGenerator::generate_arguments(&inputs, &[], false),
            CommandGenerator::generate_arguments(&inputs[..2], &[], false)
        );
        let mut first = first;
        first.streams.push(crate::MediaStream::new(3));
        let args = CommandGenerator::generate_arguments(&[first], &[], false);
        assert!(!args.iter().any(|arg| arg.starts_with("-txt_page:3")));
    }

    #[test]
    fn source_teletext_caption_does_not_enable_an_unselected_later_caption() {
        let inputs = [
            InputFile::video("pipe:0"),
            InputFile::image_subtitle("pipe:0", crate::SubtitleMethod::Burn).with_stream_index(3),
            teletext_caption("pipe:0"),
        ];
        assert_eq!(
            CommandGenerator::generate_arguments(&inputs, &[], false),
            ["-i", "pipe:0"]
        );
    }

    #[test]
    fn canvas_input_identity_preserves_single_open_for_native_audio_video() {
        let video = InputFile::video("pipe:0").with_input_options(["-f", "mpegts"]);
        let mut audio = InputFile::audio("pipe:0").with_input_options(["-c:a", "aac_latm"]);
        audio.streams[0].index = 1;
        let inputs = [video, audio];
        let complex = crate::ComplexFilter::build(&inputs, crate::FilterChain::default(), false);
        assert_eq!(complex.video_label, "0:0");
        assert_eq!(complex.audio_label, "0:1");
        let arguments = CommandGenerator::generate_arguments(&inputs, &[], false);
        assert_eq!(
            arguments
                .iter()
                .filter(|argument| *argument == "-i")
                .count(),
            1
        );
        assert!(arguments
            .windows(2)
            .any(|pair| pair == ["-c:a", "aac_latm"]));
    }

    #[test]
    fn mpegts_segmenter_wrapper_uses_cbr_muxrate_for_pcr_stability() {
        let metadata = OutputMetadata {
            service_provider: Some("ErsatzTV".to_owned()),
            service_name: Some("Channel One".to_owned()),
            ..OutputMetadata::default()
        };
        let command = build_mpegts_segmenter_wrapper_command(
            "http://localhost:8409/iptv/channel/1.m3u8?mode=segmenter",
            &metadata,
            false,
            Some(9_830_400),
        );

        assert!(command
            .arguments
            .windows(2)
            .any(|pair| pair == ["-max_interleave_delta", "100000"]));
        assert!(command.mpegts_output_policy().is_some());

        insta::assert_snapshot!(
            "mpegts_segmenter_wrapper_default",
            command.arguments.join(" ")
        );
    }

    #[test]
    fn mpegts_teletext_wrapper_keeps_original_pes_in_the_hls_children() {
        let command = build_mpegts_segmenter_wrapper_command_for_teletext(
            "http://localhost:8409/iptv/channel/1.m3u8?mode=segmenter",
            &OutputMetadata::default(),
            false,
            Some(10_368_000),
        );
        assert!(command.mpegts_output_policy().is_some());
        insta::assert_snapshot!(command.arguments.join(" "));
    }

    #[test]
    fn mpegts_segmenter_wrapper_adds_aac_latm_decoder() {
        let metadata = OutputMetadata::default();
        let command = build_mpegts_segmenter_wrapper_command(
            "http://localhost:8409/iptv/channel/1.m3u8?mode=segmenter",
            &metadata,
            true,
            Some(9_830_400),
        );

        let arguments = command.arguments.join(" ");
        assert!(
            arguments.contains("-c:a aac_latm -readrate 1.0 -readrate_initial_burst 6 -i"),
            "{arguments}"
        );
    }

    #[test]
    fn mpegts_paced_bitmap_wrapper_only_changes_pacing_and_preserves_packet_dts() {
        let metadata = OutputMetadata {
            service_provider: Some("ErsatzTV".into()),
            service_name: Some("Channel One".into()),
            ..OutputMetadata::default()
        };
        let url = "http://localhost:8409/iptv/channel/1.m3u8?mode=segmenter";
        for latm in [false, true] {
            let ordinary =
                build_mpegts_segmenter_wrapper_command(url, &metadata, latm, Some(9_830_400));
            let command = build_mpegts_segmenter_wrapper_command_for_paced_bitmap(
                url,
                &metadata,
                latm,
                Some(9_830_400),
            );
            let mut expected = ordinary.arguments.clone();
            for pair in [["-readrate", "1.0"], ["-readrate_initial_burst", "6"]] {
                let positions: Vec<_> = expected
                    .windows(2)
                    .enumerate()
                    .filter_map(|(index, actual)| (actual == pair).then_some(index))
                    .collect();
                let [position] = positions.as_slice() else {
                    panic!("one ordinary generated input pacer option");
                };
                expected.drain(*position..*position + 2);
            }
            let flags = expected
                .iter()
                .position(|option| option == "-fflags")
                .unwrap();
            assert_eq!(expected[flags + 1], "+genpts+discardcorrupt");
            assert_eq!(command.arguments, expected);
            let mut discarded_dts = command.clone();
            discarded_dts.arguments[flags + 1] = "+genpts+discardcorrupt+igndts".into();
            assert!(discarded_dts.mpegts_output_policy().is_none());
            assert_eq!(command.executable, ordinary.executable);
            assert_eq!(command.environment, ordinary.environment);
            assert!(!command
                .arguments
                .iter()
                .any(|arg| arg.starts_with("-readrate")));
            let policy = command.mpegts_output_policy().unwrap();
            assert_eq!(policy.muxrate_bps(), 9_830_400);
            assert_eq!(policy.pcr_period_ms(), 20);
            let mut stale_hint = command.clone();
            stale_hint.mpegts_output = ordinary.mpegts_output;
            assert!(stale_hint.mpegts_output_policy().is_none());
            if !latm {
                insta::assert_snapshot!(
                    "mpegts_segmenter_wrapper_paced_bitmap",
                    command.arguments.join(" ")
                );
            }
        }
    }

    #[test]
    fn mpegts_concat_uses_cbr_muxrate_for_pcr_stability() {
        let metadata = OutputMetadata {
            service_provider: Some("ErsatzTV".to_owned()),
            service_name: Some("Channel One".to_owned()),
            ..OutputMetadata::default()
        };
        let command = build_mpegts_concat_command(
            "http://localhost:8409/ffmpeg/concat/1?mode=ts-legacy",
            &metadata,
            Some(9_830_400),
        );

        assert!(command
            .arguments
            .windows(2)
            .any(|pair| pair == ["-max_interleave_delta", "100000"]));
        assert!(command.mpegts_output_policy().is_some());

        insta::assert_snapshot!("mpegts_concat_default", command.arguments.join(" "));
    }

    #[test]
    fn multi_day_seeks_and_duration_keep_input_output_order() {
        let position = std::time::Duration::new(172_861, 123_456_700);
        let arguments = CommandGenerator::generate_arguments(
            &[InputFile::video("fixture.mkv")],
            &[
                PipelineStep::stream_seek(position),
                PipelineStep::generic(
                    "output_seek",
                    ["-ss".to_owned(), format_time_limit(position)],
                ),
                crate::options::time_limit(std::time::Duration::from_hours(100)),
                pipe_output(),
            ],
            false,
        );
        insta::assert_snapshot!(arguments.join(" "), @"-ss 48:01:01.1234567 -i fixture.mkv -ss 48:01:01.1234567 -t 100:00:00.0000000 pipe:1");
    }

    #[test]
    fn output_seek_is_rendered_after_non_seekable_input() {
        let arguments = CommandGenerator::generate_arguments(
            &[InputFile::video("pipe:0").with_input_options(["-f", "mpegts"])],
            &[
                PipelineStep::generic("output_seek", ["-ss", "00:02:03.000"]),
                pipe_output(),
            ],
            false,
        );
        let input_index = arguments
            .windows(2)
            .position(|pair| pair == ["-i", "pipe:0"])
            .expect("input");
        let seek_index = arguments
            .windows(2)
            .position(|pair| pair == ["-ss", "00:02:03.000"])
            .expect("seek");

        assert!(seek_index > input_index, "{arguments:?}");
    }
}
