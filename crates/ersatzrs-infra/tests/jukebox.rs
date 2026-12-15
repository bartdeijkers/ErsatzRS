mod common;

use ersatzrs_core::repositories::jukebox::{JukeboxRepository, RequestActor, SubmitOutcome};
use ersatzrs_domain::jukebox::{Admission, RequestState, Review, Submission, VideoRequest};
use ersatzrs_infra::{db, repositories::make_repositories};
use ersatzrs_time::Duration;

async fn seed_catalog(pool: &sqlx::SqlitePool) {
    use ersatzrs_core::repositories::jukebox::JukeboxCatalog;
    use sqlx::Executor;
    common::seed_legacy_channel(pool).await;
    common::seed_media_path(pool, 1, 1, 1).await;
    common::seed_media_item(pool, 100, 1).await;
    pool.execute(r#"INSERT INTO "Artist" ("Id") VALUES (100)"#)
        .await
        .unwrap();
    pool.execute(r#"INSERT INTO "Collection" ("Id","Name","UseCustomPlaybackOrder") VALUES (1,'rotation',0)"#).await.unwrap();
    for media in [1, 11] {
        common::seed_media_item(pool, media, 1).await;
        sqlx::query(r#"INSERT INTO "MusicVideo" ("Id","ArtistId") VALUES (?,100)"#)
            .bind(media)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(r#"INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES (1,?)"#)
            .bind(media)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query(r#"INSERT INTO "MediaVersion" ("Id","MusicVideoId","DateAdded","DateUpdated","Duration","Height","Width","VideoScanKind")
                VALUES (?,?,'2026-01-01','2026-01-01','00:03:00',720,1280,0)"#)
            .bind(media).bind(media).execute(pool).await.unwrap();
        sqlx::query(r#"INSERT INTO "MediaFile" ("MediaVersionId","Path","PathHash") VALUES (?,'fixture.mp4',?)"#)
            .bind(media).bind(media.to_string()).execute(pool).await.unwrap();
    }
    make_repositories(pool.clone())
        .jukebox
        .configure_collection(1, Some(1))
        .await
        .unwrap();
}

fn submission(key: &str, media: i64) -> Submission {
    Submission {
        channel_id: 1,
        source_id: "one".into(),
        requester_id: "listener".into(),
        idempotency_key: key.into(),
        media_item_id: media,
    }
}

fn recorded(outcome: SubmitOutcome) -> VideoRequest {
    let SubmitOutcome::Recorded(request) = outcome else {
        panic!("expected recorded request")
    };
    request
}

#[tokio::test]
async fn jukebox_desk_separates_active_requests_from_bounded_recent_results() {
    use ersatzrs_core::repositories::jukebox::RequestQuery;
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    let repo = make_repositories(pool.clone()).jukebox;
    let now = ersatzrs_time::Utc::now();
    for i in 0..11 {
        let at = now - Duration::minutes(11 - i);
        let vote = recorded(
            repo.submit(
                &submission(&format!("v{i}"), if i == 0 { 1 } else { 11 }),
                Admission::Moderate,
                at,
            )
            .await
            .unwrap(),
        );
        if i > 0 {
            repo.review(1, vote.id, RequestActor::Operator, Review::Reject, at)
                .await
                .unwrap();
        }
    }
    let active = repo
        .requests(1, RequestActor::Operator, RequestQuery::ActiveAfter(0), now)
        .await
        .unwrap();
    assert_eq!(active.len(), 1);
    assert_eq!(active[0].state, RequestState::Pending);
    let recent = repo
        .requests(1, RequestActor::Operator, RequestQuery::RecentFinished, now)
        .await
        .unwrap();
    assert_eq!(recent.len(), 8);
    assert!(recent.windows(2).all(|pair| pair[0].id > pair[1].id));
    let later = now + Duration::hours(12);
    assert!(repo
        .requests(
            1,
            RequestActor::Operator,
            RequestQuery::RecentFinished,
            later
        )
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        repo.requests(1, RequestActor::Operator, RequestQuery::After(0), later)
            .await
            .unwrap()
            .len(),
        11
    );
}

#[tokio::test]
async fn jukebox_on_air_requests_queue_on_first_approval() {
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    sqlx::raw_sql(
        r#"UPDATE FFmpegProfile SET TranscodeVideo=1,VideoFormat=1;
           INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt)
           VALUES ('viewer','1',1,'digest','digest','{"capabilities":[{"id":"jukebox.viewer.v1"}]}','fixture','2026-01-01','2026-01-01');
           INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document)
           VALUES(1,'viewer','digest','test','{"entries":[{"media_item_id":1,"code":"003"},{"media_item_id":11,"code":"005"}]}');
           INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval) VALUES(1,1,1);"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let now = common::fixed_time();
    let pending = recorded(
        repo.submit(&submission("manual", 1), Admission::Moderate, now)
            .await
            .unwrap(),
    );
    let announcements = || {
        sqlx::query_as::<_, (i64, i64, String, i64, i64)>(
            "SELECT ChannelId,CollectionId,Code,StartMs,DurationMs FROM JukeboxOnAirRequest ORDER BY StartMs",
        )
        .fetch_all(&pool)
    };
    assert!(announcements().await.unwrap().is_empty());
    let approved = submission("automatic", 11);
    for _ in 0..2 {
        repo.submit(&approved, Admission::AutoApprove, now)
            .await
            .unwrap();
    }
    let rejected = recorded(
        repo.submit(&submission("duplicate", 11), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    assert_eq!(rejected.state, RequestState::Rejected);
    repo.review(
        1,
        pending.id,
        RequestActor::Operator,
        Review::Approve,
        now + Duration::seconds(1),
    )
    .await
    .unwrap();
    let start = now.timestamp_millis();
    assert_eq!(
        announcements().await.unwrap(),
        [
            (1, 1, "005".to_owned(), start, 5000),
            (1, 1, "003".to_owned(), start + 5000, 5000)
        ]
    );
    let later = Submission {
        requester_id: "another viewer".into(),
        ..submission("new vote", 11)
    };
    repo.submit(&later, Admission::AutoApprove, now + Duration::seconds(10))
        .await
        .unwrap();
    assert_eq!(
        announcements().await.unwrap(),
        [(1, 1, "005".to_owned(), start + 10_000, 5000)]
    );
}

#[tokio::test]
async fn jukebox_migration_concurrent_replay_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("jukebox.db").display());
    let pool = db::init(&url).await.unwrap();
    seed_catalog(&pool).await;
    let repo = make_repositories(pool.clone()).jukebox;
    let sub = submission("same", 11);
    let now = common::fixed_time();
    let (a, b) = tokio::join!(
        repo.submit(&sub, Admission::AutoApprove, now),
        repo.submit(&sub, Admission::AutoApprove, now)
    );
    let first = recorded(a.unwrap());
    assert_eq!(first, recorded(b.unwrap()));
    assert_eq!(first.state, RequestState::Accepted);
    assert!(first.queue_position.is_some());
    pool.close().await;
    let pool = db::init(&url).await.unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    assert_eq!(
        first,
        recorded(repo.submit(&sub, Admission::Moderate, now).await.unwrap())
    );
    let changed = Submission {
        media_item_id: 12,
        ..sub.clone()
    };
    assert!(repo
        .submit(&changed, Admission::AutoApprove, now)
        .await
        .is_err());
    let states: Vec<String> =
        sqlx::query_scalar(r#"SELECT "State" FROM "JukeboxEvent" ORDER BY "Id""#)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(states, ["Pending", "Accepted"]);
}

#[tokio::test]
async fn jukebox_duplicate_quota_and_expiry_are_scoped() {
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    let repo = make_repositories(pool).jukebox;
    let now = common::fixed_time();
    let original = submission("first", 1);
    let first = recorded(
        repo.submit(&original, Admission::Moderate, now)
            .await
            .unwrap(),
    );
    let duplicate = Submission {
        idempotency_key: "second-attempt".into(),
        ..original.clone()
    };
    let rejected = recorded(
        repo.submit(&duplicate, Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    assert_eq!(rejected.reason.as_deref(), Some("duplicate_video"));
    assert!(repo
        .review(
            1,
            first.id,
            RequestActor::Source("two"),
            Review::Cancel,
            now
        )
        .await
        .is_err());
    assert!(repo
        .review(
            1,
            first.id,
            RequestActor::Source("one"),
            Review::Approve,
            now
        )
        .await
        .is_err());
    for media in 2..=9 {
        let sub = submission(&media.to_string(), media);
        assert_eq!(
            recorded(repo.submit(&sub, Admission::Moderate, now).await.unwrap()).state,
            RequestState::Rejected
        );
    }
    let next = submission("eleven", 11);
    assert_eq!(
        repo.submit(&next, Admission::AutoApprove, now)
            .await
            .unwrap(),
        SubmitOutcome::RateLimited
    );
    assert_eq!(
        recorded(
            repo.submit(&original, Admission::Moderate, now)
                .await
                .unwrap()
        ),
        first
    );
    let renewed = recorded(
        repo.submit(&next, Admission::AutoApprove, now + Duration::minutes(1))
            .await
            .unwrap(),
    );
    assert_eq!(renewed.state, RequestState::Accepted);
    let later = now + Duration::hours(24);
    assert!(repo
        .review(1, first.id, RequestActor::Operator, Review::Approve, later)
        .await
        .is_err());
    assert_eq!(
        recorded(
            repo.submit(&original, Admission::Moderate, later)
                .await
                .unwrap()
        )
        .state,
        RequestState::Expired
    );
    let replacement = submission("again", 1);
    assert_eq!(
        recorded(
            repo.submit(&replacement, Admission::Moderate, later)
                .await
                .unwrap()
        )
        .state,
        RequestState::Pending
    );
}

#[tokio::test]
async fn jukebox_deleted_media_fails_unclaimed_requests_once_and_preserves_history() {
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    let repo = make_repositories(pool.clone()).jukebox;
    let now = ersatzrs_time::Utc::now();
    for (id, admission) in [(1, Admission::Moderate), (11, Admission::AutoApprove)] {
        let sub = submission(&id.to_string(), id);
        let request = recorded(repo.submit(&sub, admission, now).await.unwrap());
        sqlx::query(r#"DELETE FROM "MusicVideo" WHERE "Id"=?"#)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
        repo.recover(now).await.unwrap();
        let replay = recorded(repo.submit(&sub, admission, now).await.unwrap());
        assert_eq!(replay.id, request.id);
        assert_eq!(replay.state, RequestState::Failed);
        assert_eq!(replay.reason.as_deref(), Some("media_removed"));
        let events = repo.events(1, RequestActor::Operator, 0).await.unwrap();
        assert_eq!(
            events
                .iter()
                .filter(|e| e.request_id == request.id && e.state == RequestState::Failed)
                .count(),
            1
        );
    }
}

#[tokio::test]
async fn jukebox_votes_before_and_during_playback_share_one_confirmation() {
    use ersatzrs_domain::jukebox::PlaybackObservation;
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    sqlx::query("INSERT INTO Playout(Id,ChannelId,ScheduleKind,Seed) VALUES(1,1,1,0)")
        .execute(&pool)
        .await
        .unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let now = ersatzrs_time::Utc::now();
    let vote = |who: &str| Submission {
        requester_id: who.to_owned(),
        ..submission(who, 1)
    };
    let lead = recorded(
        repo.submit(&vote("one"), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    let early = recorded(
        repo.submit(&vote("two"), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    let pending = recorded(
        repo.submit(&vote("pending"), Admission::Moderate, now)
            .await
            .unwrap(),
    );
    let cancelled = recorded(
        repo.submit(&vote("cancelled"), Admission::Moderate, now)
            .await
            .unwrap(),
    );
    repo.review(1, cancelled.id, RequestActor::Operator, Review::Cancel, now)
        .await
        .unwrap();
    let item = sqlx::query("INSERT INTO PlayoutItem(PlayoutId,MediaItemId,Start,Finish,OutPoint,InPoint,GuideGroup,FillerKind,DisableWatermarks,JukeboxRequestId)
       VALUES(1,1,?,?,'00:03:00','00:00:00',1,0,0,?)").bind(now.to_rfc3339()).bind((now+Duration::minutes(3)).to_rfc3339())
       .bind(lead.id).execute(&pool).await.unwrap().last_insert_rowid();
    repo.recover(now).await.unwrap();
    repo.observe(item, PlaybackObservation::Completed, now)
        .await
        .unwrap();
    let state = |id| {
        sqlx::query_scalar::<_, String>("SELECT State FROM JukeboxRequest WHERE Id=?")
            .bind(id)
            .fetch_one(&pool)
    };
    assert_eq!(state(early.id).await.unwrap(), "Queued");
    repo.observe(item, PlaybackObservation::Started, now)
        .await
        .unwrap();
    let late = recorded(
        repo.submit(&vote("late"), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    assert_eq!(late.state, RequestState::Playing);
    for _ in 0..2 {
        repo.observe(
            item,
            PlaybackObservation::Completed,
            now + Duration::minutes(3),
        )
        .await
        .unwrap();
    }
    for id in [lead.id, early.id, late.id, pending.id] {
        assert_eq!(state(id).await.unwrap(), "Played");
        let events: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM JukeboxEvent WHERE RequestId=? AND State='Played'",
        )
        .bind(id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(events, 1);
    }
    assert_eq!(state(cancelled.id).await.unwrap(), "Cancelled");
}

#[tokio::test]
async fn jukebox_pruning_closes_unconfirmed_votes_once_without_losing_live_receipts() {
    use ersatzrs_core::repositories::PlayoutRepository;
    use ersatzrs_core::scheduling::SchedulingResult;
    use ersatzrs_domain::Playout;
    use sqlx::Executor;

    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    pool.execute(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (1,1,2,0)"#,
    )
    .await
    .unwrap();
    let repos = make_repositories(pool.clone());
    let now = ersatzrs_time::Utc::now();
    let past = now - Duration::minutes(10);
    let vote = |who: &str| Submission {
        requester_id: who.to_owned(),
        ..submission(who, 1)
    };
    let lead = recorded(
        repos
            .jukebox
            .submit(&vote("one"), Admission::AutoApprove, past)
            .await
            .unwrap(),
    );
    let other = recorded(
        repos
            .jukebox
            .submit(&vote("two"), Admission::AutoApprove, past)
            .await
            .unwrap(),
    );
    let insert = r#"INSERT INTO "PlayoutItem" ("PlayoutId","MediaItemId","Start","Finish","OutPoint","InPoint","GuideGroup","FillerKind","DisableWatermarks","JukeboxRequestId")
        VALUES (1,1,?,?,'00:03:00','00:00:00',1,0,0,?)"#;
    let item = sqlx::query(insert)
        .bind(past.format("%Y-%m-%d %H:%M:%S").to_string())
        .bind(
            (past + Duration::minutes(3))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
        )
        .bind(lead.id)
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_rowid();
    let playout = Playout {
        id: 1,
        channel_id: 1,
        ..Default::default()
    };
    let states = || {
        sqlx::query_scalar::<_, String>(
            r#"SELECT "State" FROM "JukeboxRequest" WHERE "Id" IN (?,?) ORDER BY "Id""#,
        )
        .bind(lead.id)
        .bind(other.id)
        .fetch_all(&pool)
    };
    let mut result = SchedulingResult {
        remove_before: Some(past - Duration::hours(1)),
        ..Default::default()
    };
    repos
        .playout
        .apply_build_result(&result, &playout, Duration::zero())
        .await
        .unwrap();
    assert_eq!(states().await.unwrap(), ["Queued", "Queued"]);
    result.items_to_remove.push(item);
    for _ in 0..2 {
        repos
            .playout
            .apply_build_result(&result, &playout, Duration::zero())
            .await
            .unwrap();
        assert_eq!(states().await.unwrap(), ["Failed", "Failed"]);
    }
    repos.jukebox.recover(now).await.unwrap();
    let events: Vec<i64> = sqlx::query_scalar(
        r#"SELECT "RequestId" FROM "JukeboxEvent" WHERE "State"='Failed' AND "Reason"='completion_unconfirmed' ORDER BY "RequestId""#
    ).fetch_all(&pool).await.unwrap();
    assert_eq!(events, [lead.id, other.id]);
}

#[tokio::test]
async fn jukebox_materialization_and_playback_events_share_durable_identity() {
    use ersatzrs_domain::jukebox::PlaybackObservation;
    use sqlx::Executor;

    let pool = common::test_db().await;
    seed_catalog(&pool).await;

    pool.execute(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (1,1,1,0)"#,
    )
    .await
    .unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let now = ersatzrs_time::Utc::now();
    let req = recorded(
        repo.submit(&submission("queue", 1), Admission::Moderate, now)
            .await
            .unwrap(),
    );
    let insert = r#"INSERT INTO "PlayoutItem" ("PlayoutId","MediaItemId","Start","Finish","OutPoint","InPoint","GuideGroup","FillerKind","DisableWatermarks","JukeboxRequestId")
        VALUES (1,1,?,?,'00:03:00','00:00:00',1,0,0,?)"#;
    let materialize = || {
        sqlx::query(insert)
            .bind(now.to_rfc3339())
            .bind((now + Duration::minutes(3)).to_rfc3339())
            .bind(req.id)
    };
    assert!(materialize().execute(&pool).await.is_err());
    repo.review(1, req.id, RequestActor::Operator, Review::Approve, now)
        .await
        .unwrap();
    let mut tx = pool.begin().await.unwrap();
    materialize().execute(&mut *tx).await.unwrap();
    tx.rollback().await.unwrap();
    let item = materialize()
        .execute(&pool)
        .await
        .unwrap()
        .last_insert_rowid();
    assert!(materialize().execute(&pool).await.is_err());
    assert!(repo
        .review(1, req.id, RequestActor::Operator, Review::Cancel, now)
        .await
        .is_err());
    repo.observe(item, PlaybackObservation::Completed, now)
        .await
        .unwrap();
    for obs in [
        PlaybackObservation::Started,
        PlaybackObservation::Started,
        PlaybackObservation::Completed,
        PlaybackObservation::CompletionUnconfirmed,
    ] {
        repo.observe(item, obs, now).await.unwrap();
    }
    let events = repo
        .events(1, RequestActor::Source("one"), 0)
        .await
        .unwrap();
    let states: Vec<_> = events.iter().map(|event| event.state).collect();
    assert_eq!(
        states,
        [
            RequestState::Pending,
            RequestState::Accepted,
            RequestState::Queued,
            RequestState::Playing,
            RequestState::Played
        ]
    );
    assert!(repo
        .events(1, RequestActor::Source("two"), 0)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        repo.events(1, RequestActor::Operator, events[3].cursor)
            .await
            .unwrap(),
        events[4..]
    );
}

#[tokio::test]
async fn jukebox_catalog_excludes_missing_media_and_unconfigured_channels() {
    use ersatzrs_core::repositories::jukebox::JukeboxCatalog;
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    let repo = make_repositories(pool.clone()).jukebox;
    let videos = repo.search(1, "", 0).await.unwrap();
    assert_eq!(
        videos
            .iter()
            .map(|video| video.media_item_id)
            .collect::<Vec<_>>(),
        [1, 11]
    );
    assert_eq!(videos[0].duration_ms, 180_000);
    assert_eq!(repo.search(1, "", 1).await.unwrap(), videos[1..]);
    sqlx::query(r#"UPDATE "MediaItem" SET "State"=2 WHERE "Id"=11"#)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(repo.search(1, "", 0).await.unwrap(), videos[..1]);
    let outcome = repo
        .submit(
            &submission("missing", 11),
            Admission::AutoApprove,
            common::fixed_time(),
        )
        .await
        .unwrap();
    assert_eq!(
        recorded(outcome).reason.as_deref(),
        Some("ineligible_media")
    );
    repo.configure_collection(1, None).await.unwrap();
    assert!(repo.search(1, "", 0).await.unwrap().is_empty());
}

#[tokio::test]
async fn jukebox_writer_rechecks_catalog_and_claims_in_playout_transaction() {
    use ersatzrs_core::repositories::{jukebox::JukeboxCatalog, PlayoutRepository};
    use ersatzrs_core::scheduling::SchedulingResult;
    use ersatzrs_domain::{Playout, PlayoutItem};
    use sqlx::Executor;

    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    pool.execute(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (1,1,1,0)"#,
    )
    .await
    .unwrap();
    let repos = make_repositories(pool.clone());
    let now = ersatzrs_time::Utc::now();
    let sub = submission("writer", 1);
    let req = recorded(
        repos
            .jukebox
            .submit(&sub, Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    let start = now + Duration::minutes(2);
    let item = PlayoutItem {
        jukebox_request_id: Some(req.id),
        playout_id: 1,
        media_item_id: 1,
        start,
        finish: start + Duration::minutes(3),
        out_point: Duration::minutes(3),
        ..Default::default()
    };
    let result = SchedulingResult {
        added_items: vec![item],
        ..Default::default()
    };
    let playout = Playout {
        id: 1,
        channel_id: 1,
        ..Default::default()
    };
    repos.jukebox.configure_collection(1, None).await.unwrap();
    assert!(repos
        .playout
        .apply_build_result(&result, &playout, Duration::zero())
        .await
        .is_err());
    repos
        .jukebox
        .configure_collection(1, Some(1))
        .await
        .unwrap();
    // A competing ordinary video from the same artist is inserted after this
    // request's snapshot. Even a result with its claimed row first must roll back.
    let mut stale_rotation = result.clone();
    stale_rotation.added_items.push(PlayoutItem {
        playout_id: 1,
        media_item_id: 11,
        start: start - Duration::minutes(4),
        finish: start - Duration::minutes(1),
        out_point: Duration::minutes(3),
        ..Default::default()
    });
    let error = repos
        .playout
        .apply_build_result(&stale_rotation, &playout, Duration::zero())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("jukebox_cooldown_changed"));
    repos
        .playout
        .apply_build_result(&result, &playout, Duration::zero())
        .await
        .unwrap();
    assert!(repos
        .playout
        .apply_build_result(&result, &playout, Duration::zero())
        .await
        .is_err());
    let ids: Vec<i64> = sqlx::query_scalar(r#"SELECT "JukeboxRequestId" FROM "PlayoutItem""#)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(ids, [req.id]);
    assert_eq!(
        recorded(
            repos
                .jukebox
                .submit(&sub, Admission::AutoApprove, now)
                .await
                .unwrap()
        )
        .state,
        RequestState::Queued
    );
    assert_preserved_claim_recovery(&repos, &playout, req.id, start).await;
}

async fn assert_preserved_claim_recovery(
    repos: &ersatzrs_infra::repositories::Repositories,
    playout: &ersatzrs_domain::Playout,
    request: i64,
    start: ersatzrs_time::DateTime<ersatzrs_time::Utc>,
) {
    use ersatzrs_core::repositories::{jukebox::JukeboxMonitoring, PlayoutRepository};
    use ersatzrs_core::scheduling::SchedulingResult;
    let stale = SchedulingResult {
        clear_items: true,
        ..Default::default()
    };
    assert!(repos
        .playout
        .apply_build_result(&stale, playout, Duration::zero())
        .await
        .is_err());
    repos.jukebox.recover(start).await.unwrap();
    let status = |when| {
        repos.jukebox.requests(
            1,
            RequestActor::Source("one"),
            ersatzrs_core::repositories::jukebox::RequestQuery::ById(request),
            when,
        )
    };
    assert_eq!(status(start).await.unwrap()[0].state, RequestState::Queued);
    let elapsed = start + Duration::minutes(4);
    let stalled = repos.jukebox.metrics(elapsed).await.unwrap();
    assert_eq!(
        (stalled.stalled_claims, stalled.failed_handoffs_last_day),
        (1, 0)
    );
    repos.jukebox.recover(elapsed).await.unwrap();
    repos.jukebox.recover(elapsed).await.unwrap();
    let metrics = repos.jukebox.metrics(elapsed).await.unwrap();
    assert_eq!(
        (metrics.stalled_claims, metrics.failed_handoffs_last_day),
        (0, 1)
    );
    let after = status(elapsed).await.unwrap();
    assert_eq!(after[0].reason.as_deref(), Some("completion_unconfirmed"));
    assert_eq!(after[0].state, RequestState::Failed);
    assert_eq!(
        repos
            .jukebox
            .events(1, RequestActor::Operator, 0)
            .await
            .unwrap()
            .iter()
            .filter(|event| event.state == RequestState::Failed)
            .count(),
        1
    );
}

#[tokio::test]
async fn jukebox_migration_preserves_existing_playout_and_leaves_channel_opted_out() {
    use sqlx::Executor;
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let migrations = sqlx::migrate!("../../migrations");
    sqlx::migrate::Migrator::with_migrations(
        migrations
            .iter()
            .filter(|migration| migration.version < 202_612_011_756)
            .cloned()
            .collect(),
    )
    .run(&pool)
    .await
    .unwrap();
    common::seed_legacy_channel(&pool).await;
    common::seed_media_graph(&pool).await;
    pool.execute(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (1,1,1,0)"#,
    )
    .await
    .unwrap();
    pool.execute(r#"INSERT INTO "PlayoutItem" ("PlayoutId","MediaItemId","Start","Finish","OutPoint","InPoint","GuideGroup","FillerKind","DisableWatermarks")
        VALUES (1,1,'2026-01-01 10:00:00','2026-01-01 10:03:00','00:03:00','00:00:00',1,0,0)"#).await.unwrap();
    migrations.run(&pool).await.unwrap();
    let row: (i64, Option<i64>) =
        sqlx::query_as(r#"SELECT "MediaItemId","JukeboxRequestId" FROM "PlayoutItem""#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(row, (1, None));
    let configured: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "JukeboxChannel""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(configured, 0);
}

async fn approved_block_request() -> (
    sqlx::SqlitePool,
    ersatzrs_time::DateTime<ersatzrs_time::Utc>,
    VideoRequest,
) {
    use sqlx::Executor;
    let pool = common::test_db().await;
    seed_catalog(&pool).await;
    pool.execute(r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES(1,1,2,1);
        INSERT INTO "BlockGroup" ("Id","Name") VALUES (1,'rotation');
        INSERT INTO "Block" ("Id","BlockGroupId","Name","DateUpdated","Minutes","StopScheduling") VALUES
            (1,1,'short','1000',1,'BeforeDurationEnd'),(2,1,'rotation','1001',4,'BeforeDurationEnd');
        INSERT INTO "BlockItem" ("Id","Index","BlockId","CollectionType","CollectionId","PlaybackOrder","IncludeInProgramGuide") VALUES
            (1,0,1,'Collection',1,'Chronological',1),(2,0,2,'Collection',1,'Chronological',1);
        INSERT INTO "TemplateGroup" ("Id","Name") VALUES (1,'requests');
        INSERT INTO "Template" ("Id","TemplateGroupId","Name","DateUpdated") VALUES(1,1,'daily','1001');
        INSERT INTO "PlayoutTemplate" ("PlayoutId","TemplateId","DateUpdated","Index","DaysOfWeek","DaysOfMonth","MonthsOfYear","LimitToDateRange","StartMonth","StartDay","EndMonth","EndDay")
            VALUES (1,1,'1001',0,'[0,1,2,3,4,5,6]','[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31]','[1,2,3,4,5,6,7,8,9,10,11,12]',0,1,1,12,31);"#).await.unwrap();
    let wall = ersatzrs_time::Utc::now();
    let now =
        ersatzrs_time::DateTime::from_timestamp(wall.timestamp().div_euclid(60) * 60, 0).unwrap();
    for (id, minutes) in [(1, 5), (2, 10)] {
        let start = now + Duration::minutes(minutes);
        sqlx::query(r#"INSERT INTO "TemplateItem" ("Id","TemplateId","BlockId","StartTime") VALUES(?,1,?,?)"#)
            .bind(id).bind(id).bind(start.format("%H:%M:%S").to_string()).execute(&pool).await.unwrap();
    }
    let repo = make_repositories(pool.clone()).jukebox;
    let request = recorded(
        repo.submit(&submission("block", 11), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    (pool, now, request)
}

#[tokio::test]
async fn jukebox_block_build_materializes_approved_video_at_first_fitting_boundary() {
    use ersatzrs_core::{
        locking::EntityLocker,
        scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
    };
    use ersatzrs_infra::maintenance::run_requested_playout_build;
    let (pool, now, request) = approved_block_request().await;
    let intents = ersatzrs_infra::scan_refresh::pending_refreshes(&pool)
        .await
        .unwrap();
    assert_eq!(intents.len(), 1);
    assert_eq!(
        intents[0].reason,
        ersatzrs_domain::ScanPlayoutRefreshReason::JukeboxQueueChanged
    );
    let locker = EntityLocker::new();
    assert!(run_requested_playout_build(
        &pool,
        &locker,
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None
    )
    .await
    .unwrap());
    let claims: Vec<(i64, String)> = sqlx::query_as(
        r#"SELECT "MediaItemId","Start" FROM "PlayoutItem" WHERE "JukeboxRequestId"=?"#,
    )
    .bind(request.id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(claims.len(), 1);
    assert_eq!(claims[0].0, 11);
    assert_eq!(
        claims[0].1,
        (now + Duration::minutes(10))
            .format("%Y-%m-%d %H:%M:%S")
            .to_string()
    );
    let linked = || {
        sqlx::query_as::<_, (i64, String, String)>(
            r#"SELECT "Id","Start","Finish" FROM "PlayoutItem" WHERE "JukeboxRequestId"=?"#,
        )
        .bind(request.id)
    };
    let active = linked().fetch_one(&pool).await.unwrap();
    assert!(run_requested_playout_build(
        &pool,
        &locker,
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Refresh),
        now + Duration::minutes(11),
        None
    )
    .await
    .unwrap());
    assert_eq!(linked().fetch_one(&pool).await.unwrap(), active);
}

#[tokio::test]
async fn block_requests_stay_with_their_edition_even_when_collections_share_a_video() {
    use ersatzrs_core::{
        locking::EntityLocker,
        repositories::PlayoutRepository,
        scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
    };
    use ersatzrs_infra::maintenance::run_requested_playout_build;
    use sqlx::Executor;

    let (pool, now, evening) = approved_block_request().await;
    pool.execute(
        r#"INSERT INTO "Collection" ("Id","Name","UseCustomPlaybackOrder") VALUES(2,'evening',0);
        INSERT INTO "CollectionItem" ("CollectionId","MediaItemId") VALUES(2,11);
        UPDATE "Block" SET "Minutes"=4 WHERE "Id"=1;
        UPDATE "BlockItem" SET "CollectionId"=2 WHERE "BlockId"=2;"#,
    )
    .await
    .unwrap();
    common::seed_media_item(&pool, 101, 1).await;
    pool.execute(
        r#"INSERT INTO "Artist" ("Id") VALUES(101);
        UPDATE "MusicVideo" SET "ArtistId"=101 WHERE "Id"=1;"#,
    )
    .await
    .unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let morning = recorded(
        repo.submit(&submission("morning", 1), Admission::AutoApprove, now)
            .await
            .unwrap(),
    );
    for (request, collection) in [(evening.id, 2), (morning.id, 1)] {
        sqlx::query(r#"UPDATE "JukeboxRequest" SET "JukeboxCollectionId"=? WHERE "Id"=?"#)
            .bind(collection)
            .bind(request)
            .execute(&pool)
            .await
            .unwrap();
    }
    // Even stale materialization with the correct shared video cannot claim B's request in block A.
    let wrong_block = ersatzrs_core::scheduling::SchedulingResult {
        added_items: vec![ersatzrs_domain::PlayoutItem {
            playout_id: 1,
            media_item_id: 11,
            start: now + Duration::minutes(5),
            finish: now + Duration::minutes(8),
            collection_key: Some(r#"{"CollectionType":0,"CollectionId":1}"#.into()),
            jukebox_request_id: Some(evening.id),
            ..Default::default()
        }],
        ..Default::default()
    };
    let playout = ersatzrs_domain::Playout {
        id: 1,
        channel_id: 1,
        ..Default::default()
    };
    let rejected = make_repositories(pool.clone())
        .playout
        .apply_build_result(&wrong_block, &playout, Duration::zero())
        .await
        .unwrap_err();
    assert!(rejected
        .to_string()
        .contains("jukebox_boundary_or_media_changed"));
    run_requested_playout_build(
        &pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None,
    )
    .await
    .unwrap();
    let claims: Vec<(i64, i64, i64)> = sqlx::query_as(
        r#"SELECT "JukeboxRequestId", json_extract("CollectionKey",'$.CollectionId'), "MediaItemId"
           FROM "PlayoutItem" WHERE "JukeboxRequestId" IS NOT NULL ORDER BY "Start""#,
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(claims, [(morning.id, 1, 1), (evening.id, 2, 11)]);
}

#[tokio::test]
async fn jukebox_publication_failure_retries_only_the_attempted_request() {
    use ersatzrs_core::{
        locking::EntityLocker,
        scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
    };
    use ersatzrs_infra::maintenance::run_requested_playout_build;
    use sqlx::Executor;

    let (pool, now, request) = approved_block_request().await;
    pool.execute(r#"CREATE TRIGGER reject_test_claim BEFORE INSERT ON "PlayoutItem"
        WHEN NEW."JukeboxRequestId" IS NOT NULL BEGIN SELECT RAISE(ABORT,'test publication failure'); END"#)
        .await.unwrap();
    let repo = make_repositories(pool.clone()).jukebox;
    let pending = recorded(
        repo.submit(&submission("moderated", 1), Admission::Moderate, now)
            .await
            .unwrap(),
    );
    let locker = EntityLocker::new();
    let build = || {
        run_requested_playout_build(
            &pool,
            &locker,
            PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
            now,
            None,
        )
    };
    let status = |id| {
        sqlx::query_as::<_, (i64, String, Option<String>)>(
            r#"SELECT "SchedulingAttempts","State","Reason" FROM "JukeboxRequest" WHERE "Id"=?"#,
        )
        .bind(id)
        .fetch_one(&pool)
    };
    assert!(build().await.is_err());
    assert_eq!(
        status(request.id).await.unwrap(),
        (1, "Accepted".into(), None)
    );
    assert!(ersatzrs_infra::scan_refresh::pending_refreshes(&pool)
        .await
        .unwrap()
        .is_empty());
    // Advance the stored deadline inside this isolated fixture for each retry.
    for _ in 1..5 {
        pool.execute(r#"UPDATE "JukeboxRequest" SET "RetryAfter"='2000-01-01 00:00:00' WHERE "State"='Accepted'"#).await.unwrap();
        assert!(build().await.is_err());
    }
    assert_eq!(
        status(request.id).await.unwrap(),
        (
            5,
            "Failed".into(),
            Some("scheduling_retries_exhausted".into())
        )
    );
    assert_eq!(
        status(pending.id).await.unwrap(),
        (0, "Pending".into(), None)
    );
    let events = repo.events(1, RequestActor::Operator, 0).await.unwrap();
    assert!(events.iter().all(|e| e.state != RequestState::Queued));
    assert_eq!(
        events
            .iter()
            .filter(|e| e.state == RequestState::Failed)
            .count(),
        1
    );
}

#[tokio::test]
async fn jukebox_backoff_allows_normal_rotation_without_claiming_early() {
    use ersatzrs_core::{
        locking::EntityLocker,
        scheduling::{PlayoutBuildMode, PlayoutBuildRequest},
    };
    let (pool, now, request) = approved_block_request().await;
    sqlx::query(r#"UPDATE "JukeboxRequest" SET "RetryAfter"=? WHERE "Id"=?"#)
        .bind(
            (now + Duration::minutes(1))
                .format("%Y-%m-%d %H:%M:%S")
                .to_string(),
        )
        .bind(request.id)
        .execute(&pool)
        .await
        .unwrap();
    let built = ersatzrs_infra::maintenance::run_requested_playout_build(
        &pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(1, PlayoutBuildMode::Reset),
        now,
        None,
    )
    .await
    .unwrap();
    assert!(built);
    let (ordinary, claimed): (i64, i64) =
        sqlx::query_as(r#"SELECT COUNT(*),COUNT("JukeboxRequestId") FROM "PlayoutItem""#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(ordinary > 0);
    assert_eq!(claimed, 0);
}

#[tokio::test]
async fn jukebox_monitoring_reports_queue_age_access_and_unavailable_media() {
    use ersatzrs_core::repositories::jukebox::{
        JukeboxAccess, JukeboxCatalog, JukeboxMonitoring, SourceRights,
    };
    let pool = common::test_db().await;
    let repo = make_repositories(pool.clone()).jukebox;
    let now = common::fixed_time();
    assert_eq!(repo.metrics(now).await.unwrap().configured_channels, 0);
    seed_catalog(&pool).await;
    repo.issue("one").await.unwrap();
    repo.grant("one", 1, Some(SourceRights::default()))
        .await
        .unwrap();
    repo.submit(&submission("waiting", 11), Admission::Moderate, now)
        .await
        .unwrap();
    let later = now + Duration::seconds(70);
    let active = repo.metrics(later).await.unwrap();
    assert_eq!((active.queue_depth, active.oldest_wait_seconds), (1, 70));
    assert_eq!(active.transitions.get("Pending"), Some(&1));
    assert_eq!(
        (
            active.invalid_grants,
            active.unavailable_media,
            active.stalled_claims
        ),
        (0, 0, 0)
    );
    repo.configure_collection(1, None).await.unwrap();
    let disabled = repo.metrics(later).await.unwrap();
    assert_eq!(
        (disabled.invalid_grants, disabled.unavailable_media),
        (1, 1)
    );
    let expired = repo.metrics(now + Duration::days(2)).await.unwrap();
    assert_eq!(
        (
            expired.queue_depth,
            expired.oldest_wait_seconds,
            expired.unavailable_media
        ),
        (0, 0, 0)
    );
}

#[path = "jukebox/artist_membership.rs"]
mod artist_membership;
#[path = "jukebox/clip_boundary.rs"]
mod clip_boundary;
#[path = "jukebox/cooldowns.rs"]
mod cooldowns;

#[tokio::test]
async fn jukebox_install_preserves_edits_and_reseeds_only_missing_graphics() {
    let pool = common::test_db().await;
    let manifest = serde_json::json!({
        "capabilities":[{"id":"jukebox.viewer.v1"}],
        "jukebox_graphics":{
            "ticker":{"name":"Jukebox ticker","template":"package crawl"},
            "request":{"name":"Jukebox request","template":"package alert"},
            "qr":{"name":"Jukebox QR","template":"package QR"}
        }
    });
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES ('viewer','1',1,'digest','digest',?,'fixture','2026-01-01','2026-01-01')")
        .bind(manifest.to_string()).execute(&pool).await.unwrap();
    let elements = || {
        sqlx::query_as::<_, (i64, String, String)>(
            "SELECT Id,Name,Config->>'$.template' FROM GraphicsElement ORDER BY Id",
        )
        .fetch_all(&pool)
    };
    let initial = elements().await.unwrap();
    assert_eq!(initial.len(), 3);
    assert_eq!(initial[0].2, "package crawl");
    let qr = initial.iter().find(|r| r.1 == "Jukebox QR").unwrap().0;
    sqlx::query("UPDATE GraphicsElement SET Name='Request link',Config=json_set(Config,'$.template','operator QR') WHERE Id=?").bind(qr).execute(&pool).await.unwrap();
    sqlx::query("DELETE FROM GraphicsElement WHERE Name='Jukebox request'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query("UPDATE AddonInstallation SET ManifestJson=ManifestJson WHERE AddonId='viewer'")
        .execute(&pool)
        .await
        .unwrap();
    let updated = elements().await.unwrap();
    assert_eq!(updated.len(), 3);
    assert!(updated.contains(&(qr, "Request link".into(), "operator QR".into())));
    assert!(updated.iter().any(|r| r.2 == "package alert"));
}
