use super::{import_channel_package, package, setup};
use ersatzrs_addon_contract::PlaylistEntry;
use ersatzrs_infra::channel_package::programming::{Action, Error, Job};
use sqlx::{Executor as _, SqlitePool};

async fn claim(pool: &SqlitePool) -> Job {
    Job::claim(pool)
        .await
        .unwrap()
        .expect("expected an eligible job")
}

#[tokio::test]
async fn channel_package_claim_survives_restart_and_rejects_stale_checkpoints() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let (bytes, sha) = package("demo.news");
    let id = import_channel_package(&pool, dir.path(), bytes, &sha)
        .await
        .unwrap();
    let (a, b) = tokio::join!(Job::claim(&pool), Job::claim(&pool));
    let mut jobs = [a.unwrap(), b.unwrap()].into_iter().flatten();
    let lease = jobs.next().unwrap();
    assert!(jobs.next().is_none());
    lease.heartbeat().await.unwrap();
    assert!(matches!(lease.action().await.unwrap(), Action::ReadFeed));
    pool.execute(r#"UPDATE "ChannelPackageJob" SET "LeaseUntil"=0"#)
        .await
        .unwrap();
    let fresh = claim(&pool).await;
    assert!(matches!(lease.read_feed().await, Err(Error::Stale)));
    fresh.read_feed().await.unwrap();
    pool.close().await;
    let pool = SqlitePool::connect_with(
        sqlx::sqlite::SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .foreign_keys(true),
    )
    .await
    .unwrap();
    for key in ["morning", "evening"] {
        let job = claim(&pool).await;
        let Action::Resolve(item) = job.action().await.unwrap() else {
            panic!("expected item")
        };
        assert_eq!(item.id, key);
        job.reject(&item, "no-provider").await.unwrap();
    }
    for _ in 0..3 {
        assert!(matches!(
            claim(&pool).await.action().await.unwrap(),
            Action::Done
        ));
    }
    assert!(Job::claim(&pool).await.unwrap().is_none());
    let state: (bool, String, i64) = sqlx::query_as(
        r#"SELECT c."IsEnabled",j."Issue",
        (SELECT COUNT(*) FROM "ChannelPackageProgramme" WHERE "Issue"='no-provider')
        FROM "ChannelPackageJob" j JOIN "Channel" c ON c."Id"=j."ChannelId" WHERE c."Id"=?"#,
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, (false, "no_playable_items".into(), 2));
}

#[tokio::test]
async fn channel_package_owns_new_list_and_preserves_duplicate_slots_and_operator_list() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let (bytes, sha) = package("demo.news");
    import_channel_package(&pool, dir.path(), bytes, &sha)
        .await
        .unwrap();
    let addon = "org.ersatzrs.addon.package-fixture";
    sqlx::query(r#"INSERT INTO "AddonInstallation"
        ("AddonId","Version","Enabled","PackageSha256","ContentSha256","ManifestJson","InstallPath","InstalledAt","UpdatedAt")
        VALUES (?, '1.0.0',1,?,?,?,?,'2026-12-18T00:00:00Z','2026-12-18T00:00:00Z')"#)
        .bind(addon).bind("a".repeat(64)).bind("a".repeat(64))
        .bind(include_str!("../../../../tests/fixtures/channel-package-provider/provider.json"))
        .bind(dir.path().to_string_lossy().as_ref()).execute(&pool).await.unwrap();
    sqlx::query(
        r#"INSERT INTO "AddonMediaList" ("AddonId","SourceUrl","Name","ProviderId")
        VALUES (?,'https://media.example.org/1','News','stream')"#,
    )
    .bind(addon)
    .execute(&pool)
    .await
    .unwrap();
    claim(&pool).await.read_feed().await.unwrap();
    for _ in 0..2 {
        let job = claim(&pool).await;
        let Action::Resolve(item) = job.action().await.unwrap() else {
            panic!("expected item")
        };
        let entry = PlaylistEntry {
            id: "listed".into(),
            provider_id: Some("stream".into()),
            url: "https://media.example.org/1".into(),
            title: "One".into(),
            duration_seconds: Some(30),
            ..Default::default()
        };
        job.record(&item, addon, &entry, false).await.unwrap();
        let resume = claim(&pool).await;
        let Action::Enrich(saved, provider, mut loaded) = resume.action().await.unwrap() else {
            panic!("expected enrichment")
        };
        assert_eq!(saved, item);
        assert_eq!(provider, addon);
        assert_eq!(*loaded, entry);
        loaded.plot = Some("Details".into());
        resume.record(&saved, addon, &loaded, true).await.unwrap();
    }
    for _ in 0..2 {
        assert!(matches!(
            claim(&pool).await.action().await.unwrap(),
            Action::Done
        ));
    }
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT
        (SELECT COUNT(*) FROM "ChannelPackageProgramme"),
        (SELECT COUNT(*) FROM "ChannelPackageList"),
        (SELECT COUNT(*) FROM "AddonMediaListItem"),
        (SELECT COUNT(*) FROM "AddonMediaList" WHERE "ProviderId"='stream' AND "ItemCount"=0)"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(counts, (2, 1, 1, 1));
    // No managed storage in this fixture. A failed projection cannot fall
    // back to the operator list or silently activate an empty channel.
    for _ in 0..3 {
        assert!(matches!(
            claim(&pool).await.action().await.unwrap(),
            Action::Done
        ));
    }
    assert!(Job::claim(&pool).await.unwrap().is_none());
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            r#"SELECT COUNT(*) FROM "ChannelPackageProgramme" WHERE "Issue"='publication'"#
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        2
    );
}
