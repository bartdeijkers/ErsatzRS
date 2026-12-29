//! Maintenance reporting is bounded/redacted and does not certify live output.
use super::*;
use crate::health::TeletextGuideRefreshHealthCheck;
use ersatzrs_core::health::{HealthCheck as _, HealthCheckStatus};

fn assert_review_job(review: &ersatzrs_core::health::HealthCheckResult) {
    assert_eq!(review.guide_jobs.len(), 1);
    let job = &review.guide_jobs[0];
    assert_eq!(job.number, "17.02");
    assert_eq!(
        job.failure,
        Some(ersatzrs_core::repositories::TeletextGuideRefreshFailure::NeedsReview)
    );
    assert!(job.next_at.is_none());
}

#[tokio::test]
async fn guide_maintenance_health_separates_review_from_serving_caps_and_bounds_redacted_state() {
    let fixture = Fixture::new().await;
    let repo = SqliteTeletextGenerationRepository(fixture.repo.0.clone());
    sqlx::query(r#"UPDATE "Channel" SET "TeletextEnabled"=1 WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let health = TeletextGuideRefreshHealthCheck::new(repo.0.clone());
    assert_eq!(
        health.check().await.unwrap().status,
        HealthCheckStatus::Info
    );
    sqlx::query(r#"INSERT OR REPLACE INTO "ConfigElement" ("Key","Value") VALUES ('teletext.output.policy','{"version":4}')"#)
        .execute(&repo.0).await.unwrap();
    assert!(health
        .check()
        .await
        .unwrap()
        .message
        .contains("No registered"));
    check_legacy_base_authorization().await;
    let save = base_save(&fixture).await;
    accepted(repo.accept_guide(&save, &check(), MAXIMUM).await.unwrap());
    let at = save.qualification.source.captured_at;
    let result = health.check_at(at).await.unwrap();
    assert_eq!(result.status, HealthCheckStatus::Pass);
    assert!(result.message.contains("fresh=1"));
    assert!(!result.message.contains("Check guides on channels"));
    sqlx::query(r#"UPDATE "Channel" SET "TeletextEnabled"=0 WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    assert_eq!(
        health.check_at(at).await.unwrap().status,
        HealthCheckStatus::Info
    );
    sqlx::query(r#"UPDATE "Channel" SET "TeletextEnabled"=1 WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let port = repo.guide_refresh().unwrap();
    let seed = base_current(port).await.seed;
    sqlx::query(r#"UPDATE "TeletextGuideRefreshCurrent" SET "Failure"=3 WHERE "SeedId"=?"#)
        .bind(seed.id)
        .execute(&repo.0)
        .await
        .unwrap();
    sqlx::query(r#"UPDATE "Channel" SET "Number"='private' WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let redacted = health.check_at(at).await.unwrap();
    assert!(!redacted.message.contains("private"));
    assert!(!redacted.message.contains("Check guides on channels"));
    sqlx::query(r#"UPDATE "Channel" SET "Number"='17.02' WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let review = health.check_at(at).await.unwrap();
    assert!(review.message.contains("Check guides on channels: 17.02."));
    assert_review_job(&review);
    assert!(redacted.guide_jobs.is_empty());
    assert_eq!(review.status, HealthCheckStatus::Warning);
    assert!(review.message.contains("fresh=1") && review.message.contains("needs-review=1"));
    let loss = at + ElapsedDuration::seconds(1);
    assert_eq!(port.changed(seed.id, loss).await.unwrap(), M::Accepted(()));
    let stale = health.check_at(loss).await.unwrap();
    assert!(stale.message.contains("stale=1") && stale.message.contains("needs-review=1"));
    let reopened = TeletextGuideRefreshHealthCheck::new(
        open(&fixture.root.path().join("requests.sqlite")).await,
    );
    assert_eq!(reopened.check_at(loss).await.unwrap(), stale);
    let expiry = base_current(port).await.available_until();
    assert!(health
        .check_at(expiry)
        .await
        .unwrap()
        .message
        .contains("unavailable=1"));
    assert_eq!(port.revoke(seed.id, loss).await.unwrap(), M::Accepted(()));
    assert!(health
        .check_at(loss)
        .await
        .unwrap()
        .message
        .contains("revoked=1"));
    sqlx::query(r#"UPDATE "TeletextGuideRefreshCurrent" SET "LastSuccessAt"='private-invalid-clock' WHERE "SeedId"=?"#)
        .bind(seed.id).execute(&repo.0).await.unwrap();
    let invalid = health.check_at(at).await.unwrap();
    assert_eq!(invalid.status, HealthCheckStatus::Warning);
    assert!(invalid.message.contains("invalid metadata=1"));
    assert!(!invalid.message.contains("private-invalid-clock"));
    add_bounded_health_origins(&repo, seed.id, at).await;
    let bounded = health.check_at(at).await.unwrap();
    assert_eq!(bounded.status, HealthCheckStatus::Warning);
    assert!(bounded.message.contains("incomplete=true"));
    assert!(!bounded.message.contains("private"));
}

#[tokio::test]
async fn guide_read_limit_migration_preserves_review_and_recovers_on_recheck() {
    use ersatzrs_core::repositories::{GuideReadCounter, GuideReadLimit};

    let (fixture, repo, _) = seeded().await;
    sqlx::query(r#"UPDATE "Channel" SET "TeletextEnabled"=1,"Number"='17.02' WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    sqlx::query(r#"INSERT OR REPLACE INTO "ConfigElement" ("Key","Value") VALUES ('teletext.output.policy','{"version":4}')"#)
        .execute(&repo.0).await.unwrap();
    let port = repo.guide_refresh().unwrap();
    let current = base_current(port).await;
    let id = current.seed.id;
    let now = current.next_due_at;
    let before = unchanged_manual(&repo).await;
    let claim = claim_at(port, id, now).await;
    let limit = TeletextGuideRefreshFailure::ReadLimit(GuideReadLimit {
        counter: GuideReadCounter::Records,
        attempted: 27,
        maximum: 26,
    });
    let retry = now + ElapsedDuration::minutes(1);
    assert_eq!(
        port.fail(&claim, now, retry, limit).await.unwrap(),
        M::Accepted(())
    );
    assert_ne!(
        port.fail(&claim, now, retry, TeletextGuideRefreshFailure::NeedsReview)
            .await
            .unwrap(),
        M::Accepted(())
    );
    assert!(port.due_key(retry, 0).await.unwrap().is_none());

    let reopened = SqliteTeletextGenerationRepository(
        open(&fixture.root.path().join("requests.sqlite")).await,
    );
    let health = TeletextGuideRefreshHealthCheck::new(reopened.0.clone());
    let result = health.check_at(now).await.unwrap();
    assert_eq!(result.status, HealthCheckStatus::Warning);
    assert_eq!(result.guide_jobs[0].failure, Some(limit));
    assert!(result.guide_jobs[0].next_at.is_none());
    let port = reopened.guide_refresh().unwrap();
    let review = base_current(port).await;
    assert_eq!(
        review.failure,
        Some(TeletextGuideRefreshFailure::NeedsReview)
    );

    sqlx::query(r#"UPDATE "TeletextGuideRefreshCurrent" SET "ReadLimit"='{"counter":"private","attempted":27,"maximum":26}' WHERE "SeedId"=?"#)
        .bind(id).execute(&repo.0).await.unwrap();
    let invalid = health.check_at(now).await.unwrap();
    assert_review_job(&invalid);
    assert!(invalid.message.contains("invalid metadata=1"));
    assert!(!format!("{invalid:?}").contains("private"));

    assert!(port
        .recheck(1, id, review.revision, now, MAXIMUM)
        .await
        .unwrap());
    let pending = base_current(port).await;
    assert_eq!(pending.available_until(), review.available_until());
    assert_eq!(pending.first_failure_at, review.first_failure_at);
    let detail: Option<String> = sqlx::query_scalar(
        r#"SELECT "ReadLimit" FROM "TeletextGuideRefreshCurrent" WHERE "SeedId"=?"#,
    )
    .bind(id)
    .fetch_one(&repo.0)
    .await
    .unwrap();
    assert!(detail.is_none());

    for _ in 0..2 {
        let at = base_current(port).await.next_due_at;
        assert_eq!(port.due_key(at, 0).await.unwrap().unwrap().0, id);
        let claim = claim_at(port, id, at).await;
        let candidate = candidate_at(&fixture, at).await;
        assert!(matches!(
            port.complete(&claim, &candidate, at, &check(), MAXIMUM)
                .await
                .unwrap(),
            M::Accepted(_)
        ));
        assert_eq!(base_current(port).await.failure, None);
        assert_eq!(
            health.check_at(at).await.unwrap().status,
            HealthCheckStatus::Pass
        );
    }
    assert_eq!(unchanged_manual(&repo).await, before);
}

async fn add_bounded_health_origins(
    repo: &SqliteTeletextGenerationRepository,
    seed_id: i64,
    at: ersatzrs_time::DateTime<Utc>,
) {
    // Schema-valid synthetic maintenance rows prove bounded reporting only;
    // they are not native qualification, runtime adoption or stream authority.
    sqlx::query(
        r#"WITH RECURSIVE n(i) AS (SELECT 1001 UNION ALL SELECT i+1 FROM n WHERE i<1256)
        INSERT INTO "TeletextPublicationRequest" ("Id","ChannelId","DesignId","Revision","Digest")
        SELECT n.i,n.i,r."DesignId",r."Revision",r."Digest" FROM n
        JOIN "TeletextGuideRefreshSeed" s ON s."Id"=?
        JOIN "TeletextAcceptedGeneration" g ON g."Id"=s."GenerationId"
        JOIN "TeletextPublicationRequest" r ON r."Id"=g."RequestId""#,
    )
    .bind(seed_id)
    .execute(&repo.0)
    .await
    .unwrap();
    sqlx::query(r#"INSERT INTO "TeletextAcceptedGeneration" ("Id","ChannelId","RequestId","ArtifactVersion","ArtifactDigest")
        SELECT r."Id",r."ChannelId",r."Id",5,g."ArtifactDigest" FROM "TeletextPublicationRequest" r
        JOIN "TeletextGuideRefreshSeed" s ON s."Id"=? JOIN "TeletextAcceptedGeneration" g ON g."Id"=s."GenerationId"
        WHERE r."Id" BETWEEN 1001 AND 1256"#).bind(seed_id).execute(&repo.0).await.unwrap();
    sqlx::query(r#"INSERT INTO "TeletextGuideRefreshSeed" ("ChannelId","Role","GenerationId","ExpectedDesignHead","Source","ValidUntil")
        SELECT g."ChannelId",1,g."Id",s."ExpectedDesignHead",s."Source",s."ValidUntil"
        FROM "TeletextAcceptedGeneration" g JOIN "TeletextGuideRefreshSeed" s ON s."Id"=?
        WHERE g."Id" BETWEEN 1001 AND 1256"#).bind(seed_id).execute(&repo.0).await.unwrap();
    sqlx::query(r#"INSERT INTO "TeletextGuideRefreshCurrent" ("ChannelId","Role","SeedId","Revision","NextDueAt","LastSuccessAt")
        SELECT "ChannelId",1,"Id",1,?,? FROM "TeletextGuideRefreshSeed" WHERE "GenerationId" BETWEEN 1001 AND 1256"#)
        .bind((at+ElapsedDuration::minutes(5)).to_rfc3339()).bind(at.to_rfc3339()).execute(&repo.0).await.unwrap();
}

async fn check_legacy_base_authorization() {
    let fixture = Fixture::new().await;
    let repo = SqliteTeletextGenerationRepository(fixture.repo.0.clone());
    sqlx::query(r#"UPDATE "Channel" SET "TeletextEnabled"=1 WHERE "Id"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let save = base_save(&fixture).await;
    // Replay the old accepted/pointer SQL path, not new acceptance followed by
    // deleting its seed. No native/runtime or client qualification is inferred.
    legacy_pointer(&repo, &save.original.request, 5).await;
    sqlx::query(r#"INSERT OR REPLACE INTO "ConfigElement" ("Key","Value") VALUES ('teletext.output.policy','{"version":4}')"#)
        .execute(&repo.0).await.unwrap();
    let health = TeletextGuideRefreshHealthCheck::new(repo.0.clone());
    let at = save.qualification.source.captured_at;
    let warning = health.check_at(at).await.unwrap();
    assert_eq!(warning.status, HealthCheckStatus::Warning);
    assert!(warning
        .message
        .contains("Missing Base guide refresh authorization: 1."));
    assert!(warning.message.contains("publish explicitly"));
    assert!(warning
        .message
        .contains("ordinary audio/video playback remains available"));
    for table_count in [
        r#"SELECT COUNT(*) FROM "TeletextGuideRefreshSeed""#,
        r#"SELECT COUNT(*) FROM "TeletextGuideRefreshCurrent""#,
    ] {
        assert_eq!(
            sqlx::query_scalar::<_, i64>(table_count)
                .fetch_one(&repo.0)
                .await
                .unwrap(),
            0
        );
    }
    sqlx::query(r#"UPDATE "ChannelTeletextBinding" SET "Enabled"=0 WHERE "ChannelId"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    assert_eq!(
        health.check_at(at).await.unwrap().status,
        HealthCheckStatus::Info
    );
    sqlx::query(r#"UPDATE "ChannelTeletextBinding" SET "Enabled"=1 WHERE "ChannelId"=1"#)
        .execute(&repo.0)
        .await
        .unwrap();
    let static_revision = SqliteTeletextDesignRepository(repo.0.clone())
        .revision(fixture.design_id, 1, MAXIMUM)
        .await
        .unwrap()
        .unwrap();
    // Legacy role classification only: frozen1..4 must not acquire a new guide
    // authorization requirement. Scope/client/native acceptance is unchanged.
    for version in 1_u16..=4 {
        let request = ersatzrs_domain::TeletextPublicationRequest {
            id: 2000 + i64::from(version),
            channel_id: 1,
            design_id: fixture.design_id,
            revision: 1,
            digest: static_revision.digest.clone(),
        };
        sqlx::query(r#"INSERT INTO "TeletextPublicationRequest" ("Id","ChannelId","DesignId","Revision","Digest") VALUES (?,?,?,?,?)"#)
            .bind(request.id).bind(request.channel_id).bind(request.design_id).bind(request.revision).bind(&request.digest)
            .execute(&repo.0).await.unwrap();
        legacy_pointer(&repo, &request, version).await;
        let result = health.check_at(at).await.unwrap();
        assert_eq!(result.status, HealthCheckStatus::Info);
        assert!(!result
            .message
            .contains("Missing Base guide refresh authorization"));
    }
}

async fn legacy_pointer(
    repo: &SqliteTeletextGenerationRepository,
    request: &ersatzrs_domain::TeletextPublicationRequest,
    version: u16,
) {
    let inserted = sqlx::query(r#"INSERT INTO "TeletextAcceptedGeneration" ("ChannelId","RequestId","ArtifactVersion","ArtifactDigest") VALUES (?,?,?,?)"#)
        .bind(request.channel_id).bind(request.id).bind(i64::from(version)).bind("a".repeat(64))
        .execute(&repo.0).await.unwrap();
    let sql = if matches!(version, 1 | 3 | 5) {
        r#"INSERT INTO "TeletextAcceptedGenerationCurrent" ("ChannelId","GenerationId") VALUES (?,?) ON CONFLICT("ChannelId") DO UPDATE SET "GenerationId"=excluded."GenerationId""#
    } else {
        r#"INSERT INTO "TeletextEffectiveAcceptedGenerationCurrent" ("ChannelId","GenerationId") VALUES (?,?) ON CONFLICT("ChannelId") DO UPDATE SET "GenerationId"=excluded."GenerationId""#
    };
    sqlx::query(sql)
        .bind(request.channel_id)
        .bind(inserted.last_insert_rowid())
        .execute(&repo.0)
        .await
        .unwrap();
}

#[tokio::test]
async fn refresh_due_rotation_survives_deferred_oldest_and_failed_claim_across_restart() {
    let (fixture, repo, save) = seeded().await;
    let port = repo.guide_refresh().unwrap();
    let first = base_current(port).await;
    let at = save.qualification.source.captured_at;
    add_bounded_health_origins(&repo, first.seed.id, at).await;
    let now = at + ElapsedDuration::minutes(5);
    let (oldest, revision) = port.due_key(now, 0).await.unwrap().unwrap();
    assert_eq!(oldest, first.seed.id);
    // Reproduce the old LIMIT 1 starvation before changing any due time.
    for _ in 0..2 {
        assert_eq!(port.due(now, 1).await.unwrap()[0].id, oldest);
    }
    let (second, rev) = port.due_key(now, oldest).await.unwrap().unwrap();
    assert_ne!(second, oldest);
    port.defer(oldest, revision, now, false).await.unwrap();
    port.defer(second, rev, now, true).await.unwrap();
    assert_eq!(base_current(port).await.first_failure_at, None);
    let reopened = SqliteTeletextGenerationRepository(
        open(&fixture.root.path().join("requests.sqlite")).await,
    );
    let port = reopened.guide_refresh().unwrap();
    let next = port.due_key(now, 0).await.unwrap().unwrap();
    assert!(next.0 > second);
    let mut cursor = second;
    let mut count = 0;
    while let Some((id, _)) = port.due_key(now, cursor).await.unwrap() {
        assert!(id > cursor);
        count += 1;
        cursor = id;
    }
    assert_eq!(count, 255);
    let retry = now + ElapsedDuration::minutes(1);
    assert_eq!(port.due_key(retry, 0).await.unwrap().unwrap().0, oldest);
    assert_eq!(
        port.due_key(retry, oldest).await.unwrap().unwrap().0,
        second
    );
}
