use super::*;
use ersatzrs_infra::channel_package::{
    lifecycle::{list, manage, replace, Action},
    programming::{Error, Job},
};

async fn reopen(root: &Path) -> SqlitePool {
    SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(root.join("test.db"))
            .foreign_keys(true),
    )
    .await
    .unwrap()
}

async fn claim(pool: &SqlitePool) -> Job {
    Job::claim(pool).await.unwrap().unwrap()
}

#[tokio::test]
async fn channel_package_replacement_is_bound_to_review_and_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let (bytes, sha) = package("demo.news");
    let id = import_channel_package(&pool, dir.path(), bytes.clone(), &sha)
        .await
        .unwrap();
    claim(&pool).await.fail("interrupted").await.unwrap();
    let rev = list(&pool).await.unwrap()[0].revision;
    assert!(matches!(
        manage(&pool, id, rev, Action::Refresh).await,
        Err(ImportError::Stale)
    ));
    assert!(matches!(
        replace(&pool, id, rev, bytes, &sha).await,
        Err(ImportError::AlreadyImported)
    ));
    let (wrong, wrong_digest) = package("other.news");
    assert!(matches!(
        replace(&pool, id, rev, wrong, &wrong_digest).await,
        Err(ImportError::Stale)
    ));

    let (new, digest) = archive_with_feed(r#"{"file":"feed.ndjson"}"#, true);
    assert!(matches!(
        replace(&pool, id, rev, new.clone(), &sha).await,
        Err(ImportError::Stale)
    ));
    set_unverified_sources_enabled(&pool, false).await.unwrap();
    assert!(matches!(
        replace(&pool, id, rev, new.clone(), &digest).await,
        Err(ImportError::UnknownSourcesDisabled)
    ));
    set_unverified_sources_enabled(&pool, true).await.unwrap();
    let (first, second) = tokio::join!(
        replace(&pool, id, rev, new.clone(), &digest),
        replace(&pool, id, rev, new, &digest)
    );
    assert!(matches!(
        (first, second),
        (Ok(_), Err(ImportError::Stale)) | (Err(ImportError::Stale), Ok(_))
    ));
    assert!(matches!(
        manage(&pool, id, rev, Action::Detach).await,
        Err(ImportError::Stale)
    ));
    pool.close().await;

    let pool = reopen(dir.path()).await;
    let staged = list(&pool).await.unwrap().remove(0);
    assert!(staged.busy);
    assert_eq!(staged.sha256, sha);
    claim(&pool).await.read_feed().await.unwrap();
    let items: Vec<String> = sqlx::query_scalar("SELECT ItemId FROM ChannelPackageProgramme")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(items, ["next"]);
    claim(&pool).await.fail("interrupted").await.unwrap();
    let prior = list(&pool).await.unwrap().remove(0);
    assert!(!prior.busy && !prior.remote && !prior.scheduled);
    assert_eq!(prior.sha256, sha);
    let cleared: bool = sqlx::query_scalar("SELECT PendingArchive IS NULL AND PendingSha256 IS NULL AND PendingRemote IS NULL FROM ChannelPackage").fetch_one(&pool).await.unwrap();
    assert!(cleared);
}

fn archive_with_feed(feed: &str, bundled: bool) -> (Vec<u8>, String) {
    let manifest = format!(
        r#"{{"version":1,"id":"demo.news","name":"Next","logo":"logo.png","feed":{feed}}}"#
    );
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [("channel.json", manifest.as_bytes()), ("logo.png", LOGO)] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    if bundled {
        zip.start_file("feed.ndjson", SimpleFileOptions::default())
            .unwrap();
        zip.write_all(br#"{"id":"next","url":"https://example.org/next"}"#)
            .unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let digest = validate_package(&bytes).unwrap().sha256;
    (bytes, digest)
}

#[tokio::test]
async fn channel_package_daily_refresh_is_opt_in_single_claim_and_fenced_by_detach() {
    let dir = tempfile::tempdir().unwrap();
    let pool = setup(dir.path()).await;
    let (bytes, sha) =
        archive_with_feed(r#"{"url":"https://example.org/programmes.ndjson"}"#, false);
    let id = import_channel_package(&pool, dir.path(), bytes, &sha)
        .await
        .unwrap();
    claim(&pool).await.fail("feed_invalid").await.unwrap();
    pool.execute("UPDATE ChannelPackage SET IsRemote=NULL")
        .await
        .unwrap();
    assert!(Job::claim(&pool).await.unwrap().is_none());
    let state = list(&pool).await.unwrap().remove(0);
    assert!(state.remote && !state.scheduled && !state.busy);
    manage(&pool, id, state.revision, Action::Refresh)
        .await
        .unwrap();
    let manual = claim(&pool).await;
    assert!(matches!(
        manage(&pool, id, state.revision, Action::SetDaily(true)).await,
        Err(ImportError::Stale)
    ));
    manual.fail("feed_unavailable").await.unwrap();
    let rev = list(&pool).await.unwrap()[0].revision;
    manage(&pool, id, rev, Action::SetDaily(true))
        .await
        .unwrap();
    assert!(Job::claim(&pool).await.unwrap().is_none());
    pool.execute("UPDATE ChannelPackage SET RefreshAt=unixepoch()-172800")
        .await
        .unwrap();
    pool.close().await;
    let pool = reopen(dir.path()).await;
    let (a, b) = tokio::join!(Job::claim(&pool), Job::claim(&pool));
    let mut jobs = [a.unwrap(), b.unwrap()].into_iter().flatten();
    let worker = jobs.next().unwrap();
    assert!(jobs.next().is_none());
    let seconds: i64 = sqlx::query_scalar("SELECT RefreshAt-unixepoch() FROM ChannelPackage")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert!((86300..=86400).contains(&seconds));
    let busy = list(&pool).await.unwrap().remove(0);
    assert!(busy.scheduled && busy.busy);
    manage(&pool, id, busy.revision, Action::Detach)
        .await
        .unwrap();
    assert!(matches!(worker.read_feed().await, Err(Error::Stale)));
    assert!(matches!(
        worker.fail("interrupted").await,
        Err(Error::Stale)
    ));
    assert!(list(&pool).await.unwrap().is_empty());
    assert!(Job::claim(&pool).await.unwrap().is_none());
    assert!(SqliteChannelRepository(pool)
        .get_editor_state(Some(id))
        .await
        .unwrap()
        .is_some());
}
