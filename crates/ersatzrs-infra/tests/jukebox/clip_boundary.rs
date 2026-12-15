use super::{approved_block_request, recorded, submission};
use ersatzrs_core::health::HealthCheckStatus;
use ersatzrs_core::{
    locking::EntityLocker,
    repositories::jukebox::{JukeboxRepository, RequestActor},
    scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
};
use ersatzrs_domain::jukebox::{Admission, Review};
use ersatzrs_infra::{
    jukebox_viewer, maintenance::run_requested_playout_build, repositories::make_repositories,
};
use ersatzrs_time::Duration;
use sqlx::Executor;

#[tokio::test]
async fn accepted_request_wakes_only_its_channel_and_replay_respects_backoff() {
    use ersatzrs_infra::scan_refresh::pending_channel_refreshes;
    let (pool, now, first) = approved_block_request().await;
    assert_eq!(pending_channel_refreshes(&pool, 1).await.unwrap(), vec![1]);
    assert!(pending_channel_refreshes(&pool, 2)
        .await
        .unwrap()
        .is_empty());
    pool.execute("UPDATE ScanPlayoutRefreshIntent SET NextAttempt=datetime('now','+1 hour') WHERE PlayoutId=1")
        .await.unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let replay = recorded(
        repo.submit(&submission("block", 11), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    assert_eq!(replay.id, first.id);
    assert!(pending_channel_refreshes(&pool, 1)
        .await
        .unwrap()
        .is_empty());
}

async fn running_block() -> (
    sqlx::SqlitePool,
    ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) {
    let (pool, now, first) = approved_block_request().await;
    let repo = make_repositories(pool.clone()).jukebox;
    repo.review(1, first.id, RequestActor::Operator, Review::Cancel, now)
        .await
        .unwrap();
    pool.execute("UPDATE Block SET Minutes=60 WHERE Id=2;
        INSERT INTO BlockItem(Id,[Index],BlockId,CollectionType,CollectionId,PlaybackOrder,IncludeInProgramGuide)
        SELECT 2+n,n,2,'Collection',1,'Chronological',1 FROM (SELECT 1 n UNION SELECT 2 UNION SELECT 3 UNION SELECT 4);
        INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document,VideoCooldownMinutes,ArtistCooldownMinutes)
        VALUES(1,'fixture','digest','initial','{}',0,0)").await.unwrap();
    // Put the wall clock inside the running rotation clip for the live health check.
    let now = now - Duration::minutes(14);
    pool.execute("UPDATE TemplateItem SET StartTime=time(StartTime, '-14 minutes')")
        .await
        .unwrap();
    let lock = EntityLocker::new();
    run_requested_playout_build(
        &pool,
        &lock,
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None,
    )
    .await
    .unwrap();
    (pool, now)
}

#[tokio::test]
async fn later_request_uses_open_clip_before_a_cooling_reservation_and_keeps_shared_votes() {
    let (pool, start) = running_block().await;
    let now = start + Duration::minutes(14);
    let lock = EntityLocker::new();
    let repo = make_repositories(pool.clone()).jukebox;
    let refresh = || {
        run_requested_playout_build(
            &pool,
            &lock,
            PlayoutBuildRequest::new(1, PlayoutBuildMode::Refresh),
            now,
            None,
        )
    };
    let at = |minutes| {
        (start + Duration::minutes(minutes))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    };
    pool.execute(
        "INSERT INTO JukeboxItemCooldown(CollectionId,MediaItemId,VideoCooldownMinutes)
        VALUES(1,11,6)",
    )
    .await
    .unwrap();
    sqlx::query(
        "INSERT OR REPLACE INTO JukeboxLastVideoStart(ChannelId,MediaItemId,Start) VALUES(1,11,?)",
    )
    .bind(at(13))
    .execute(&pool)
    .await
    .unwrap();
    let first = recorded(
        repo.submit(&submission("cooling", 11), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    refresh().await.unwrap();
    let queued = || {
        sqlx::query_as::<_, (i64, String, i64, i64)>(
            "SELECT r.Id,r.ScheduledStart,r.PlayoutItemId,r.QueuePosition FROM JukeboxRequest r
            JOIN PlayoutItem p ON p.Id=r.PlayoutItemId AND p.MediaItemId=r.MediaItemId
            AND p.Start=r.ScheduledStart AND p.Finish=r.ScheduledFinish
            WHERE r.State='Queued' ORDER BY r.ScheduledStart,r.Id",
        )
        .fetch_all(&pool)
    };
    let original = queued().await.unwrap();
    assert_eq!(original.len(), 1);
    assert_eq!(original[0].1, at(19));
    let mut vote = submission("same-clip", 11);
    vote.requester_id = "another-listener".into();
    let shared = recorded(
        repo.submit(&vote, Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    // The newly requested clip is longer than the ordinary draw it replaces.
    pool.execute("UPDATE MediaVersion SET Duration='00:04:00' WHERE MusicVideoId=1")
        .await
        .unwrap();
    let second = recorded(
        repo.submit(&submission("ready", 1), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    refresh().await.unwrap();
    let revised = queued().await.unwrap();
    assert_eq!(revised.len(), 3);
    assert_eq!((revised[0].0, &revised[0].1), (second.id, &at(16)));
    assert_eq!((revised[1].0, &revised[1].1), (first.id, &at(20)));
    assert_eq!((revised[2].0, &revised[2].1), (shared.id, &at(20)));
    assert_eq!(revised[1].2, revised[2].2);
    assert_eq!(revised[1].3, original[0].3);
    refresh().await.unwrap();
    assert_eq!(queued().await.unwrap(), revised);
    assert_no_overlaps(&pool).await;
    let events: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM JukeboxEvent WHERE State='Queued'")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(events, 3);
}

#[tokio::test]
async fn refresh_can_promote_a_later_queued_clip_only_before_its_slot_is_protected() {
    for protected in [false, true] {
        let (pool, start) = running_block().await;
        let at = |minutes| {
            (start + Duration::minutes(minutes))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        };
        let lock = EntityLocker::new();
        let repo = make_repositories(pool.clone()).jukebox;
        let now = start + Duration::minutes(14);
        let refresh = |clock| {
            run_requested_playout_build(
                &pool,
                &lock,
                PlayoutBuildRequest::new(1, PlayoutBuildMode::Refresh),
                clock,
                None,
            )
        };
        pool.execute(
            "INSERT INTO JukeboxItemCooldown(CollectionId,MediaItemId,VideoCooldownMinutes)
            VALUES(1,11,6),(1,1,6)",
        )
        .await
        .unwrap();
        for id in [11, 1] {
            sqlx::query("INSERT OR REPLACE INTO JukeboxLastVideoStart(ChannelId,MediaItemId,Start) VALUES(1,?,?)")
                .bind(id).bind(at(13)).execute(&pool).await.unwrap();
            recorded(
                repo.submit(
                    &submission(&format!("queued-{id}"), id),
                    Admission::AutoApprove,
                    now,
                )
                .await
                .unwrap(),
            );
        }
        refresh(now).await.unwrap();
        let schedule = || {
            sqlx::query_as::<_,(i64,String)>(
            "SELECT MediaItemId,ScheduledStart FROM JukeboxRequest WHERE State='Queued' ORDER BY ScheduledStart").fetch_all(&pool)
        };
        let original = schedule().await.unwrap();
        assert_eq!(original, [(11, at(19)), (1, at(22))]);
        pool.execute("UPDATE JukeboxItemCooldown SET VideoCooldownMinutes=0 WHERE MediaItemId=1")
            .await
            .unwrap();
        refresh(if protected {
            start + Duration::minutes(16)
        } else {
            now
        })
        .await
        .unwrap();
        let updated = schedule().await.unwrap();
        if protected {
            assert_eq!(updated, original);
        } else {
            assert_eq!(updated, [(1, at(16)), (11, at(19))]);
        }
        assert_no_overlaps(&pool).await;
    }
}

async fn assert_no_overlaps(pool: &sqlx::SqlitePool) {
    let overlaps: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT Start, LAG(Finish) OVER (ORDER BY Start,Id) AS previous
           FROM PlayoutItem WHERE PlayoutId=1) WHERE previous>Start",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(overlaps, 0);
}

#[tokio::test]
async fn pruned_block_history_recovers_at_the_next_clip_and_missing_boundary_retries() {
    for missing_boundary in [false, true] {
        let (pool, now) = running_block().await;
        let repo = make_repositories(pool.clone()).jukebox;
        let lock = EntityLocker::new();
        let during = now + Duration::minutes(14);
        if !missing_boundary {
            // A rescan changes the collection while the second clip is on air.
            // Keep its end and start the regenerated suffix exactly there.
            pool.execute(
                "UPDATE MediaVersion SET Duration='00:03:10' WHERE MusicVideoId IN (1,11)",
            )
            .await
            .unwrap();
            run_requested_playout_build(
                &pool,
                &lock,
                PlayoutBuildRequest::new(1, PlayoutBuildMode::Continue),
                during,
                None,
            )
            .await
            .unwrap();
            assert_no_overlaps(&pool).await;
        }
        sqlx::query("DELETE FROM PlayoutHistory WHERE PlayoutId=1 AND [When] < ?")
            .bind(
                (now + Duration::minutes(if missing_boundary { 16 } else { 13 }))
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string(),
            )
            .execute(&pool)
            .await
            .unwrap();
        assert_block_health(&pool, missing_boundary).await;
        let mut incoming = submission("during", 11);
        incoming.source_id = jukebox_viewer::VIEWER_SOURCE.into();
        let requested = recorded(
            repo.submit(&incoming, Admission::AutoApprove, during)
                .await
                .unwrap(),
        );
        // A public viewer submission binds the displayed edition to its ledger entry.
        sqlx::query("UPDATE JukeboxRequest SET JukeboxCollectionId=1 WHERE Id=?")
            .bind(requested.id)
            .execute(&pool)
            .await
            .unwrap();
        pool.execute("UPDATE JukeboxEdition SET VideoCooldownMinutes=5 WHERE CollectionId=1;
            INSERT OR REPLACE INTO JukeboxLastVideoStart(ChannelId,MediaItemId,Start) VALUES(1,11,datetime('now'))").await.unwrap();
        let receipt = || jukebox_viewer::receipt(&pool, 1, requested.id, "listener");
        let waiting = receipt().await.unwrap().unwrap();
        assert!(
            waiting.cooldown_left > Duration::minutes(4)
                && !waiting.retrying
                && waiting.scheduled_start.is_none()
        );
        assert!(jukebox_viewer::receipt(&pool, 1, requested.id, "other")
            .await
            .unwrap()
            .is_none());
        pool.execute("UPDATE JukeboxEdition SET VideoCooldownMinutes=0 WHERE CollectionId=1")
            .await
            .unwrap();
        let build = run_requested_playout_build(
            &pool,
            &lock,
            PlayoutBuildRequest::new(1, PlayoutBuildMode::Refresh),
            during,
            None,
        )
        .await;
        let updated = receipt().await.unwrap().unwrap();
        assert_eq!(updated.retrying, missing_boundary);
        assert_eq!(updated.cooldown_left, Duration::zero());
        if missing_boundary {
            assert!(updated.scheduled_start.is_none());
            assert!(build
                .unwrap_err()
                .to_string()
                .contains("missing Block programme history"));
            let row: (String, i64, bool) = sqlx::query_as("SELECT State,SchedulingAttempts,RetryAfter IS NOT NULL FROM JukeboxRequest WHERE Id=?")
                .bind(requested.id).fetch_one(&pool).await.unwrap();
            assert_eq!(row, ("Accepted".into(), 1, true));
        } else {
            assert!(build.unwrap());
            assert_eq!(updated.scheduled_start, Some(now + Duration::minutes(16)));
            let row: (String,String,i64) = sqlx::query_as("SELECT r.State,r.ScheduledStart,i.MediaItemId FROM JukeboxRequest r JOIN PlayoutItem i ON i.JukeboxRequestId=r.Id WHERE r.Id=?")
                .bind(requested.id).fetch_one(&pool).await.unwrap();
            assert_eq!(
                row,
                (
                    "Queued".into(),
                    (now + Duration::minutes(16))
                        .format("%Y-%m-%d %H:%M:%S")
                        .to_string(),
                    11
                )
            );
        }
    }
}

async fn assert_block_health(pool: &sqlx::SqlitePool, missing_boundary: bool) {
    let health = ersatzrs_infra::health::make_health_check_service(
        pool.clone(),
        ersatzrs_ffmpeg::FfmpegRuntimeReport::for_tests(),
        ersatzrs_infra::db::DatabaseSchemaStatus::default(),
    )
    .perform_health_checks()
    .await
    .into_iter()
    .find(|result| result.title == "Block Playout State")
    .unwrap();
    assert_eq!(
        health.status,
        if missing_boundary {
            HealthCheckStatus::Fail
        } else {
            HealthCheckStatus::Pass
        }
    );
}
