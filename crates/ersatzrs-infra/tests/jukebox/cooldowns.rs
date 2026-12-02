use super::{approved_block_request, common};
use ersatzrs_core::{
    locking::EntityLocker,
    scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
};
use ersatzrs_infra::{
    jukebox_cooldowns::save_collection,
    maintenance::{
        run_requested_playout_build, run_requested_playout_build_cancellable,
        PlayoutBuildCancellation,
    },
    repositories::make_repositories,
};
use ersatzrs_time::{DateTime, Duration, Utc};
use sqlx::{Executor, SqlitePool};
use std::sync::{Arc, Once};

async fn edition(pool: &SqlitePool, collection: i64, video: u32, artist: u32) {
    sqlx::query("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document,VideoCooldownMinutes,ArtistCooldownMinutes)
        VALUES(?,'fixture','digest','initial','{}',?,?)")
        .bind(collection).bind(video).bind(artist).execute(pool).await.unwrap();
}

async fn ordinary_start(pool: &SqlitePool, playout: i64, media: i64, when: DateTime<Utc>) {
    sqlx::query("INSERT INTO PlayoutItem(PlayoutId,MediaItemId,Start,Finish,InPoint,OutPoint,GuideGroup,FillerKind,DisableWatermarks)
        VALUES(?,?,?,?,'00:00:00','00:03:00',1,0,0)")
        .bind(playout).bind(media)
        .bind(when.format("%Y-%m-%d %H:%M:%S").to_string())
        .bind((when + Duration::minutes(3)).format("%Y-%m-%d %H:%M:%S").to_string())
        .execute(pool).await.unwrap();
}

#[tokio::test]
async fn jukebox_cooldowns_respect_daypart_channel_pruned_history_and_exact_boundary() {
    // "prior" is an ordinary video on the previous daypart. 1 shares an
    // artist with requested clip 11. The evening collection owns the rules.
    for (prior, video, artist, other_channel, prune, expected) in [
        (11, 101, 0, false, false, false),
        (11, 101, 0, false, true, false),
        (1, 0, 101, false, true, false),
        (1, 0, 101, false, false, false),
        (11, 100, 100, false, true, true),
        (11, 101, 101, true, true, true),
        (1, 200, 0, false, true, true),
    ] {
        let (pool, now, request) = approved_block_request().await;
        pool.execute(
            "INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES(2,'evening',0);
            INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES(2,11);
            UPDATE BlockItem SET CollectionId=2 WHERE BlockId=2;
            UPDATE JukeboxRequest SET JukeboxCollectionId=2;",
        )
        .await
        .unwrap();
        // A collaboration can repeat even when the primary artist differs.
        common::seed_media_item(&pool, 101, 1).await;
        pool.execute(
            "INSERT INTO Artist(Id) VALUES(101);
            UPDATE MusicVideo SET ArtistId=101 WHERE Id=1;
            INSERT INTO MusicVideoMetadata(Id,MusicVideoId,DateAdded,DateUpdated,MetadataKind)
                VALUES(1,1,'2000','2000',0),(11,11,'2000','2000',0);
            INSERT INTO MusicVideoArtist(MusicVideoMetadataId,Name)
                VALUES(1,' Guest '),(11,'guest');",
        )
        .await
        .unwrap();
        edition(&pool, 1, 0, 0).await;
        edition(&pool, 2, video, artist).await;
        let playout = if other_channel {
            common::seed_profile_and_channel(&make_repositories(pool.clone()), 2).await;
            pool.execute(
                "INSERT INTO Playout(Id,ChannelId,ScheduleKind,Seed) VALUES(2,2,2,1);
                INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES(2,1);",
            )
            .await
            .unwrap();
            2
        } else {
            1
        };
        ordinary_start(&pool, playout, prior, now - Duration::minutes(90)).await;
        if prune {
            pool.execute("DELETE FROM PlayoutItem").await.unwrap();
        }
        run_requested_playout_build(
            &pool,
            &EntityLocker::new(),
            PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
            now,
            None,
        )
        .await
        .unwrap();
        let start: Option<String> =
            sqlx::query_scalar("SELECT ScheduledStart FROM JukeboxRequest WHERE Id=?")
                .bind(request.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        let slot = (now + Duration::minutes(10))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string();
        assert_eq!(
            start.as_ref(),
            expected.then_some(&slot),
            "prior={prior}, video={video}, artist={artist}, other={other_channel}, prune={prune}"
        );
    }
}

#[tokio::test]
async fn jukebox_cooldown_edit_during_build_rechecks_older_play_and_keeps_request_eligible() {
    let (pool, now, request) = approved_block_request().await;
    edition(&pool, 1, 0, 0).await;
    ordinary_start(&pool, 1, 1, now - Duration::hours(2)).await;
    pool.execute("DELETE FROM PlayoutItem").await.unwrap();

    // The blocking scheduler first polls cancellation after loading its
    // snapshot. Commit a real operator edit from a separate transaction there.
    let edited = pool.clone();
    let runtime = tokio::runtime::Handle::current();
    let once = Once::new();
    let executor_thread = std::thread::current().id();
    let edit_after_snapshot: PlayoutBuildCancellation = Arc::new(move || {
        // Ignore the outer owner's preflight poll on the test executor.
        if std::thread::current().id() == executor_thread {
            return false;
        }
        once.call_once(|| {
            runtime
                .block_on(save_collection(
                    &edited,
                    1,
                    "initial",
                    (Some(0), Some(0)),
                    (Some(0), Some(180)),
                ))
                .unwrap();
        });
        false
    });
    let locker = EntityLocker::new();
    let build = PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset);
    let publication_error = run_requested_playout_build_cancellable(
        &pool,
        &locker,
        build,
        now,
        None,
        Some(&edit_after_snapshot),
    )
    .await
    .unwrap_err();
    assert!(publication_error
        .to_string()
        .contains("jukebox_cooldown_changed"));
    let state: (String, i64, Option<String>, i64) = sqlx::query_as(
        "SELECT State,SchedulingAttempts,RetryAfter,QueuePosition FROM JukeboxRequest WHERE Id=?",
    )
    .bind(request.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        state,
        ("Accepted".into(), 0, None, request.queue_position.unwrap())
    );
    let refresh: (i64, String, String) = sqlx::query_as(
        "SELECT State, Diagnostic, NextAttempt FROM ScanPlayoutRefreshIntent WHERE PlayoutId=1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(refresh.0, 0);
    assert_eq!(refresh.1, "jukebox_cooldown_changed");
    assert!(!refresh.2.is_empty());
    assert_eq!(
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM PlayoutItem")
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );

    // Clearing the override restores the builtin 15-minute artist interval.
    save_collection(&pool, 1, "initial", (Some(0), Some(180)), (Some(0), None))
        .await
        .unwrap();
    run_requested_playout_build(&pool, &locker, build, now, None)
        .await
        .unwrap();
    let reserved: (i64, String) =
        sqlx::query_as("SELECT Id,Start FROM PlayoutItem WHERE JukeboxRequestId=?")
            .bind(request.id)
            .fetch_one(&pool)
            .await
            .unwrap();

    // More restrictive rules apply only to new commitments.
    save_collection(&pool, 1, "initial", (Some(0), None), (Some(500), Some(500)))
        .await
        .unwrap();
    run_requested_playout_build(
        &pool,
        &locker,
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Refresh),
        now,
        None,
    )
    .await
    .unwrap();
    let preserved: (i64, String) =
        sqlx::query_as("SELECT Id,Start FROM PlayoutItem WHERE JukeboxRequestId=?")
            .bind(request.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(preserved, reserved);
}

#[tokio::test]
async fn jukebox_item_cooldown_skips_only_the_cooling_request_in_approval_order() {
    use ersatzrs_core::repositories::jukebox::JukeboxRepository;
    use ersatzrs_domain::jukebox::Admission;
    let (pool, now, first) = approved_block_request().await;
    edition(&pool, 1, 0, 0).await;
    pool.execute(
        "INSERT INTO JukeboxItemCooldown(CollectionId,MediaItemId,VideoCooldownMinutes)
        VALUES(1,11,101)",
    )
    .await
    .unwrap();
    ordinary_start(&pool, 1, 11, now - Duration::minutes(90)).await;

    let second = super::recorded(
        make_repositories(pool.clone())
            .jukebox
            .submit(&super::submission("second", 1), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    run_requested_playout_build(
        &pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None,
    )
    .await
    .unwrap();
    let statuses: Vec<(i64, String, i64)> =
        sqlx::query_as("SELECT Id,State,QueuePosition FROM JukeboxRequest ORDER BY QueuePosition")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        statuses,
        [
            (first.id, "Accepted".into(), first.queue_position.unwrap()),
            (second.id, "Queued".into(), second.queue_position.unwrap()),
        ]
    );
}

#[tokio::test]
async fn jukebox_adapter_uses_current_addon_settings_after_replacing_a_playout() {
    use ersatzrs_core::repositories::PlayoutRepository;
    let (pool, now, request) = approved_block_request().await;
    edition(&pool, 1, 0, 0).await;
    save_collection(&pool, 1, "initial", (Some(0), Some(0)), (None, None))
        .await
        .unwrap();
    let manifest = serde_json::json!({"capabilities":[{"id":"jukebox.viewer.v1"}],"settings":[
        {"key":"ARTIST_COOLDOWN_MINUTES","kind":"integer","default":"15"},
    ]});
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt)
        VALUES('fixture','0.1.1',1,'digest','digest',?,'fixture','2000','2000')")
        .bind(manifest.to_string()).execute(&pool).await.unwrap();
    pool.execute("INSERT INTO AddonSetting(AddonId,Key,Value) VALUES('fixture','ARTIST_COOLDOWN_MINUTES','180')")
        .await.unwrap();

    let earlier = now - Duration::minutes(90);
    ordinary_start(&pool, 1, 1, earlier).await;
    ordinary_start(&pool, 1, 11, now + Duration::minutes(3)).await;
    let repos = make_repositories(pool.clone());
    repos.playout.delete_admin(1).await.unwrap();
    let archived: Vec<(i64, String)> =
        sqlx::query_as("SELECT MediaItemId,Start FROM JukeboxLastVideoStart WHERE ChannelId=1")
            .fetch_all(&pool)
            .await
            .unwrap();
    let earlier_text = earlier.format("%Y-%m-%d %H:%M:%S").to_string();
    assert_eq!(archived, [(1, earlier_text.clone())]);
    assert_eq!(
        sqlx::query_scalar::<_, String>(
            "SELECT Start FROM JukeboxLastArtistStart WHERE ChannelId=1 AND ArtistKey='artist:100'"
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        earlier_text
    );
    let locker = EntityLocker::new();
    for (playout, interval, expected) in [(2, "180", "Accepted"), (3, "100", "Queued")] {
        sqlx::query("UPDATE AddonSetting SET Value=? WHERE AddonId='fixture' AND Key='ARTIST_COOLDOWN_MINUTES'")
            .bind(interval).execute(&pool).await.unwrap();
        sqlx::query("INSERT INTO Playout(Id,ChannelId,ScheduleKind,Seed) VALUES(?,1,2,1)")
            .bind(playout)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO PlayoutTemplate(PlayoutId,TemplateId,DateUpdated,\"Index\",DaysOfWeek,DaysOfMonth,MonthsOfYear,LimitToDateRange,StartMonth,StartDay,EndMonth,EndDay)
            VALUES(?,1,'1001',0,'[0,1,2,3,4,5,6]','[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31]','[1,2,3,4,5,6,7,8,9,10,11,12]',0,1,1,12,31)")
            .bind(playout).execute(&pool).await.unwrap();
        run_requested_playout_build(
            &pool,
            &locker,
            PlayoutBuildRequest::new(playout, PlayoutBuildMode::Reset),
            now,
            None,
        )
        .await
        .unwrap();
        let state: (String, Option<i64>) =
            sqlx::query_as("SELECT State,JukeboxCollectionId FROM JukeboxRequest WHERE Id=?")
                .bind(request.id)
                .fetch_one(&pool)
                .await
                .unwrap();
        assert_eq!(state, (expected.into(), None));
        if playout == 2 {
            repos.playout.delete_admin(playout).await.unwrap();
        }
    }
}

#[tokio::test]
async fn jukebox_repeated_decoration_conflicts_preserve_other_claims_and_later_occurrences() {
    use ersatzrs_core::repositories::jukebox::JukeboxRepository;
    use ersatzrs_domain::jukebox::Admission;
    let (pool, now, request) = approved_block_request().await;
    edition(&pool, 1, 0, 20).await;
    common::seed_media_item(&pool, 33, 1).await;
    pool.execute("INSERT INTO MusicVideo(Id,ArtistId) VALUES(33,100);
        INSERT INTO MediaVersion(Id,MusicVideoId,DateAdded,DateUpdated,Duration,Height,Width,VideoScanKind)
          VALUES(33,33,'2000','2000','00:00:30',720,1280,0);
        INSERT INTO MediaFile(MediaVersionId,Path,PathHash) VALUES(33,'intro.mp4','intro');
        INSERT INTO DecoGroup(Id,Name) VALUES(1,'Jukebox');
        INSERT INTO Deco(Id,DecoGroupId,Name,BreakContentMode,WatermarkMode,GraphicsElementsMode,
            DefaultFillerMode,DefaultFillerCollectionType,DefaultFillerTrimToFit,
            DeadAirFallbackMode,DeadAirFallbackCollectionType,UseWatermarkDuringFiller,UseGraphicsElementsDuringFiller)
          VALUES(1,1,'Intro','Override','Inherit','Inherit','Inherit','Collection',0,'Inherit','Collection',0,0);
        INSERT INTO DecoBreakContent(Id,DecoId,Placement,CollectionType,MediaItemId)
          VALUES(1,1,'BlockStart','MusicVideo',33);
        UPDATE Playout SET DecoId=1 WHERE Id=1;
        UPDATE Block SET Minutes=4;
        INSERT INTO Block(Id,BlockGroupId,Name,DateUpdated,Minutes,StopScheduling) VALUES
          (3,1,'other repertoire','1000',3,'BeforeDurationEnd'),(4,1,'late','1000',3,'BeforeDurationEnd');
        INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES(2,'other repertoire',0);
        INSERT INTO BlockItem(Id,[Index],BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide) VALUES
          (3,0,3,'Collection',2,'Chronological',1),(4,0,4,'Collection',1,'Chronological',1);").await.unwrap();
    common::seed_media_item(&pool, 101, 1).await;
    pool.execute("INSERT INTO Artist(Id) VALUES(101);")
        .await
        .unwrap();
    common::seed_media_item(&pool, 55, 1).await;
    pool.execute("INSERT INTO MusicVideo(Id,ArtistId) VALUES(55,101);
       INSERT INTO MediaVersion(Id,MusicVideoId,DateAdded,DateUpdated,Duration,Height,Width,VideoScanKind)
         VALUES(55,55,'2000','2000','00:03:00',720,1280,0);
       INSERT INTO MediaFile(MediaVersionId,Path,PathHash) VALUES(55,'clip.mp4','clip');
       INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES(1,55),(2,55);").await.unwrap();
    let other = super::recorded(
        make_repositories(pool.clone())
            .jukebox
            .submit(&super::submission("other", 55), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    sqlx::query("UPDATE JukeboxRequest SET JukeboxCollectionId=2 WHERE Id=?")
        .bind(other.id)
        .execute(&pool)
        .await
        .unwrap();
    pool.execute("DELETE FROM CollectionItem WHERE CollectionId=1 AND MediaItemId=55")
        .await
        .unwrap();
    let first = now + Duration::minutes(5);
    let second = now + Duration::minutes(45);
    let unrelated = now + Duration::minutes(70);
    let later = now + Duration::minutes(90);
    for (id, when) in [(2, second), (3, unrelated), (4, later)] {
        sqlx::query(
            "INSERT INTO TemplateItem(Id,TemplateId,BlockId,StartTime) VALUES(?,1,?,?)
            ON CONFLICT(Id) DO UPDATE SET StartTime=excluded.StartTime",
        )
        .bind(id)
        .bind(id)
        .bind(when.format("%H:%M:%S").to_string())
        .execute(&pool)
        .await
        .unwrap();
    }
    run_requested_playout_build(
        &pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None,
    )
    .await
    .unwrap();
    let timeline: Vec<(i64, String, Option<i64>)> = sqlx::query_as(
        "SELECT MediaItemId,Start,JukeboxRequestId FROM PlayoutItem WHERE Start>=? AND Start<=? ORDER BY Start",
    ).bind(first.format("%Y-%m-%d %H:%M:%S").to_string())
        .bind(later.format("%Y-%m-%d %H:%M:%S").to_string()).fetch_all(&pool).await.unwrap();
    assert_eq!(timeline.len(), 6, "{timeline:?}");
    let timestamp = |at: DateTime<Utc>| at.format("%Y-%m-%d %H:%M:%S").to_string();
    for (pair, at) in [(0, first), (2, second)] {
        assert_eq!(timeline[pair], (33, timestamp(at), None));
        assert_eq!(timeline[pair + 1].1, timestamp(at + Duration::seconds(30)));
        assert_eq!(timeline[pair + 1].2, None);
    }
    assert_eq!(timeline[4], (55, timestamp(unrelated), Some(other.id)));
    assert_eq!(timeline[5], (11, timestamp(later), Some(request.id)));
}
