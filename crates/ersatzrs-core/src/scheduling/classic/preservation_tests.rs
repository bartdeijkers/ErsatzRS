use super::*;
use ersatzrs_domain::{Playout, PlayoutMode, PlayoutScheduleKind};
use ersatzrs_time::TimeZone;

#[test]
fn classic_continue_carries_new_graphics_variables_without_reordering_published_programmes() {
    let mut original = request(PlayoutMode::One, PlaybackOrder::Shuffle, false);
    let item = &mut original.reference_data.classic_schedule_items[0];
    item.graphics_element_ids = vec![7];
    item.graphics_elements = vec![ersatzrs_domain::ProgramScheduleItemGraphicsElement {
        program_schedule_item_id: item.id,
        graphics_element_id: 7,
        variables: Some(r#"{"headline":"Original"}"#.into()),
    }];
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    assert!(full
        .added_items
        .iter()
        .all(|item| item.graphics_elements[0].variables.as_deref()
            == Some(r#"{"headline":"Original"}"#)));
    let mut continued = published_request(&original, &full);
    continued.mode = PlayoutBuildMode::Continue;
    continued.start += Duration::minutes(1);
    continued.finish += Duration::hours(1);
    // Compare with the same stored Continue state and request clock before
    // changing branding. Reset over a larger horizon is a different build.
    let unchanged = ClassicSchedulingEngine.schedule(continued.clone()).unwrap();
    // Simulate reconstruction from the persisted schedule and anchor JSON.
    continued.reference_data.classic_schedule_items = serde_json::from_str(
        &serde_json::to_string(&continued.reference_data.classic_schedule_items).unwrap(),
    )
    .unwrap();
    continued.playout.anchor =
        serde_json::from_str(&serde_json::to_string(&continued.playout.anchor).unwrap()).unwrap();
    continued.reference_data.classic_schedule_items[0].graphics_elements[0].variables =
        Some(r#"{"headline":"Deferred"}"#.into());
    let result = ClassicSchedulingEngine.schedule(continued).unwrap();
    assert!(!result.clear_items);
    assert!(result.added_items.iter().all(|item| item.start
        >= full.added_items.last().unwrap().finish
        && item.graphics_elements[0].variables.as_deref() == Some(r#"{"headline":"Deferred"}"#)));
    let actual = full
        .added_items
        .iter()
        .chain(&result.added_items)
        .map(|item| {
            (
                item.media_item_id,
                item.start,
                item.finish,
                item.in_point,
                item.out_point,
            )
        })
        .collect::<Vec<_>>();
    let expected = full
        .added_items
        .iter()
        .chain(&unchanged.added_items)
        .map(|item| {
            (
                item.media_item_id,
                item.start,
                item.finish,
                item.in_point,
                item.out_point,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
}

#[test]
fn classic_preservation_retains_prefetched_programmes_without_advancing_cleanup_clock() {
    let original = request(PlayoutMode::One, PlaybackOrder::Shuffle, false);
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    for mode in [PlayoutBuildMode::Refresh, PlayoutBuildMode::Reset] {
        let mut rebuild = published_request(&original, &full);
        rebuild.mode = mode;
        rebuild.start += Duration::seconds(1);
        let now = rebuild.start;
        rebuild.reference_data.preservation_not_before =
            Some(full.added_items[2].start + Duration::seconds(1));
        for (index, history) in rebuild
            .reference_data
            .existing_history
            .iter_mut()
            .enumerate()
        {
            history.id = i64::try_from(index + 1).unwrap();
        }
        let seam = full.added_items[2].finish;
        let result = ClassicSchedulingEngine.schedule(rebuild).unwrap();
        assert_eq!(result.retain_through, Some(seam));
        assert_eq!(result.added_items[0].start, seam);
        assert_eq!(result.remove_before, Some(now - Duration::hours(4)));
        assert!(
            result.history_to_remove.is_empty(),
            "{mode:?} must retain current and prefetched history identities"
        );
        if mode == PlayoutBuildMode::Refresh {
            assert_eq!(result.added_items, full.added_items[3..]);
        }
    }
}

fn request(mode: PlayoutMode, order: PlaybackOrder, grouped: bool) -> SchedulingRequest {
    let item = ProgramScheduleItem {
        playback_order: order,
        custom_title: grouped.then(|| "Programme group".to_owned()),
        duration: Some(Duration::minutes(15)),
        ..tests::schedule_item(1, mode, 1, Some("3"))
    };
    let key = item_key(&item);
    let reference_data = SchedulingReferenceData {
        classic_schedule_items: vec![item],
        media_by_key: BTreeMap::from([(
            key,
            (1..=7)
                .map(|id| SchedulingMediaItem::new(id, Duration::minutes(5)))
                .collect(),
        )]),
        ..SchedulingReferenceData::default()
    };
    let start =
        Utc.with_ymd_and_hms(2026, 4, 15, 23, 48, 0).unwrap() + Duration::nanoseconds(123_456_700);
    SchedulingRequest {
        playout: Playout {
            id: 71,
            seed: 42,
            schedule_kind: PlayoutScheduleKind::Classic,
            ..Playout::default()
        },
        start,
        finish: start + Duration::hours(2),
        mode: PlayoutBuildMode::Reset,
        reference_data,
    }
}

pub(super) fn published_request(
    original: &SchedulingRequest,
    result: &SchedulingResult,
) -> SchedulingRequest {
    let mut request = original.clone();
    request.playout.anchor = result.anchor.clone();
    request.reference_data.existing_items = result.added_items.clone();
    request.reference_data.existing_history = result.added_history.clone();
    request.reference_data.existing_classic_checkpoints = result.classic_checkpoints.clone();
    request.reference_data.existing_program_schedule_anchors =
        result.program_schedule_anchors.clone();
    request.reference_data.existing_fill_group_indices = result.fill_group_indices.clone();
    request.reference_data.preservation = PlayoutPreservation::KeepCurrent;
    request.mode = PlayoutBuildMode::Refresh;
    request
}

#[test]
fn classic_preserving_refresh_keeps_rolls_and_reconciles_changed_shuffle_membership() {
    let mut original = request(PlayoutMode::One, PlaybackOrder::Shuffle, false);
    for (id, kind) in [(91, FillerKind::PreRoll), (92, FillerKind::PostRoll)] {
        let mut preset = tests::filler_preset(id, kind, FillerMode::Count, Some(1), None);
        preset.media_items = vec![SchedulingMediaItem::new(id, Duration::seconds(30))];
        original
            .reference_data
            .classic_filler_presets
            .insert(id, preset);
    }
    let item = &mut original.reference_data.classic_schedule_items[0];
    item.pre_roll_filler_id = Some(91);
    item.post_roll_filler_id = Some(92);
    let key = item_key(item);
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    let mut refresh = published_request(&original, &full);
    refresh.start += Duration::minutes(7);
    let unchanged = ClassicSchedulingEngine.schedule(refresh.clone()).unwrap();
    let seam = unchanged.retain_through.unwrap();
    assert_eq!(seam, original.start + Duration::minutes(12));
    assert_eq!(
        unchanged.added_items,
        full.added_items
            .iter()
            .filter(|item| item.start >= seam)
            .cloned()
            .collect::<Vec<_>>()
    );
    let programmes = full
        .added_items
        .iter()
        .filter(|item| item.media_item_id < 91)
        .collect::<Vec<_>>();
    let consumed = BTreeSet::from([programmes[0].media_item_id, programmes[1].media_item_id]);
    let removed = programmes[2].media_item_id;
    let members = refresh.reference_data.media_by_key.get_mut(&key).unwrap();
    members.retain(|item| item.id != removed);
    members.push(SchedulingMediaItem::new(999, Duration::minutes(5)));
    let changed = ClassicSchedulingEngine.schedule(refresh).unwrap();
    let first_cycle = changed
        .added_items
        .iter()
        .filter(|item| ![91, 92].contains(&item.media_item_id))
        .take(5)
        .map(|item| item.media_item_id)
        .collect::<Vec<_>>();
    assert!(first_cycle.contains(&999));
    assert!(!first_cycle.contains(&removed));
    assert!(first_cycle.iter().all(|id| !consumed.contains(id)));
}

#[test]
fn classic_changed_cycle_matches_duplicate_tracks_and_chapters_in_source_order() {
    // Titles distinguish occurrences in the assertion but are not part of identity.
    let item = |name: &str| SchedulingMediaItem {
        title: Some(name.to_owned()),
        ..SchedulingMediaItem::new(1, Duration::minutes(5))
    };
    let first = item("first");
    let second = item("second");
    let mut audio = item("audio");
    audio.preferred_audio_language_code = Some("nld".to_owned());
    let mut subtitles = item("subtitles");
    subtitles.subtitle_mode = Some(ChannelSubtitleMode::Forced);
    let mut pinned = item("pinned");
    pinned.pinned_stream_selection = Some(PinnedStreamSelection {
        media_version_id: 7,
        video_stream_index: 0,
        audio_stream_index: Some(1),
        subtitle_stream_index: Some(2),
    });
    let mut chapter = item("chapter");
    chapter.chapter = Some(super::super::SchedulingMediaChapter {
        start: Duration::minutes(10),
        title: None,
    });
    let mut shorter = item("shorter");
    shorter.chapter.clone_from(&chapter.chapter);
    shorter.duration = Duration::minutes(4);
    let mut added = item("added");
    added.id = 2;
    let removed = SchedulingMediaItem::new(3, Duration::minutes(5));
    let saved = [
        &first, &chapter, &pinned, &second, &subtitles, &audio, &removed, &removed,
    ]
    .map(media_identity);
    let current = [
        &shorter, &audio, &first, &added, &subtitles, &second, &chapter, &pinned,
    ];

    for (order, expected) in [
        (
            PlaybackOrder::Shuffle,
            [
                &pinned, &first, &subtitles, &audio, &shorter, &added, &second, &chapter,
            ],
        ),
        (
            PlaybackOrder::Random,
            [
                &first, &chapter, &pinned, &second, &subtitles, &audio, &shorter, &added,
            ],
        ),
    ] {
        let checkpoint = ClassicMediaCheckpoint {
            playback_order: order,
            current_index: 2,
            ordered_items: saved.to_vec(),
        };
        let mut source = MediaEnumerator::new("source", current.map(Clone::clone).into())
            .with_playback_order(order);
        source.set_index(2);
        assert!(restore_media_checkpoint(&mut source, &checkpoint));
        assert_eq!(source.current_index(), 0);
        assert_eq!(
            source.items.iter().collect::<Vec<_>>(),
            expected,
            "{order:?}"
        );
    }
}

#[test]
fn classic_shuffle_in_order_keeps_artist_groups_and_track_choices_on_continue() {
    let mut original = request(PlayoutMode::One, PlaybackOrder::ShuffleInOrder, false);
    let media = original
        .reference_data
        .media_by_key
        .values_mut()
        .next()
        .unwrap();
    for (index, item) in media.iter_mut().enumerate() {
        item.artist_id = Some(item.id % 3);
        item.preferred_audio_language_code =
            Some(if index % 2 == 0 { "nld" } else { "eng" }.to_owned());
    }
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    let mut first = original.clone();
    first.finish = first.start + Duration::minutes(45);
    let partial = ClassicSchedulingEngine.schedule(first).unwrap();
    let mut next = published_request(&original, &partial);
    next.mode = PlayoutBuildMode::Continue;
    next.reference_data.preservation = PlayoutPreservation::EngineDefault;
    next.start = partial.anchor.as_ref().unwrap().next_start;
    let resumed = ClassicSchedulingEngine.schedule(next).unwrap();
    assert_eq!(
        resumed.added_items,
        full.added_items[partial.added_items.len()..]
    );
    assert_eq!(resumed.anchor, full.anchor);
}

#[test]
fn classic_preserving_refresh_matches_uninterrupted_rotation_at_programme_boundaries() {
    for mode in [
        PlayoutMode::One,
        PlayoutMode::Multiple,
        PlayoutMode::Duration,
        PlayoutMode::Flood,
    ] {
        for order in [
            PlaybackOrder::Chronological,
            PlaybackOrder::Shuffle,
            PlaybackOrder::ShuffleInOrder,
            PlaybackOrder::Random,
            PlaybackOrder::RandomRotation,
        ] {
            for grouped in [false, true] {
                let original = request(mode, order, grouped);
                let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
                assert!(
                    full.added_items
                        .windows(2)
                        .all(|pair| pair[0].finish <= pair[1].start),
                    "overlapping generated intervals: {:?}",
                    full.added_items
                        .windows(2)
                        .filter(|pair| pair[0].finish > pair[1].start)
                        .map(|pair| (pair[0].start, pair[0].finish, pair[1].start, pair[1].finish))
                        .collect::<Vec<_>>()
                );
                let mut refresh = published_request(&original, &full);
                for clock in [
                    original.start + Duration::minutes(6),
                    original.start + Duration::minutes(26),
                ] {
                    refresh.start = clock;
                    let rebuilt = ClassicSchedulingEngine
                        .schedule(refresh.clone())
                        .unwrap_or_else(|error| {
                            panic!("{mode:?}, {order:?}, {grouped}, {clock}: {error}")
                        });
                    let seam = rebuilt.retain_through.unwrap();
                    assert!(seam > clock);
                    let expected = full
                        .added_items
                        .iter()
                        .filter(|item| item.start >= seam)
                        .cloned()
                        .collect::<Vec<_>>();
                    assert_eq!(
                        rebuilt.added_items, expected,
                        "{mode:?}, {order:?}, {grouped}, {clock}"
                    );
                    assert_eq!(
                        rebuilt.anchor, full.anchor,
                        "{mode:?}, {order:?}, {grouped}, {clock}"
                    );
                    assert_eq!(rebuilt.remove_before, Some(clock - Duration::hours(4)));
                }
            }
        }
    }
}

#[test]
fn classic_explicit_reset_restarts_fill_groups_after_the_preserved_programme() {
    for fill_mode in [
        FillWithGroupMode::FillWithOrderedGroups,
        FillWithGroupMode::FillWithShuffledGroups,
    ] {
        let mut original = request(PlayoutMode::One, PlaybackOrder::Chronological, false);
        original.reference_data.classic_schedule_items[0].fill_with_group_mode = fill_mode;
        fill_groups::test_group(&mut original.reference_data, 1);
        let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
        let mut reset = published_request(&original, &full);
        reset.start += Duration::minutes(6);
        reset.mode = PlayoutBuildMode::Reset;
        reset.playout.seed = 127;
        let result = ClassicSchedulingEngine.schedule(reset).unwrap();
        let mut fresh = original;
        fresh.start = result.retain_through.unwrap();
        fresh.playout.seed = 127;
        let expected = ClassicSchedulingEngine.schedule(fresh).unwrap();
        assert_eq!(result.fill_group_indices, expected.fill_group_indices);
    }
}

#[test]
fn classic_preserving_reset_keeps_boundary_and_starts_fresh_rotation() {
    let original = request(PlayoutMode::One, PlaybackOrder::Chronological, false);
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    let mut reset = published_request(&original, &full);
    reset.start += Duration::minutes(6);
    reset.mode = PlayoutBuildMode::Reset;
    let result = ClassicSchedulingEngine.schedule(reset).unwrap();
    assert_eq!(result.retain_through, Some(full.added_items[1].finish));
    assert_eq!(
        result.added_items[0].media_item_id,
        full.added_items[0].media_item_id
    );
    assert_ne!(
        result.added_items[0].guide_group,
        full.added_items[1].guide_group
    );
}

#[test]
fn classic_preserving_refresh_refuses_a_missing_programme_checkpoint() {
    let original = request(PlayoutMode::One, PlaybackOrder::Chronological, false);
    let full = ClassicSchedulingEngine.schedule(original.clone()).unwrap();
    let mut refresh = published_request(&original, &full);
    refresh.start += Duration::minutes(6);
    refresh
        .reference_data
        .existing_classic_checkpoints
        .retain(|checkpoint| checkpoint.checkpoint_date == original.start);
    let error = ClassicSchedulingEngine.schedule(refresh).unwrap_err();
    assert!(error.to_string().contains("checkpoint"));
}
