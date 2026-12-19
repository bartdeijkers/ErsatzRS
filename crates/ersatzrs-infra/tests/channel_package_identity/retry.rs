use super::*;
use ersatzrs_infra::channel_package::{
    lifecycle::{list, replace, retry},
    programming::{Action, Job},
};

async fn claim(pool: &SqlitePool) -> Job {
    Job::claim(pool).await.unwrap().unwrap()
}

async fn revision(pool: &SqlitePool) -> i64 {
    list(pool).await.unwrap()[0].revision
}

async fn reject_next(pool: &SqlitePool, expected: &str, issue: &'static str) {
    let worker = claim(pool).await;
    let Action::Resolve(item) = worker.action().await.unwrap() else {
        panic!("expected provider resolution")
    };
    assert_eq!(item.id, expected);
    worker.reject(&item, issue).await.unwrap();
}

async fn settle(pool: &SqlitePool) {
    for _ in 0..3 {
        assert!(matches!(
            claim(pool).await.action().await.unwrap(),
            Action::Done
        ));
    }
    assert!(Job::claim(pool).await.unwrap().is_none());
}

async fn failed_import(pool: &SqlitePool, root: &Path) -> i64 {
    let (bytes, sha) = package("demo.news");
    let id = import_channel_package(pool, root, bytes, &sha)
        .await
        .unwrap();
    claim(pool).await.read_feed().await.unwrap();
    reject_next(pool, "morning", "no-provider").await;
    reject_next(pool, "evening", "unknown").await;
    settle(pool).await;
    id
}

#[tokio::test]
async fn channel_package_retry_claims_one_source_even_after_restart_and_repeated_failure() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let id = failed_import(&pool, dir.path()).await;
    let rev = revision(&pool).await;
    assert_eq!(retry(&pool, id, rev, 3).await, Err(ImportError::Stale));
    let (a, b) = tokio::join!(retry(&pool, id, rev, 1), retry(&pool, id, rev, 1));
    assert!(matches!(
        (a, b),
        (Ok(()), Err(ImportError::Stale)) | (Err(ImportError::Stale), Ok(()))
    ));
    assert_eq!(
        retry(&pool, id, revision(&pool).await, 0).await,
        Err(ImportError::Stale)
    );
    pool.close().await;
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .foreign_keys(true),
    )
    .await
    .unwrap();
    reject_next(&pool, "evening", "provider-failed").await;
    settle(&pool).await;
    let issues: Vec<String> =
        sqlx::query_scalar("SELECT Issue FROM ChannelPackageProgramme ORDER BY Position")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(issues, ["no-provider", "provider-failed"]);
    assert_eq!(retry(&pool, id, rev, 0).await, Err(ImportError::Stale));
    retry(&pool, id, revision(&pool).await, 1).await.unwrap();
    reject_next(&pool, "evening", "unknown").await;
    settle(&pool).await;
}

#[tokio::test]
async fn channel_package_retry_rejects_replaced_sources_including_legacy_failures() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let id = failed_import(&pool, dir.path()).await;
    let (bytes, digest) = rejected_bundle();
    replace(&pool, id, revision(&pool).await, bytes, &digest)
        .await
        .unwrap();
    claim(&pool).await.read_feed().await.unwrap();
    reject_next(&pool, "morning", "no-provider").await;
    reject_next(&pool, "evening", "unknown").await;
    settle(&pool).await;
    let reason: String = sqlx::query_scalar("SELECT Issue FROM ChannelPackageJob")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(reason, "replacement_no_playable_items");
    let rev = revision(&pool).await;
    assert_eq!(retry(&pool, id, rev, 1).await, Err(ImportError::Stale));
    // Older diagnostics did not distinguish failed replacement and initial
    // import. Even retrying the unchanged first slot must verify both URLs.
    pool.execute("UPDATE ChannelPackageJob SET Issue='no_playable_items'")
        .await
        .unwrap();
    assert_eq!(retry(&pool, id, rev, 0).await, Err(ImportError::Stale));
    assert_eq!(revision(&pool).await, rev);
    assert!(Job::claim(&pool).await.unwrap().is_none());
}

#[tokio::test]
async fn channel_package_retry_preserves_prior_bindings_on_same_provider_publication_failure() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let id = failed_import(&pool, dir.path()).await;
    // Simulate an existing source and a second item waiting for the same
    // provider. The publication failure only belongs to the new source.
    pool.execute("UPDATE ChannelPackageJob SET Phase='ready',Issue=NULL;
                  UPDATE ChannelPackageProgramme SET AddonId='news',ProviderId='one',Issue=NULL
                    WHERE Position=0;
                  INSERT INTO ChannelPackageSource(ChannelId,AddonId,ProviderId)
                    SELECT ChannelId,AddonId,ProviderId FROM ChannelPackageProgramme WHERE Position=0;
                  INSERT INTO ChannelPackageList(ChannelId,AddonId,DraftRevision)
                    SELECT ChannelId,'news',1 FROM ChannelPackage").await.unwrap();
    let rev = revision(&pool).await;
    assert_eq!(retry(&pool, id, rev, 0).await, Err(ImportError::Stale));
    retry(&pool, id, rev, 1).await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM ChannelPackageList")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 0);
    let worker = claim(&pool).await;
    let Action::Resolve(item) = worker.action().await.unwrap() else {
        panic!("expected selected source")
    };
    assert_eq!(item.id, "evening");
    let entry = ersatzrs_addon_contract::PlaylistEntry {
        id: "two".into(),
        ..Default::default()
    };
    worker.record(&item, "news", &entry, true).await.unwrap();
    assert!(matches!(
        claim(&pool).await.action().await.unwrap(),
        Action::Done
    ));
    pool.execute(
        "INSERT INTO ChannelPackageList(ChannelId,AddonId,DraftRevision)
                  SELECT ChannelId,'news',1 FROM ChannelPackage",
    )
    .await
    .unwrap();
    assert!(matches!(
        claim(&pool).await.action().await.unwrap(),
        Action::Done
    ));
    let issues: Vec<Option<String>> =
        sqlx::query_scalar("SELECT Issue FROM ChannelPackageProgramme ORDER BY Position")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(issues, [None, Some("publication".into())]);
}

fn rejected_bundle() -> (Vec<u8>, String) {
    let feed = include_str!("../../../../tests/fixtures/channel-package/feed.ndjson")
        .replace("media.example.org/2", "other.example.org/2");
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [
        (
            "channel.json",
            include_bytes!("../../../../tests/fixtures/channel-package/channel.json").as_slice(),
        ),
        ("logo.png", LOGO),
        ("feed.ndjson", feed.as_bytes()),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let digest = validate_package(&bytes).unwrap().sha256;
    (bytes, digest)
}

#[tokio::test]
async fn channel_package_retry_after_rejected_replacements_restores_only_the_accepted_bundle() {
    use ersatzrs_infra::channel_package::report::read;

    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let id = failed_import(&pool, dir.path()).await;
    // Simulate an activated first item with one unresolved programme. The
    // worker must never resolve the accepted first item again during retry.
    pool.execute(
        r#"UPDATE "ChannelPackageJob" SET "Phase"='ready',"Issue"=NULL;
        UPDATE "ChannelPackageProgramme" SET "AddonId"='news',"ProviderId"='one',
           "Issue"=NULL,"EntryJson"='{"id":"one"}' WHERE "Position"=0;
        INSERT INTO "ChannelPackagePlayout" ("ChannelId","OrderedMedia","Activated")
           SELECT "ChannelId",'[7]',1 FROM "ChannelPackage";"#,
    )
    .await
    .unwrap();
    let original = revision(&pool).await;
    for _ in 0..2 {
        let (bytes, digest) = rejected_bundle();
        replace(&pool, id, revision(&pool).await, bytes, &digest)
            .await
            .unwrap();
        assert!(read(&pool, id, None, 1, true).await.is_err());
        claim(&pool).await.read_feed().await.unwrap();
        reject_next(&pool, "morning", "no-provider").await;
        reject_next(&pool, "evening", "unavailable").await;
        settle(&pool).await;
    }
    pool.close().await;
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(dir.path().join("test.db"))
            .foreign_keys(true),
    )
    .await
    .unwrap();
    let last = read(&pool, id, None, 1, false).await.unwrap();
    assert!(last.has_retained && !last.retained);
    assert_eq!((last.available, last.unavailable, last.unknown), (0, 1, 1));
    assert!(last.items.iter().all(|i| !i.retryable));
    let active = read(&pool, id, None, 1, true).await.unwrap();
    assert!(active.retained);
    assert_eq!(
        (active.available, active.unavailable, active.unknown),
        (1, 0, 1)
    );
    assert!(!active.items[0].retryable && active.items[1].retryable);
    let rev = active.revision;
    assert_eq!(retry(&pool, id, original, 1).await, Err(ImportError::Stale));
    assert_eq!(retry(&pool, id, rev, 0).await, Err(ImportError::Stale));
    // A corrupted neighbour invalidates the restore transaction, including
    // its revision bump and removal of the latest attempt.
    pool.execute(
        r#"UPDATE "ChannelPackageRetainedProgramme" SET "SourceUrl"='bad' WHERE "Position"=0"#,
    )
    .await
    .unwrap();
    assert_eq!(retry(&pool, id, rev, 1).await, Err(ImportError::Stale));
    assert_eq!(revision(&pool).await, rev);
    assert_eq!(
        read(&pool, id, None, 1, false).await.unwrap().unavailable,
        1
    );
    pool.execute(r#"UPDATE "ChannelPackageRetainedProgramme" SET "SourceUrl"='https://media.example.org/1' WHERE "Position"=0"#).await.unwrap();
    retry(&pool, id, rev, 1).await.unwrap();
    assert_eq!(retry(&pool, id, rev, 1).await, Err(ImportError::Stale));
    let Action::Resolve(item) = claim(&pool).await.action().await.unwrap() else {
        panic!("expected retry of the original programme");
    };
    assert_eq!(item.id, "evening");
    assert_eq!(item.url, "https://media.example.org/2");
    let checkpoint: String = sqlx::query_scalar(
        r#"SELECT "EntryJson" FROM "ChannelPackageProgramme" WHERE "Position"=0"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(checkpoint, r#"{"id":"one"}"#);
}
