use super::*;

#[tokio::test]
async fn classic_flat_shuffle_continues_the_same_cycle_after_sqlite_restart() {
    assert_flat_shuffle_continuation("Shuffle", false).await;
}

#[tokio::test]
async fn classic_flat_shuffle_upgrades_from_the_matching_horizon_checkpoint() {
    assert_flat_shuffle_continuation("Shuffle", true).await;
}

#[tokio::test]
async fn classic_shuffle_in_order_survives_restart_and_upgrade() {
    for legacy in [false, true] {
        assert_flat_shuffle_continuation("ShuffleInOrder", legacy).await;
    }
}

async fn assert_flat_shuffle_continuation(order: &str, legacy: bool) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("flat-shuffle.sqlite");
    let pool = open_database(&path, true).await;
    seed_acceptance_fixture(&pool).await;
    pool.execute(
        r#"INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder")
               VALUES (91, 'Movies', 0);
           INSERT INTO "CollectionItem" ("CollectionId", "MediaItemId")
               VALUES (91, 101), (91, 102), (91, 201);
           UPDATE "ProgramScheduleItem" SET "CollectionType"='Collection',
               "CollectionId"=91, "PlaylistId"=NULL,
               "PreferredAudioLanguageCode"='nld', "PreferredSubtitleLanguageCode"='eng'
               WHERE "Id"=401;"#,
    )
    .await
    .unwrap();

    sqlx::query(r#"UPDATE "ProgramScheduleItem" SET "PlaybackOrder"=? WHERE "Id"=401"#)
        .bind(order)
        .execute(&pool)
        .await
        .unwrap();

    // Split just after the first film of the second cycle. Reapplying its seed
    // to the repository order would select that film again on the next draw.
    let start = common::fixed_time();
    let split = start + Duration::minutes(40);
    let finish = start + Duration::minutes(100);
    build_filler_window(&pool, PlayoutBuildMode::Reset, start, finish, true).await;
    let uninterrupted = playlist_timeline(&pool).await;
    assert_eq!(uninterrupted.len(), 10);
    assert!(uninterrupted.windows(2).all(|pair| pair[0].0 != pair[1].0));
    build_filler_window(&pool, PlayoutBuildMode::Reset, start, split, true).await;
    assert_eq!(playlist_timeline(&pool).await, uninterrupted[..4]);
    if legacy {
        // Simulate an older server retaining only the dated snapshot.
        pool.execute(r#"UPDATE "PlayoutAnchor" SET "Context" = NULL WHERE "PlayoutId" = 901"#)
            .await
            .unwrap();
    } else {
        // Prove Continue can also resume independently of dated Refresh rows.
        pool.execute(r#"DELETE FROM "PlayoutClassicCheckpoint" WHERE "PlayoutId" = 901"#)
            .await
            .unwrap();
    }
    pool.close().await;

    let pool = open_database(&path, false).await;
    build_filler_window(&pool, PlayoutBuildMode::Continue, split, finish, true).await;
    let resumed = playlist_timeline(&pool).await;
    assert_ne!(resumed[3].0, resumed[4].0, "repeated the film at the join");
    assert_eq!(resumed, uninterrupted);
    pool.close().await;
}

#[tokio::test]
async fn classic_inactive_shuffle_is_stored_once_and_resumes_after_refresh() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("alternate.sqlite");
    let pool = open_database(&path, true).await;
    seed_acceptance_fixture(&pool).await;
    pool.execute(r#"INSERT INTO "Collection" ("Id","Name","UseCustomPlaybackOrder") VALUES (91,'Movies',0);
        INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES (91,101),(91,102),(91,201);
        UPDATE "ProgramScheduleItem" SET "CollectionType"='Collection',"CollectionId"=91,
            "PlaylistId"=NULL,"PlaybackOrder"='Shuffle' WHERE "Id"=401;
        INSERT INTO "ProgramScheduleAlternate" ("PlayoutId","ProgramScheduleId","Index","DaysOfWeek",
            "LimitToDateRange","StartMonth","StartDay","EndMonth","EndDay")
            VALUES (901,302,0,'["Thursday"]',0,1,1,12,31);"#).await.unwrap();
    let start = common::fixed_time() + Duration::hours(13) + Duration::minutes(20);
    let midnight = start + Duration::minutes(40);
    let end = midnight + Duration::hours(1);
    let oracle = build_filler_window(
        &pool,
        PlayoutBuildMode::Reset,
        start,
        midnight + Duration::minutes(30),
        false,
    )
    .await;
    build_filler_window(&pool, PlayoutBuildMode::Reset, start, midnight, true).await;
    let split = midnight + Duration::minutes(30);
    build_filler_window(&pool, PlayoutBuildMode::Continue, midnight, split, true).await;
    build_filler_window(&pool, PlayoutBuildMode::Continue, split, end, true).await;
    let contexts: Vec<String> = sqlx::query_scalar(
        r#"SELECT "Context" FROM "PlayoutClassicCheckpoint" WHERE "PlayoutId"=901 ORDER BY "CheckpointDate""#
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(contexts.len(), 7);
    // The alternate only contains movie 201. Movie 101 belongs exclusively to
    // the inactive shuffle. Its full identity must occur in just one snapshot.
    assert_eq!(
        contexts
            .iter()
            .filter(|row| row.replace('\\', "").contains(r#""MediaItemId":101"#))
            .count(),
        1
    );
    pool.close().await;
    let pool = open_database(&path, false).await;
    refresh_inside_alternate(&pool, midnight, end).await;
    pool.execute(r#"DELETE FROM "ProgramScheduleAlternate" WHERE "PlayoutId"=901"#)
        .await
        .unwrap();
    let resumed = build_filler_window(
        &pool,
        PlayoutBuildMode::Continue,
        end,
        end + Duration::minutes(30),
        true,
    )
    .await;
    let ids = |items: &[ersatzrs_domain::PlayoutItem]| {
        items
            .iter()
            .map(|item| item.media_item_id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&resumed.added_items), ids(&oracle.added_items[4..]));
    pool.close().await;
}

async fn refresh_inside_alternate(
    pool: &SqlitePool,
    midnight: DateTime<Utc>,
    finish: DateTime<Utc>,
) {
    use ersatzrs_core::scheduling::{audit_classic_refresh_checkpoint, PlayoutPreservation};

    let start = midnight + Duration::minutes(15);
    let repositories = make_repositories(pool.clone());
    let playout = repositories
        .playout
        .get_with_anchor(RELATED_PLAYOUT_ID)
        .await
        .unwrap();
    let mut reference_data = repositories
        .scheduling
        .classic_reference_data(RELATED_PLAYOUT_ID, start, Duration::zero())
        .await
        .unwrap();
    reference_data.preservation = PlayoutPreservation::KeepCurrent;
    let request = SchedulingRequest {
        playout: playout.clone(),
        start,
        finish,
        mode: PlayoutBuildMode::Refresh,
        reference_data,
    };
    let mut broken = request.clone();
    broken
        .reference_data
        .existing_classic_checkpoints
        .retain(|c| c.checkpoint_date != midnight);
    let audit = audit_classic_refresh_checkpoint(&broken.reference_data, RELATED_PLAYOUT_ID, start);
    assert!(
        audit
            .diagnostic
            .as_deref()
            .is_some_and(|s| s.contains("inactive shuffle")),
        "{audit:?}"
    );
    assert!(PlayoutBuilder::default().build(broken).is_err());

    let result = PlayoutBuilder::default().build(request).unwrap();
    assert_eq!(
        result.retain_through,
        Some(midnight + Duration::minutes(20))
    );
    repositories
        .playout
        .apply_build_result(&result, &playout, Duration::zero())
        .await
        .unwrap();
}

#[tokio::test]
async fn classic_long_playlist_progress_survives_three_weeks_then_restart_refresh() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("long-playlist.sqlite");
    let pool = open_database(&path, true).await;
    seed_acceptance_fixture(&pool).await;
    pool.execute(r#"
        INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder") VALUES (91, 'Long playlist', 1);
        UPDATE "PlaylistItem" SET "CollectionType"='Collection', "CollectionId"=91,
            "MediaItemId"=NULL WHERE "Id"=101;
        UPDATE "ProgramScheduleItem" SET
            "PreferredAudioLanguageCode"='nld', "PreferredSubtitleLanguageCode"='eng' WHERE "Id"=401;
        UPDATE "ConfigElement" SET "Value"='2' WHERE "Key"='playout.days_to_build';
    "#).await.unwrap();
    let repositories = make_repositories(pool.clone());
    let mut item = repositories.program_schedule.get_item(401).await.unwrap();
    item.playout_mode = PlayoutMode::Flood;
    repositories
        .program_schedule
        .upsert_item(&item)
        .await
        .unwrap();
    for offset in 0..300 {
        let id = 1000 + offset;
        common::seed_media_item(&pool, id, 1).await;
        seed_movie(&pool, id, &format!("Long playlist {offset:03}")).await;
        sqlx::query(r#"INSERT INTO "CollectionItem" ("CollectionId", "MediaItemId", "CustomIndex") VALUES (91, ?, ?)"#)
            .bind(id).bind(offset).execute(&pool).await.unwrap();
    }
    pool.execute(r#"UPDATE "MediaVersion" SET "Duration"='06:00:00' WHERE "MovieId">=1000"#)
        .await
        .unwrap();
    let start = common::fixed_time()
        .date_naive()
        .and_hms_opt(20, 0, 0)
        .unwrap()
        .and_utc();
    run_classic_build(&pool, RELATED_PLAYOUT_ID, PlayoutBuildMode::Reset, start).await;
    for day in 1..=21 {
        run_classic_build(
            &pool,
            RELATED_PLAYOUT_ID,
            PlayoutBuildMode::Continue,
            start + Duration::days(day),
        )
        .await;
        assert_build_succeeded(&pool, RELATED_PLAYOUT_ID, "continue").await;
    }
    let refresh_at = start + Duration::days(21);
    let before = future_timeline(&pool, refresh_at).await;
    assert_eq!(
        before.first().unwrap().0,
        1084,
        "three weeks must consume 84 six-hour items"
    );
    pool.close().await;
    let pool = open_database(&path, false).await;
    run_classic_build(
        &pool,
        RELATED_PLAYOUT_ID,
        PlayoutBuildMode::Refresh,
        refresh_at,
    )
    .await;
    assert_build_succeeded(&pool, RELATED_PLAYOUT_ID, "refresh").await;
    let after = future_timeline(&pool, refresh_at).await;
    assert_eq!(
        after, before,
        "Refresh must preserve future identities, timestamps, settings and contexts"
    );
    assert!(after
        .iter()
        .all(|row| row.3.as_deref() == Some("nld") && row.4.as_deref() == Some("eng")));
    pool.close().await;
}

async fn future_timeline(pool: &SqlitePool, now: DateTime<Utc>) -> Vec<PlaylistTimelineRow> {
    playlist_timeline(pool)
        .await
        .into_iter()
        .filter(|row| {
            ersatzrs_time::NaiveDateTime::parse_from_str(&row.1, "%Y-%m-%d %H:%M:%S%.f")
                .unwrap()
                .and_utc()
                >= now
        })
        .collect()
}

#[tokio::test]
async fn classic_rerun_collection_identities_survive_restart_and_reject_legacy_state() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("rerun-identities.sqlite");
    let pool = open_database(&path, true).await;
    seed_acceptance_fixture(&pool).await;
    pool.execute(r#"
        INSERT INTO "RerunCollection" ("Id", "Name", "CollectionType", "MediaItemId", "FirstRunPlaybackOrder", "RerunPlaybackOrder")
            VALUES (91, 'First source', 'Movie', 101, 'Chronological', 'Chronological'),
                   (92, 'Second source', 'Movie', 102, 'Chronological', 'Chronological');
        UPDATE "ProgramScheduleItem" SET "CollectionType"='RerunFirstRun', "PlaylistId"=NULL, "RerunCollectionId"=91 WHERE "Id"=401;
    "#).await.unwrap();
    let repositories = make_repositories(pool.clone());
    let mut second = repositories.program_schedule.get_item(401).await.unwrap();
    second.id = 403;
    second.sort_order += 1;
    second.rerun_collection_id = Some(92);
    repositories
        .program_schedule
        .upsert_item(&second)
        .await
        .unwrap();
    let start = common::fixed_time();
    run_classic_build(&pool, RELATED_PLAYOUT_ID, PlayoutBuildMode::Reset, start).await;
    assert_build_succeeded(&pool, RELATED_PLAYOUT_ID, "reset").await;
    let before = playlist_timeline(&pool).await;
    assert_eq!(
        before.iter().take(4).map(|row| row.0).collect::<Vec<_>>(),
        [101, 102, 101, 102]
    );
    pool.close().await;
    let pool = open_database(&path, false).await;
    run_classic_build(&pool, RELATED_PLAYOUT_ID, PlayoutBuildMode::Refresh, start).await;
    assert_build_succeeded(&pool, RELATED_PLAYOUT_ID, "refresh").await;
    assert_eq!(playlist_timeline(&pool).await, before);
    let ids: Vec<i64> = sqlx::query_scalar(r#"SELECT DISTINCT "RerunCollectionId" FROM "PlayoutProgramScheduleAnchor" WHERE "PlayoutId"=? ORDER BY "RerunCollectionId""#)
        .bind(RELATED_PLAYOUT_ID).fetch_all(&pool).await.unwrap();
    assert_eq!(ids, [91, 92]);

    // Older builds omitted this part of the key. Do not guess which source owned it.
    pool.execute(r#"UPDATE "PlayoutProgramScheduleAnchor" SET "RerunCollectionId"=NULL"#)
        .await
        .unwrap();
    let reference =
        ersatzrs_infra::repositories::SqliteSchedulingContentRepository::new(pool.clone())
            .classic_reference_data(RELATED_PLAYOUT_ID, start, Duration::zero())
            .await
            .unwrap();
    assert!(
        !ersatzrs_core::scheduling::audit_classic_refresh_checkpoint(
            &reference,
            RELATED_PLAYOUT_ID,
            start
        )
        .is_complete(),
        "the shared health/preflight audit must reject ambiguous source identities"
    );
    let mut old = persisted_classic_rows(&pool, RELATED_PLAYOUT_ID).await;
    let refused = run_requested_playout_build(
        &pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(RELATED_PLAYOUT_ID, PlayoutBuildMode::Refresh),
        start,
        None,
    )
    .await;
    assert!(
        refused.is_err(),
        "ambiguous legacy anchors must refuse Refresh"
    );
    let mut after = persisted_classic_rows(&pool, RELATED_PLAYOUT_ID).await;
    old.build_status.clear();
    after.build_status.clear();
    assert!(
        old == after,
        "failed preflight must leave the old timeline and state intact"
    );
    pool.close().await;
}
