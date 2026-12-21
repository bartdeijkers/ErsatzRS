//! Exercise the real Classic loader, builder and publication transaction after reopening SQLite.
use super::{
    classic_groups::{build, database, reference},
    *,
};
use ersatzrs_core::{
    repositories::PlayoutRepository,
    scheduling::{
        audit_classic_runtime_state,
        PlayoutBuildMode::{self, Continue, Refresh, Reset},
        SchedulingResult,
    },
};
use ersatzrs_domain::FillWithGroupMode;
use ersatzrs_time::DateTime;

fn start() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 11, 11, 23, 20, 0).unwrap()
}

fn ids(result: &SchedulingResult) -> Vec<i64> {
    result.added_items.iter().map(|m| m.media_item_id).collect()
}

async fn show(pool: &SqlitePool) {
    for id in 14..=16 {
        common::seed_media_item(pool, id, 1).await;
        insert_episode(
            pool,
            id,
            id * 10,
            "Extra",
            i32::try_from(id - 11).unwrap(),
            "2026-01-15T00:00:00Z",
        )
        .await;
    }
    pool.execute(r#"UPDATE "MediaVersion" SET "Duration"='00:10:00' WHERE "EpisodeId" IS NOT NULL;
        UPDATE "ProgramScheduleItem" SET "CollectionType"='TelevisionShow',"CollectionId"=NULL,"MediaItemId"=10 WHERE "Id"=401;"#).await.unwrap();
}

async fn restart(url: &str, pool: SqlitePool, mode: PlayoutBuildMode) -> SchedulingResult {
    let seam = start() + Duration::minutes(40);
    let finish = start() + Duration::minutes(150);
    let (_, full) = build(&pool, start(), finish, Continue).await;
    let (playout, first) = build(&pool, start(), seam, Continue).await;
    assert_eq!(first.added_items.len(), 4);
    make_repositories(pool.clone())
        .playout
        .apply_build_result(&first, &playout, Duration::zero())
        .await
        .unwrap();
    pool.close().await;
    let pool = ersatzrs_infra::db::init(url).await.unwrap();
    assert!(audit_classic_runtime_state(&reference(&pool, seam).await).is_complete());
    let (_, resumed) = build(&pool, seam, finish, mode).await;
    assert_eq!(resumed.added_items, full.added_items[4..]);
    assert_eq!(resumed.anchor, full.anchor);
    full
}

#[tokio::test]
async fn classic_multipart_flat_cursor_past_group_count() {
    for mode in [Continue, Refresh] {
        let dir = tempfile::tempdir().unwrap();
        let url = format!("sqlite://{}", dir.path().join("parts.db").display());
        let pool = database(&url, PlaybackOrder::Shuffle, FillWithGroupMode::None).await;
        show(&pool).await;
        pool.execute(r#"UPDATE "ProgramSchedule" SET "KeepMultiPartEpisodesTogether"=1,"TreatCollectionsAsShows"=1 WHERE "Id"=301;
            UPDATE "EpisodeMetadata" SET "Title"='Story Part ' || "EpisodeNumber";"#).await.unwrap();
        let loaded = reference(&pool, start()).await;
        assert!(loaded.classic_shuffle.keep_parts && loaded.classic_shuffle.collections_as_shows);
        let full = restart(&url, pool, mode).await;
        assert_eq!(ids(&full), [12, 13, 14, 15, 16].repeat(3));
    }
}

#[tokio::test]
async fn classic_multipart_refresh_rebinds_changed_members_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("edited.db").display());
    let pool = database(&url, PlaybackOrder::Shuffle, FillWithGroupMode::None).await;
    show(&pool).await;
    pool.execute(r#"UPDATE "ProgramSchedule" SET "KeepMultiPartEpisodesTogether"=1 WHERE "Id"=301;
        INSERT INTO "Collection" ("Id","Name","UseCustomPlaybackOrder") VALUES(98,'story',0);
        INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES(98,12),(98,13),(98,14),(98,15),(98,16);
        UPDATE "ProgramScheduleItem" SET "CollectionType"='Collection',"CollectionId"=98,"MediaItemId"=NULL WHERE "Id"=401;
        UPDATE "EpisodeMetadata" SET "Title"='Story Part ' || "EpisodeNumber";"#).await.unwrap();
    let seam = start() + Duration::minutes(40);
    let (playout, first) = build(&pool, start(), seam, Continue).await;
    assert_eq!(ids(&first), [12, 13, 14, 15]);
    make_repositories(pool.clone())
        .playout
        .apply_build_result(&first, &playout, Duration::zero())
        .await
        .unwrap();
    pool.close().await;
    let pool = ersatzrs_infra::db::init(&url).await.unwrap();
    // Remove a consumed episode and add a new part at the end of the chain.
    pool.execute(r#"DELETE FROM "CollectionItem" WHERE "CollectionId"=98 AND "MediaItemId"=12"#)
        .await
        .unwrap();
    common::seed_media_item(&pool, 17, 1).await;
    insert_episode(&pool, 17, 170, "Story Part 6", 6, "2026-01-16T00:00:00Z").await;
    pool.execute(
        r#"INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES(98,17);
        UPDATE "MediaVersion" SET "Duration"='00:10:00' WHERE "EpisodeId"=17"#,
    )
    .await
    .unwrap();
    for mode in [Continue, Refresh] {
        let (_, resumed) = build(&pool, seam, seam + Duration::minutes(20), mode).await;
        assert_eq!(ids(&resumed), [16, 17]);
    }
}

#[tokio::test]
async fn classic_multi_collection_members_and_restart() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("multi.db").display());
    let pool = database(&url, PlaybackOrder::Shuffle, FillWithGroupMode::None).await;
    pool.execute(r#"UPDATE "MediaVersion" SET "Duration"='00:10:00' WHERE "EpisodeId" IS NOT NULL;
        UPDATE "ProgramScheduleItem" SET "CollectionType"='MultiCollection',"CollectionId"=NULL,"MultiCollectionId"=3 WHERE "Id"=401;
        DELETE FROM "CollectionItem" WHERE "CollectionId"=1 AND "MediaItemId"=20;
        UPDATE "SmartCollection" SET "Query"='title = Bonus OR title = Feature' WHERE "Id"=2;
        UPDATE "MultiCollectionItem" SET "ScheduleAsGroup"=1,"PlaybackOrder"='SeasonEpisode' WHERE "MultiCollectionId"=3;
        UPDATE "MultiCollectionSmartItem" SET "ScheduleAsGroup"=1,"PlaybackOrder"='Chronological' WHERE "MultiCollectionId"=3;
        INSERT INTO "Collection" ("Id","Name","UseCustomPlaybackOrder") VALUES(98,'loose',0);
        INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES(98,30),(98,31);
        INSERT INTO "MultiCollectionItem" ("MultiCollectionId","CollectionId","ScheduleAsGroup","PlaybackOrder") VALUES(3,98,0,'None');"#).await.unwrap();
    let loaded = reference(&pool, start()).await;
    let units = loaded.classic_shuffle.members.values().next().unwrap();
    assert_eq!(
        units
            .iter()
            .map(|g| g.iter().map(|m| m.id).collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [vec![12, 13], vec![30], vec![31], vec![20, 21]]
    );
    let full = restart(&url, pool, Continue).await;
    for cycle in ids(&full).chunks_exact(6) {
        assert!(cycle.windows(2).any(|p| p == [12, 13]));
        assert!(cycle.windows(2).any(|p| p == [20, 21]));
        let mut sorted = cycle.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, [12, 13, 20, 21, 30, 31]);
    }
}

#[tokio::test]
async fn classic_multi_collection_keeps_custom_order_and_distinct_track_overrides() {
    let pool = database(
        "sqlite::memory:",
        PlaybackOrder::Shuffle,
        FillWithGroupMode::None,
    )
    .await;
    pool.execute(r#"UPDATE "ProgramScheduleItem" SET "CollectionType"='MultiCollection',"CollectionId"=NULL,"MultiCollectionId"=3 WHERE "Id"=401;
        DELETE FROM "CollectionItem" WHERE "CollectionId"=1;
        INSERT INTO "CollectionItem" ("CollectionId","MediaItemId","CustomIndex","PreferredAudioLanguageCode","PreferredSubtitleLanguageCode")
        VALUES (1,20,2,'eng','nld'),(1,21,0,'fra','eng'),(1,20,1,'nld','eng');
        UPDATE "Collection" SET "UseCustomPlaybackOrder"=1 WHERE "Id"=1;
        UPDATE "MultiCollectionItem" SET "ScheduleAsGroup"=1,"PlaybackOrder"='Chronological' WHERE "MultiCollectionId"=3;"#).await.unwrap();
    let loaded = reference(&pool, start()).await;
    let units = loaded.classic_shuffle.members.values().next().unwrap();
    let tracks = |m: &ersatzrs_core::scheduling::SchedulingMediaItem| {
        (
            m.id,
            m.preferred_audio_language_code.clone(),
            m.preferred_subtitle_language_code.clone(),
        )
    };
    assert_eq!(
        units[0].iter().map(tracks).collect::<Vec<_>>(),
        [
            (21, Some("fra".into()), Some("eng".into())),
            (20, Some("nld".into()), Some("eng".into())),
            (20, Some("eng".into()), Some("nld".into()))
        ]
    );
    pool.execute(
        r#"UPDATE "MultiCollectionItem" SET "ScheduleAsGroup"=0 WHERE "MultiCollectionId"=3"#,
    )
    .await
    .unwrap();
    let loose = reference(&pool, start()).await;
    let singles = loose.classic_shuffle.members.values().next().unwrap();
    assert_eq!(singles.len(), 4);
    assert!(singles.iter().all(|u| u.len() == 1));
}

#[tokio::test]
async fn classic_template_by_guid_and_fallback() {
    // Isolate operator scripts from the process running other tests.
    const CHILD: &str = "CLASSIC_TEMPLATE_FIXTURE";
    #[expect(
        clippy::disallowed_methods,
        reason = "Test-only child process marker, independent of application settings"
    )]
    let Some(root) = std::env::var_os(CHILD) else {
        let dir = tempfile::tempdir().unwrap();
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(30),
            tokio::process::Command::new(std::env::current_exe().unwrap())
                .kill_on_drop(true)
                .args([
                    "--exact",
                    "classic_shuffle::classic_template_by_guid_and_fallback",
                    "--nocapture",
                ])
                .env(CHILD, dir.path())
                .env("ERSATZRS_APP_DATA_DIR", dir.path())
                .output(),
        )
        .await
        .expect("bounded template fixture")
        .unwrap();
        assert!(result.status.success(), "script test failed: {result:?}");
        assert!(dir
            .path()
            .join("scripts/multi-episode-shuffle/tvdb_show-guid.js")
            .is_file());
        return;
    };
    assert_eq!(
        ersatzrs_infra::file_system_layout::scripts_folder(),
        std::path::PathBuf::from(root).join("scripts")
    );
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("script.db").display());
    let pool = database(
        &url,
        PlaybackOrder::MultiEpisodeShuffle,
        FillWithGroupMode::None,
    )
    .await;
    let folder = ersatzrs_infra::file_system_layout::scripts_folder().join("multi-episode-shuffle");
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("tvdb_show-guid.js");
    let script="var numParts=2; function partNumberForEpisode(s,e){if (s===1 && e!==5) return e%2===0 ? 2 : 1;}";
    std::fs::write(&file, script).unwrap();
    assert!(reference(&pool, start())
        .await
        .classic_shuffle
        .parts
        .is_empty());
    show(&pool).await;
    let finish = start() + Duration::minutes(50);
    pool.execute(r#"UPDATE "ProgramScheduleItem" SET "PlaybackOrder"='Shuffle' WHERE "Id"=401"#)
        .await
        .unwrap();
    let (_, ordinary) = build(&pool, start(), finish, Continue).await;
    pool.execute(
        r#"UPDATE "ProgramScheduleItem" SET "PlaybackOrder"='MultiEpisodeShuffle' WHERE "Id"=401"#,
    )
    .await
    .unwrap();
    std::fs::remove_file(&file).unwrap();
    for invalid in [
        None,
        Some("syntax error"),
        Some("var numParts=2;function partNumberForEpisode(){return 3;}"),
        Some("var numParts=2;function partNumberForEpisode(){return 1;}"),
    ] {
        if let Some(text) = invalid {
            std::fs::write(&file, text).unwrap();
        }
        let (_, fallback) = build(&pool, start(), finish, Continue).await;
        assert_eq!(ids(&fallback), ids(&ordinary));
    }
    std::fs::write(&file, script).unwrap();
    assert_eq!(
        reference(&pool, start())
            .await
            .classic_shuffle
            .parts
            .values()
            .next()
            .unwrap()
            .len(),
        4
    );
    let full = restart(&url, pool, Continue).await;
    for cycle in ids(&full).chunks_exact(5) {
        let mut sorted = cycle.to_vec();
        sorted.sort_unstable();
        assert_eq!(sorted, [12, 13, 14, 15, 16]);
        for first in [12, 14] {
            let i = cycle.iter().position(|m| *m == first).unwrap();
            assert!(matches!(cycle.get(i + 1), Some(13 | 15)));
        }
    }
}

async fn rerun_database(url: &str) -> SqlitePool {
    let pool = database(url, PlaybackOrder::Shuffle, FillWithGroupMode::None).await;
    show(&pool).await;
    let repos = make_repositories(pool.clone());
    common::seed_profile_and_channel(&repos, 902).await;
    pool.execute(r#"INSERT INTO "Playout" ("Id","ChannelId","ProgramScheduleId","ScheduleKind","Seed") VALUES(902,902,301,'Classic',123);
        INSERT INTO "RerunCollection" ("Id","Name","CollectionType","MediaItemId","FirstRunPlaybackOrder","RerunPlaybackOrder")
        VALUES(6,'selected','TelevisionShow',10,'SeasonEpisode','Chronological'),(7,'other','TelevisionShow',10,'SeasonEpisode','Chronological');
        UPDATE "ProgramScheduleItem" SET "CollectionType"='RerunFirstRun',"MediaItemId"=NULL,"RerunCollectionId"=6 WHERE "Id"=401;
        UPDATE "EpisodeMetadata" SET "ReleaseDate"='2025-01-01T00:00:00Z' WHERE "EpisodeId"=15;
        INSERT INTO "RerunHistory" ("Id","PlayoutId","RerunCollectionId","MediaItemId","When") VALUES
        (1,901,6,12,'2026-10-10T00:00:00Z'),(2,901,6,15,'2026-10-10T00:00:00Z'),
        (3,901,7,13,'2026-10-10T00:00:00Z'),(4,902,6,13,'2026-10-10T00:00:00Z'),
        (5,901,6,20,'2026-10-10T00:00:00Z');"#).await.unwrap();
    repos
        .program_schedule
        .upsert_item(&ProgramScheduleItem {
            id: 402,
            program_schedule_id: 301,
            collection_type: CollectionType::RerunRerun,
            rerun_collection_id: Some(6),
            playout_mode: PlayoutMode::Multiple,
            multiple_count: Some("1".into()),
            sort_order: 1,
            playback_order: PlaybackOrder::Shuffle,
            ..Default::default()
        })
        .await
        .unwrap();
    pool
}

#[tokio::test]
async fn classic_rerun_history_import_restart_and_atomic_scoped_reset() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("rerun.db").display());
    let pool = rerun_database(&url).await;
    let repos = make_repositories(pool.clone());
    let seam = start() + Duration::minutes(20);
    let finish = start() + Duration::minutes(100);
    let (_, full) = build(&pool, start(), finish, Continue).await;
    let (playout, first) = build(&pool, start(), seam, Continue).await;
    assert_eq!(ids(&first), [13, 15]);
    assert_eq!(first.added_rerun_history.len(), 1);
    assert_eq!(first.added_rerun_history[0].media_item_id, 13);
    assert_eq!(first.added_rerun_history[0].date, start());
    assert!(first.rerun_history_to_remove.is_empty());
    repos
        .playout
        .apply_build_result(&first, &playout, Duration::zero())
        .await
        .unwrap();
    pool.close().await;
    let pool = ersatzrs_infra::db::init(&url).await.unwrap();
    let repos = make_repositories(pool.clone());
    let loaded = reference(&pool, seam).await;
    assert_eq!(loaded.existing_rerun_history.len(), 4);
    assert!(audit_classic_runtime_state(&loaded).is_complete());
    let (playout, resumed) = build(&pool, seam, finish, Continue).await;
    assert_eq!(resumed.added_items, full.added_items[2..]);
    assert_eq!(
        resumed
            .added_rerun_history
            .iter()
            .map(|m| m.media_item_id)
            .collect::<Vec<_>>(),
        [14, 16]
    );
    repos
        .playout
        .apply_build_result(&resumed, &playout, Duration::zero())
        .await
        .unwrap();
    let before = reference(&pool, seam).await;
    assert_eq!(before.existing_rerun_history.len(), 6);
    let (playout, reset) = build(&pool, start(), seam, Reset).await;
    assert_eq!(ids(&reset), [12, 12]);
    assert_eq!(reset.rerun_history_to_remove.len(), 6);
    pool.execute(r#"CREATE TRIGGER "fail_history" BEFORE INSERT ON "RerunHistory" BEGIN SELECT RAISE(ABORT,'rollback'); END;"#).await.unwrap();
    assert!(repos
        .playout
        .apply_build_result(&reset, &playout, Duration::zero())
        .await
        .is_err());
    let after = reference(&pool, seam).await;
    assert_eq!(after.existing_rerun_history, before.existing_rerun_history);
    assert_eq!(after.existing_items, before.existing_items);
    pool.execute(r#"DROP TRIGGER "fail_history""#)
        .await
        .unwrap();
    repos
        .playout
        .apply_build_result(&reset, &playout, Duration::zero())
        .await
        .unwrap();
    pool.close().await;
    let pool = ersatzrs_infra::db::init(&url).await.unwrap();
    let rows = sqlx::query_as::<_, (i64, i64, i64)>(
        r#"SELECT "PlayoutId","RerunCollectionId","MediaItemId" FROM "RerunHistory" ORDER BY 1,2"#,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, [(901, 6, 12), (901, 7, 13), (902, 6, 13)]);
}
