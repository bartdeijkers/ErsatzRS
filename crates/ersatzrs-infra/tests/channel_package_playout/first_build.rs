//! A reviewed replacement can correct a failed initial build without ever
//! publishing the failed selection or resetting a live Classic timeline.

use super::{build, current, fixture, open, timeline, BuildError, EntityLocker, SqlitePool, ORDER};
use ersatzrs_infra::channel_package::programming::{Action, Error, Job};
use sqlx::Executor as _;

async fn fail_first_build(pool: &SqlitePool) {
    pool.execute(
        r#"CREATE TRIGGER "FailFirstBuild" BEFORE INSERT ON "PlayoutItem"
           BEGIN SELECT RAISE(ABORT, 'fixture build failure'); END"#,
    )
    .await
    .unwrap();
    assert_eq!(
        build(pool, &EntityLocker::new(), 1, "revision", ORDER).await,
        Err(BuildError::Failed)
    );
    pool.execute(r#"DROP TRIGGER "FailFirstBuild""#)
        .await
        .unwrap();
    assert!(timeline(pool).await.is_empty());
    assert_eq!(current(pool).await.len(), ORDER.len());
}

// Seed the reviewed replacement at the durable, scanned build checkpoint.
// The package digest still names the original ZIP until activation.
async fn corrected(pool: &SqlitePool) -> Job {
    pool.execute(
        r#"UPDATE "ChannelPackage" SET "IsRemote"=0,"PendingArchive"=X'02',
               "PendingSha256"='corrected',"PendingRemote"=0,"Revision"="Revision"+1;
           INSERT INTO "ChannelPackageJob" ("ChannelId","Sha256","Phase") VALUES(1,'revision','build');
           INSERT INTO "AddonInstallation" ("AddonId","Version","PackageSha256","ContentSha256",
               "ManifestJson","InstallPath","InstalledAt","UpdatedAt")
               VALUES ('fixture','1','x','x','{}','fixture','2026-01-01','2026-01-01');
           INSERT INTO "AddonMediaList" ("Id","AddonId","ProviderId","SourceUrl","Name")
               VALUES(1,'fixture','list','https://example.invalid/list','Fixture');
           INSERT INTO "AddonMediaListLibrary" ("AddonMediaListId","LibraryId","FolderName","ManifestPath")
               VALUES(1,1,'fixture','fixture');
           INSERT INTO "AddonMediaListItem" ("AddonMediaListId","ProviderId","Rank","DisplayTitle","Kind","Title","Published")
               VALUES(1,'clip',0,'Clip',0,'Clip',1);
           UPDATE "RemoteStream" SET "AddonId"='fixture',"ProviderId"='clip' WHERE "Id"=29;
           INSERT INTO "ChannelPackageSource" ("ChannelId","AddonId","ProviderId","AddonMediaListId","MediaItemId")
               VALUES(1,'fixture','clip',1,29);
           INSERT INTO "ChannelPackageProgramme" ("ChannelId","ItemId","Position","SourceUrl","Resolved","AddonId","ProviderId")
               VALUES(1,'corrected',0,'https://example.invalid/29',1,'fixture','clip')"#,
    )
    .await
    .unwrap();
    Job::claim(pool).await.unwrap().unwrap()
}

#[tokio::test]
async fn channel_package_corrected_zip_recovers_first_build_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    fail_first_build(&pool).await;
    pool.close().await;
    let pool = open(&dir).await;
    let job = corrected(&pool).await;
    let Action::Build {
        channel,
        sha,
        media,
    } = job.action().await.unwrap()
    else {
        panic!("expected corrected build")
    };
    assert_eq!(media, [29]);
    let locker = EntityLocker::new();
    assert_eq!(
        build(&pool, &locker, channel, &sha, ORDER).await,
        Err(BuildError::Conflict)
    );
    let id = build(&pool, &locker, channel, &sha, &media).await.unwrap();
    assert_eq!(id, 1);
    let planned = timeline(&pool).await;
    assert!(!planned.is_empty());
    assert!(planned
        .iter()
        .all(|(_, media, logo)| *media == 29 && *logo == Some(77)));
    job.activate(id, &media).await.unwrap();
    let state: (String, bool, bool, i64) = sqlx::query_as(
        r#"SELECT p."Sha256",c."IsEnabled",c."ShowInEpg",(SELECT COUNT(*) FROM "Playout")
           FROM "ChannelPackage" p JOIN "Channel" c ON p."ChannelId"=c."Id""#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(state, ("corrected".into(), true, true, 1));
}

#[tokio::test]
async fn channel_package_failed_initial_build_preserves_local_choices() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    fail_first_build(&pool).await;
    pool.execute(r#"UPDATE "PlaylistItem" SET "PreferredAudioLanguageCode"='nld' WHERE "Index"=0"#)
        .await
        .unwrap();
    let before = current(&pool).await;
    let job = corrected(&pool).await;
    assert!(matches!(job.action().await, Err(Error::Publication)));
    assert_eq!(current(&pool).await, before);
    assert!(timeline(&pool).await.is_empty());
}

#[tokio::test]
async fn channel_package_pending_initial_timeline_cannot_be_reset_by_replacement() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    build(&pool, &EntityLocker::new(), 1, "revision", ORDER)
        .await
        .unwrap();
    let before = timeline(&pool).await;
    let job = corrected(&pool).await;
    assert!(matches!(job.action().await, Err(Error::Publication)));
    assert_eq!(timeline(&pool).await, before);
    assert_eq!(current(&pool).await.len(), ORDER.len());
}

#[tokio::test]
async fn channel_package_corrected_zip_refreshes_expired_initial_window() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let locker = EntityLocker::new();
    build(&pool, &locker, 1, "revision", ORDER).await.unwrap();
    // Age just the generated rows, keeping the valid builder checkpoint.
    pool.execute(
        r#"UPDATE "PlayoutItem" SET "Start"=datetime("Start",'-1 year'),
        "Finish"=datetime("Finish",'-1 year')"#,
    )
    .await
    .unwrap();
    let job = corrected(&pool).await;
    let Action::Build {
        channel,
        sha,
        media,
    } = job.action().await.unwrap()
    else {
        panic!("expected corrected build")
    };
    let id = build(&pool, &locker, channel, &sha, &media).await.unwrap();
    job.activate(id, &media).await.unwrap();
    let planned = timeline(&pool).await;
    assert!(!planned.is_empty());
    assert!(planned.iter().all(|(_, media, _)| *media == 29));
}

async fn rotate_source(pool: &SqlitePool) -> Job {
    let job = corrected(pool).await;
    pool.execute(r#"UPDATE "AddonMediaList" SET "SourceUrl"='https://channel-package.invalid/test',
                "ReviewState"=2,"PublishedRevision"=1,"DraftRevision"=1;
            UPDATE "AddonMediaListItem" SET "MetadataOverrideJson"='{"title":"Local title"}',
                "SourceUrl"='https://example.invalid/29';
            UPDATE "ChannelPackageSource" SET "EntryJson"='{"id":"clip","url":"https://example.invalid/29","title":"Clip"}';
            UPDATE "ChannelPackageProgramme" SET "EntryJson"='{"id":"clip","url":"https://example.invalid/new","title":"Updated","duration_seconds":60}'"#)
        .await.unwrap();
    job
}

#[tokio::test]
async fn channel_package_source_change_is_revision_bound_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let job = rotate_source(&pool).await;
    assert!(matches!(job.action().await.unwrap(), Action::Done));
    pool.close().await;
    let pool = open(&dir).await;
    let job = Job::claim(&pool).await.unwrap().unwrap();
    assert!(matches!(
        job.action().await.unwrap(),
        Action::Publish {
            list_id: 1,
            revision: 2
        }
    ));
    let row: (String, String, i64, String, String) = sqlx::query_as(
        r#"SELECT i."SourceUrl", i."Title",i."DurationSeconds",i."MetadataOverrideJson",r."Url"
           FROM "AddonMediaListItem" i JOIN "RemoteStream" r ON r."ProviderId"=i."ProviderId""#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "https://example.invalid/new".into(),
            "Updated".into(),
            60,
            r#"{"title":"Local title"}"#.into(),
            "https://example.invalid/29".into()
        )
    );
    // Simulate the scanner's verified commit. Browser coverage exercises
    // this same transition with real managed files and the provider.
    pool.execute(
        r#"UPDATE "RemoteStream" SET "Url"='https://example.invalid/new' WHERE "Id"=29;
               UPDATE "AddonMediaList" SET "ReviewState"=2,"PublishedRevision"=2"#,
    )
    .await
    .unwrap();
    assert!(matches!(job.action().await.unwrap(), Action::Build{media,..} if media==[29]));
    assert!(matches!(job.action().await.unwrap(), Action::Build{media,..} if media==[29]));
    let revisions: (i64,i64) = sqlx::query_as(
        r#"SELECT "DraftRevision",(SELECT COUNT(*) FROM "ChannelPackageRepublication") FROM "AddonMediaList""#)
        .fetch_one(&pool).await.unwrap();
    assert_eq!(revisions, (2, 0));
}

#[tokio::test]
async fn channel_package_source_change_never_publishes_operator_drafts() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let job = rotate_source(&pool).await;
    pool.execute(r#"UPDATE "AddonMediaList" SET "ReviewState"=1,"DraftRevision"=2"#)
        .await
        .unwrap();
    assert!(matches!(job.action().await, Err(Error::Publication)));
    let url: String = sqlx::query_scalar(r#"SELECT "SourceUrl" FROM "AddonMediaListItem""#)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(url, "https://example.invalid/29");
}

#[tokio::test]
async fn channel_package_source_rejected_publication_restores_managed_fields() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let job = rotate_source(&pool).await;
    assert!(matches!(job.action().await.unwrap(), Action::Done));
    let job = Job::claim(&pool).await.unwrap().unwrap();
    assert!(matches!(
        job.action().await.unwrap(),
        Action::Publish { .. }
    ));
    job.publication_failed(1).await.unwrap();
    let row: (String, String, i64, String) = sqlx::query_as(
        r#"SELECT i."SourceUrl",i."MetadataOverrideJson",l."ReviewState",j."Issue"
           FROM "AddonMediaListItem" i JOIN "AddonMediaList" l ON l."Id"=i."AddonMediaListId"
           CROSS JOIN "ChannelPackageJob" j"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        row,
        (
            "https://example.invalid/29".into(),
            r#"{"title":"Local title"}"#.into(),
            2,
            "replacement_publication".into()
        )
    );
}
