use super::tests::{randomized_reference, schedule, utc};
use super::*;
use crate::scheduling::{PlayoutBuildMode, PlayoutPreservation, SchedulingReferenceData};
use ersatzrs_domain::{Playout, PlayoutScheduleKind};

#[test]
fn block_preservation_retains_prefetched_blocks_and_restores_their_boundary() {
    let start = utc("2026-04-15T23:40:00.123Z");
    let reference = randomized_reference(start, PlaybackOrder::Shuffle);
    let full = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
    for mode in [PlayoutBuildMode::Refresh, PlayoutBuildMode::Reset] {
        let mut stored = reference.clone();
        publish(&mut stored, &full);
        stored.preservation = PlayoutPreservation::KeepCurrent;
        stored.preservation_not_before = Some(full.added_items[2].start + Duration::seconds(1));
        let result = BlockSchedulingEngine
            .schedule(request(stored, start + Duration::seconds(1), mode))
            .unwrap();
        assert_eq!(result.retain_through, full.added_items[2].guide_finish);
        assert_eq!(result.added_items[0].start, result.retain_through.unwrap());
        if mode == PlayoutBuildMode::Refresh {
            assert_eq!(result.added_items, full.added_items[3..]);
        }
    }
}

fn publish(reference: &mut SchedulingReferenceData, result: &SchedulingResult) {
    if result.clear_items {
        reference.existing_items.retain(|item| {
            result
                .retain_through
                .is_some_and(|seam| item.finish <= seam)
        });
        reference.existing_history.retain(|entry| {
            result.retain_through.is_some_and(|seam| {
                entry.when < seam && entry.finish.is_none_or(|finish| finish <= seam)
            })
        });
    }
    reference.existing_items.extend(result.added_items.clone());
    reference
        .existing_history
        .extend(result.added_history.clone());
    for (index, item) in reference.existing_items.iter_mut().enumerate() {
        item.id = i64::try_from(index + 1).unwrap();
    }
    for (index, entry) in reference.existing_history.iter_mut().enumerate() {
        entry.id = i64::try_from(index + 1).unwrap();
    }
}

fn request(
    reference_data: SchedulingReferenceData,
    now: DateTime<Utc>,
    mode: PlayoutBuildMode,
) -> SchedulingRequest {
    SchedulingRequest {
        playout: Playout {
            id: 100,
            seed: 127,
            schedule_kind: PlayoutScheduleKind::Block,
            ..Playout::default()
        },
        start: now,
        finish: now + Duration::hours(6),
        mode,
        reference_data,
    }
}

#[test]
fn block_preserving_refresh_matches_each_order_at_reused_guide_groups() {
    let start = utc("2026-04-15T23:40:00.123Z");
    for order in [
        PlaybackOrder::Chronological,
        PlaybackOrder::SeasonEpisode,
        PlaybackOrder::Shuffle,
        PlaybackOrder::Random,
        PlaybackOrder::RandomRotation,
    ] {
        let reference = randomized_reference(start, order);
        let uninterrupted = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
        for index in [0, 2, 5] {
            let mut stored = reference.clone();
            publish(&mut stored, &uninterrupted);
            stored.preservation = PlayoutPreservation::KeepCurrent;
            let now = uninterrupted.added_items[index].start + Duration::milliseconds(1234);
            let result = BlockSchedulingEngine
                .schedule(request(stored, now, PlayoutBuildMode::Refresh))
                .unwrap();
            assert!(result.clear_items);
            assert_eq!(
                result.retain_through,
                uninterrupted.added_items[index].guide_finish
            );
            assert_eq!(
                result.added_items,
                uninterrupted.added_items[index + 1..],
                "{order:?}, index {index}"
            );
            assert!(result.items_to_remove.is_empty());
        }
    }
}

#[test]
fn block_preserving_reset_keeps_prefix_and_future_refresh_uses_new_rotation() {
    let start = utc("2026-04-15T23:40:00.123Z");
    for order in [
        PlaybackOrder::Chronological,
        PlaybackOrder::Shuffle,
        PlaybackOrder::RandomRotation,
    ] {
        let reference = randomized_reference(start, order);
        let original = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
        let seam = original.added_items[2].finish;
        let mut stored = reference.clone();
        publish(&mut stored, &original);
        stored.preservation = PlayoutPreservation::KeepCurrent;
        let mut reset_request = request(
            stored.clone(),
            original.added_items[2].start + Duration::seconds(1),
            PlayoutBuildMode::Reset,
        );
        reset_request.playout.seed = -953;
        let reset = BlockSchedulingEngine.schedule(reset_request).unwrap();
        let mut fresh = reference.clone();
        fresh.effective_blocks.retain(|block| block.start >= seam);
        let expected = schedule(fresh, seam, Duration::hours(6), 100, -953);
        assert_eq!(reset.added_items, expected.added_items, "{order:?}");
        assert_eq!(reset.retain_through, Some(seam));
        publish(&mut stored, &reset);
        let mut refresh = request(
            stored,
            reset.added_items[0].start + Duration::seconds(1),
            PlayoutBuildMode::Refresh,
        );
        refresh.playout.seed = -953;
        refresh.playout.anchor = reset.anchor;
        let rebuilt = BlockSchedulingEngine.schedule(refresh).unwrap();
        assert_eq!(rebuilt.added_items, expected.added_items[1..], "{order:?}");
    }
}

#[test]
fn block_preserving_refresh_refuses_legacy_history_but_reset_recovers() {
    let start = utc("2026-04-15T23:40:00Z");
    let mut reference = randomized_reference(start, PlaybackOrder::Shuffle);
    let first = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
    publish(&mut reference, &first);
    reference.existing_history[0].details = "{}".into();
    reference.preservation = PlayoutPreservation::KeepCurrent;
    let now = start + Duration::minutes(1);
    assert!(BlockSchedulingEngine
        .schedule(request(reference.clone(), now, PlayoutBuildMode::Refresh))
        .unwrap_err()
        .to_string()
        .contains("missing history checkpoint"));
    let reset = BlockSchedulingEngine
        .schedule(request(reference, now, PlayoutBuildMode::Reset))
        .unwrap();
    assert_eq!(reset.retain_through, first.added_items[0].guide_finish);
}

#[test]
fn block_preserving_refresh_retains_start_break_and_filler_remainder() {
    let start = utc("2026-04-15T23:50:00Z");
    let mut reference = super::tests::filler_reference_data(start);
    reference.effective_blocks[0].duration = Duration::minutes(20);
    reference.media_by_key.insert(
        "roll".into(),
        vec![SchedulingMediaItem::new(91, Duration::minutes(2))],
    );
    reference.effective_blocks[0]
        .deco
        .as_mut()
        .unwrap()
        .break_content
        .push(EffectiveBreakContent {
            id: 81,
            placement: DecoBreakPlacement::BlockStart,
            content: "roll".into(),
            collection_key: SchedulingCollectionKey {
                collection_type: CollectionType::Collection,
                collection_id: Some(81),
                ..SchedulingCollectionKey::default()
            },
        });
    let initial = schedule(reference.clone(), start, Duration::hours(1), 100, 127);
    assert_eq!(initial.added_items[0].media_item_id, 91);
    for minutes in [1, 5, 21] {
        let mut stored = reference.clone();
        publish(&mut stored, &initial);
        stored.preservation = PlayoutPreservation::KeepCurrent;
        let rebuilt = BlockSchedulingEngine
            .schedule(request(
                stored,
                start + Duration::minutes(minutes),
                PlayoutBuildMode::Refresh,
            ))
            .unwrap();
        let seam = start + Duration::minutes(25);
        assert_eq!(rebuilt.retain_through, Some(seam));
        assert_eq!(
            rebuilt.added_items,
            initial
                .added_items
                .iter()
                .filter(|item| item.start >= seam)
                .cloned()
                .collect::<Vec<_>>()
        );
        assert!(rebuilt.items_to_remove.is_empty());
    }
}

#[test]
fn block_explicit_replacement_starts_at_clock_and_keep_refuses_ambiguous_timeline() {
    let start = utc("2026-04-15T23:40:00Z");
    let mut reference = randomized_reference(start, PlaybackOrder::Chronological);
    // Replacement must fit the remainder of the fixed block; BeforeDurationEnd
    // correctly defers an oversized programme to the next configured block.
    for item in reference.media_by_key.get_mut("series").unwrap() {
        item.duration = Duration::minutes(10);
    }
    let initial = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
    publish(&mut reference, &initial);
    let now = start + Duration::minutes(1);
    reference.existing_items[1].start = now;
    reference.preservation = PlayoutPreservation::KeepCurrent;
    assert!(BlockSchedulingEngine
        .schedule(request(reference.clone(), now, PlayoutBuildMode::Reset))
        .unwrap_err()
        .to_string()
        .contains("overlapping"));

    reference.preservation = PlayoutPreservation::ReplaceCurrent;
    for mode in [PlayoutBuildMode::Refresh, PlayoutBuildMode::Reset] {
        let result = BlockSchedulingEngine
            .schedule(request(reference.clone(), now, mode))
            .unwrap();
        assert!(result.clear_items);
        assert_eq!(result.retain_through, None);
        assert_eq!(result.added_items[0].start, now);
        assert!(result
            .added_items
            .windows(2)
            .all(|pair| pair[0].finish <= pair[1].start));
    }
}

#[test]
fn block_incompatible_anchor_is_refused_and_explicit_reset_recovers() {
    let start = utc("2026-04-15T23:40:00Z");
    let mut reference = randomized_reference(start, PlaybackOrder::Shuffle);
    let initial = schedule(reference.clone(), start, Duration::hours(6), 100, 127);
    publish(&mut reference, &initial);
    reference.preservation = PlayoutPreservation::KeepCurrent;
    for context in [
        "not json",
        r#"{"version":99}"#,
        r#"{"smart_shuffle":{"version":99,"recent":[]}}"#,
    ] {
        let mut refresh = request(
            reference.clone(),
            start + Duration::minutes(1),
            PlayoutBuildMode::Refresh,
        );
        refresh.playout.anchor = Some(ersatzrs_domain::PlayoutAnchor {
            context: Some(context.into()),
            ..ersatzrs_domain::PlayoutAnchor::default()
        });
        assert!(BlockSchedulingEngine
            .schedule(refresh.clone())
            .unwrap_err()
            .to_string()
            .contains("anchor"));
        refresh.mode = PlayoutBuildMode::Reset;
        let reset = BlockSchedulingEngine.schedule(refresh).unwrap();
        assert_eq!(reset.retain_through, initial.added_items[0].guide_finish);
    }
}

#[test]
fn block_collection_change_inside_a_running_block_keeps_the_consumed_slots() {
    let start = utc("2026-04-15T12:00:00Z");
    for order in [
        PlaybackOrder::Chronological,
        PlaybackOrder::Shuffle,
        PlaybackOrder::Random,
    ] {
        let mut reference = randomized_reference(start, order);
        reference.effective_blocks.truncate(1);
        let block = &mut reference.effective_blocks[0];
        let source = block.items[0].clone();
        block.items = (1..=4)
            .map(|id| EffectiveBlockItem {
                id,
                ..source.clone()
            })
            .collect();
        for video in reference.media_by_key.get_mut("series").unwrap() {
            video.duration = Duration::minutes(4);
        }
        let full = schedule(reference.clone(), start, Duration::hours(1), 100, 127);
        publish(&mut reference, &full);
        let now = start + Duration::minutes(5);
        reference
            .media_by_key
            .get_mut("series")
            .unwrap()
            .push(SchedulingMediaItem::new(77, Duration::minutes(4)));
        let update = BlockSchedulingEngine
            .schedule(request(reference.clone(), now, PlayoutBuildMode::Continue))
            .unwrap();
        assert_eq!(update.items_to_remove, [3, 4]);
        assert_eq!(update.added_items[0].start, full.added_items[1].finish);
        assert_eq!(update.added_items.len(), 2);
        for (new, old) in update.added_items.iter().zip(&full.added_items[2..]) {
            assert_eq!(new.guide_start, Some(start));
            let slot = |item: &ersatzrs_domain::PlayoutItem| {
                serde_json::from_str::<serde_json::Value>(item.scheduling_context.as_ref().unwrap())
                    .unwrap()["BlockItemId"]
                    .clone()
            };
            assert_eq!(slot(new), slot(old));
        }
        reference
            .existing_items
            .retain(|i| !update.items_to_remove.contains(&i.id));
        reference
            .existing_history
            .retain(|h| !update.history_to_remove.contains(&h.id));
        publish(&mut reference, &update);
        let repeated = BlockSchedulingEngine
            .schedule(request(reference, now, PlayoutBuildMode::Continue))
            .unwrap();
        assert!(repeated.items_to_remove.is_empty() && repeated.added_items.is_empty());
    }
}

#[test]
fn jukebox_refresh_claims_next_free_clip_inside_a_partially_pruned_block() {
    use crate::scheduling::jukebox::{JukeboxCooldowns, JukeboxRotation, RotationRequest};
    for order in [PlaybackOrder::Shuffle, PlaybackOrder::Chronological] {
        let start = utc("2026-04-15T12:00:00Z");
        let mut reference = randomized_reference(start, order);
        reference.effective_blocks.truncate(1);
        let block = &mut reference.effective_blocks[0];
        block.duration = Duration::hours(1);
        let source = block.items[0].clone();
        block.items = (1..=12)
            .map(|id| EffectiveBlockItem {
                id,
                ..source.clone()
            })
            .collect();
        for video in reference.media_by_key.get_mut("series").unwrap() {
            video.duration =
                Duration::minutes(if video.id == 4 && order == PlaybackOrder::Chronological {
                    4
                } else {
                    5
                });
        }
        let full = schedule(reference.clone(), start, Duration::hours(1), 100, 127);
        publish(&mut reference, &full);
        reference.preservation = PlayoutPreservation::KeepCurrent;
        let now = start + Duration::minutes(7);
        reference.existing_history.remove(0);
        reference.jukebox = Some(std::sync::Arc::new(JukeboxRotation {
            collections: BTreeMap::new(),
            not_before: now,
            requests: vec![RotationRequest {
                id: 77,
                collection_id: 10,
                media_id: 4,
                expires_at: start + Duration::days(1),
                cooldowns: JukeboxCooldowns {
                    video_minutes: 0,
                    artist_minutes: 0,
                },
                deferred: Vec::new(),
            }],
            prior_starts: BTreeMap::new(),
            prior_artist_starts: BTreeMap::new(),
            artist_keys: BTreeMap::new(),
        }));
        // A previous build left an overlapping, already finished clip. The
        // running clip and its successor are unambiguous. Never ignore a
        // conflict involving either of them, including under a prefetch floor.
        let mut conflict = reference.clone();
        conflict
            .existing_items
            .push(reference.existing_items[1].clone());
        conflict.preservation_not_before = Some(start + Duration::minutes(12));
        assert!(BlockSchedulingEngine
            .schedule(request(conflict, now, PlayoutBuildMode::Refresh))
            .is_err());
        let mut old = reference.existing_items[0].clone();
        old.id = 99;
        old.finish -= Duration::seconds(1);
        reference.existing_items.push(old);
        for (floor, next_index) in [(now, 2), (start + Duration::minutes(12), 3)] {
            reference.preservation_not_before = Some(floor);
            let rebuilt = BlockSchedulingEngine
                .schedule(request(reference.clone(), now, PlayoutBuildMode::Refresh))
                .unwrap();
            let claimed = &rebuilt.added_items[0];
            let expected = &full.added_items[next_index];
            assert_eq!(rebuilt.retain_through, Some(expected.start));
            assert_eq!(claimed.start, expected.start);
            assert_eq!(claimed.media_item_id, 4);
            assert_eq!(claimed.jukebox_request_id, Some(77));
            assert_eq!(claimed.guide_start, Some(start));
            assert_eq!(claimed.guide_finish, Some(start + Duration::hours(1)));
            assert_eq!(claimed.scheduling_context, expected.scheduling_context);
            assert_eq!(rebuilt.added_items.len(), 12 - next_index);
            if order == PlaybackOrder::Chronological {
                assert_eq!(rebuilt.added_items[1].start, claimed.finish);
                assert_eq!(
                    rebuilt.added_items[1].media_item_id,
                    full.added_items[next_index + 1].media_item_id
                );
            }
        }
    }
}

#[test]
fn jukebox_shifted_block_keeps_reservations_and_resumes_at_the_next_clip() {
    use crate::scheduling::jukebox::{JukeboxCooldowns, JukeboxRotation, RotationRequest};

    let start = utc("2026-04-15T12:00:00Z");
    let mut reference = randomized_reference(start, PlaybackOrder::Chronological);
    reference.effective_blocks.truncate(1);
    let block = &mut reference.effective_blocks[0];
    let source = block.items[0].clone();
    block.items = (1..=6)
        .map(|id| EffectiveBlockItem {
            id,
            ..source.clone()
        })
        .collect();
    for video in reference.media_by_key.get_mut("series").unwrap() {
        video.duration = Duration::minutes(3);
    }

    // Reset partway through the configured block. The published guide starts
    // late but still ends at the original template boundary.
    let shifted = start + Duration::minutes(2);
    reference.preservation = PlayoutPreservation::ReplaceCurrent;
    let reset = BlockSchedulingEngine
        .schedule(request(reference.clone(), shifted, PlayoutBuildMode::Reset))
        .unwrap();
    assert_eq!(reset.added_items[0].guide_start, Some(shifted));
    publish(&mut reference, &reset);
    let now = shifted + Duration::minutes(1);
    let reserved = reference.existing_items[1].start;
    reference.existing_items[1].jukebox_request_id = Some(76);
    reference.preservation_not_before = Some(reserved);
    reference.preservation = PlayoutPreservation::KeepCurrent;
    reference.jukebox = Some(std::sync::Arc::new(JukeboxRotation {
        collections: BTreeMap::new(),
        not_before: now,
        requests: vec![RotationRequest {
            id: 77,
            collection_id: 10,
            media_id: 4,
            expires_at: start + Duration::days(1),
            cooldowns: JukeboxCooldowns {
                video_minutes: 0,
                artist_minutes: 0,
            },
            deferred: Vec::new(),
        }],
        prior_starts: BTreeMap::new(),
        prior_artist_starts: BTreeMap::new(),
        artist_keys: BTreeMap::new(),
    }));

    for mode in [PlayoutBuildMode::Continue, PlayoutBuildMode::Reset] {
        let mut maintenance = reference.clone();
        maintenance.preservation = PlayoutPreservation::EngineDefault;
        let continued = BlockSchedulingEngine
            .schedule(request(maintenance, now, mode))
            .unwrap();
        assert!(continued.items_to_remove.is_empty());
        assert!(continued.added_items.is_empty());
    }
    let refreshed = BlockSchedulingEngine
        .schedule(request(reference.clone(), now, PlayoutBuildMode::Refresh))
        .unwrap();
    let next = reference.existing_items[2].start;
    assert_eq!(refreshed.retain_through, Some(next));
    assert_eq!(refreshed.added_items[0].start, next);
    assert_eq!(refreshed.added_items[0].guide_start, Some(shifted));
    assert_eq!(
        refreshed.added_items[0].guide_finish,
        Some(start + Duration::minutes(20))
    );
    assert_eq!(refreshed.added_items[0].jukebox_request_id, Some(77));
    publish(&mut reference, &refreshed);
    let repeated = BlockSchedulingEngine
        .schedule(request(reference.clone(), now, PlayoutBuildMode::Continue))
        .unwrap();
    assert!(repeated.items_to_remove.is_empty());
    assert!(repeated.added_items.is_empty());

    reference.effective_blocks[0]
        .block_key
        .as_mut()
        .unwrap()
        .template_updated_ticks += 1;
    let edited = BlockSchedulingEngine
        .schedule(request(reference, now, PlayoutBuildMode::Continue))
        .unwrap();
    assert!(!edited.items_to_remove.is_empty());
    assert_eq!(edited.added_items[0].guide_start, Some(start));
}

#[test]
fn ordinary_jukebox_rotation_applies_item_cooldown_without_requests() {
    use crate::scheduling::jukebox::{CollectionRotation, JukeboxCooldowns, JukeboxRotation};
    let now = utc("2026-04-15T12:00:00Z");
    let reference = randomized_reference(now, PlaybackOrder::Chronological);
    let initial = schedule(reference.clone(), now, Duration::hours(1), 100, 127);
    let first = initial.added_items[0].media_item_id;
    for (minutes, all_cooling, expect_first) in
        [(31, false, false), (30, false, true), (31, true, true)]
    {
        let mut reference = reference.clone();
        let prior = now - Duration::minutes(30);
        let mut prior_starts = BTreeMap::from([(first, prior)]);
        if all_cooling {
            prior_starts.extend(
                reference.media_by_key["series"]
                    .iter()
                    .map(|m| (m.id, prior)),
            );
        }
        let policy = CollectionRotation {
            defaults: JukeboxCooldowns {
                video_minutes: 60,
                artist_minutes: 0,
            },
            video_minutes: BTreeMap::from([(first, minutes)]),
        };
        reference.jukebox = Some(std::sync::Arc::new(JukeboxRotation {
            collections: BTreeMap::from([(10, policy)]),
            not_before: now,
            requests: vec![],
            prior_starts,
            prior_artist_starts: BTreeMap::new(),
            artist_keys: BTreeMap::new(),
        }));
        let rebuilt = schedule(reference, now, Duration::hours(1), 100, 127);
        assert_eq!(rebuilt.added_items[0].media_item_id == first, expect_first);
        assert_eq!(rebuilt.added_items[0].start, now);
        assert_eq!(rebuilt.added_items[0].jukebox_request_id, None);
    }
}
