//! ADR 0152. Verify production Classic scheduling and publication ownership.
mod common;
#[path = "channel_package_playout/first_build.rs"]
mod first_build;
#[path = "channel_package_playout/slots.rs"]
mod slots;

use ersatzrs_core::locking::EntityLocker;
use ersatzrs_infra::channel_package::playout::{activate, build, refresh, BuildError};
use ersatzrs_infra::db::begin_write;
use ersatzrs_infra::scan_refresh;
use sqlx::{sqlite::SqliteConnectOptions, Executor as _, SqlitePool};

const ORDER: &[i64] = &[31, 14, 31, 29];

async fn open(dir: &tempfile::TempDir) -> SqlitePool {
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(dir.path().join("package.db"))
            .foreign_keys(true)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
    pool
}

async fn fixture(dir: &tempfile::TempDir) -> SqlitePool {
    let pool = open(dir).await;
    common::seed_legacy_channel(&pool).await;
    common::seed_media_path(&pool, 1, 1, 1).await;
    pool.execute(r#"UPDATE "Channel" SET "IsEnabled" = 0, "ShowInEpg" = 0,
          "PreferredAudioLanguageCode" = 'nld', "PreferredSubtitleLanguageCode" = 'fra';
        INSERT INTO "ChannelPackage" ("PackageId", "ChannelId", "Sha256", "Archive", "LogoFile", "ImportedAt")
          VALUES ('fixture', 1, 'revision', X'01', 'logo.png', '2026-01-01 00:00:00');
        INSERT INTO "GraphicsElement" ("Id", "Kind", "Name") VALUES (77, 0, 'Fixture');
        INSERT INTO "ChannelPackageGraphic" ("PackageId", "GraphicId", "GraphicsElementId", "ImageFile")
          VALUES ('fixture', 'station', 77, 'graphic.png');
        INSERT INTO "PlaylistGroup" ("Name") VALUES ('#1 Channel 1');
        INSERT INTO "Playlist" ("Name", "PlaylistGroupId", "IsSystem")
          SELECT 'Other', "Id", 0 FROM "PlaylistGroup" WHERE "Name" = '#1 Channel 1';
        "#).await.unwrap();
    for id in [14, 29, 31] {
        common::seed_media_item(&pool, id, 1).await;
        sqlx::query(
            r#"INSERT INTO "RemoteStream" ("Id", "Url", "Liveness", "IsLive")
                         VALUES (?, ?, 1, 0)"#,
        )
        .bind(id)
        .bind(format!("https://example.invalid/{id}"))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            r#"INSERT INTO "RemoteStreamMetadata"
                         ("RemoteStreamId", "MetadataKind", "Title", "DateAdded", "DateUpdated")
                         VALUES (?, 0, ?, '2026-01-01 00:00:00', '2026-01-01 00:00:00')"#,
        )
        .bind(id)
        .bind(format!("Clip {id}"))
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(r#"INSERT INTO "MediaVersion"
                         ("RemoteStreamId", "Name", "Duration", "VideoScanKind", "DateAdded", "DateUpdated", "Width", "Height")
                         VALUES (?, 'main', '00:30:00', 0, '2026-01-01 00:00:00', '2026-01-01 00:00:00', 1920, 1080)"#)
            .bind(id).execute(&pool).await.unwrap();
    }
    pool
}

async fn timeline(pool: &SqlitePool) -> Vec<(i64, i64, Option<i64>)> {
    sqlx::query_as(
        r#"SELECT i."Id", i."MediaItemId", g."GraphicsElementId" FROM "PlayoutItem" i
       LEFT JOIN "PlayoutItemGraphicsElement" g ON g."PlayoutItemId" = i."Id"
       ORDER BY i."Start", i."Id""#,
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn channel_package_playout_builds_in_feed_order_and_resumes_before_activation() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let id = build(&pool, &EntityLocker::new(), 1, "revision", ORDER)
        .await
        .unwrap();
    let before = timeline(&pool).await;
    assert!(before.len() >= 8);
    for ((_, media, logo), expected) in before.iter().zip(ORDER.iter().cycle()) {
        assert_eq!(media, expected);
        assert_eq!(*logo, Some(77));
    }
    pool.close().await;
    let pool = open(&dir).await;
    assert!(
        !sqlx::query_scalar::<_, bool>(r#"SELECT "IsEnabled" FROM "Channel" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap()
    );
    assert_eq!(
        build(&pool, &EntityLocker::new(), 1, "revision", ORDER).await,
        Ok(id)
    );
    assert_eq!(timeline(&pool).await, before);
    let mut tx = begin_write(&pool).await.unwrap();
    activate(&mut tx, 1, id).await.unwrap();
    tx.commit().await.unwrap();
    let row: (bool, bool, String, String) = sqlx::query_as(
        r#"SELECT "IsEnabled", "ShowInEpg", "PreferredAudioLanguageCode", "PreferredSubtitleLanguageCode"
           FROM "Channel" WHERE "Id" = 1"#).fetch_one(&pool).await.unwrap();
    assert_eq!(row, (true, true, "nld".into(), "fra".into()));
    assert_eq!(
        build(&pool, &EntityLocker::new(), 1, "revision", &[29]).await,
        Err(BuildError::Conflict)
    );
    assert_eq!(timeline(&pool).await, before);
    let count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "PlaylistItem" pi
        JOIN "Playlist" p ON p."Id" = pi."PlaylistId" WHERE p."Name" = 'Other'"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn channel_package_playout_needs_scanned_media_and_a_successful_build() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let locker = EntityLocker::new();
    pool.execute(
        r#"UPDATE "MediaVersion" SET "Duration" = '00:00:00' WHERE "RemoteStreamId" = 31"#,
    )
    .await
    .unwrap();
    assert_eq!(
        build(&pool, &locker, 1, "revision", ORDER).await,
        Err(BuildError::NoPlayableItems)
    );
    assert_eq!(
        sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "Playout""#)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    pool.execute(
        r#"UPDATE "MediaVersion" SET "Duration" = '00:30:00' WHERE "RemoteStreamId" = 31"#,
    )
    .await
    .unwrap();
    assert!(locker.lock_playout(1));
    assert_eq!(
        build(&pool, &locker, 1, "revision", ORDER).await,
        Err(BuildError::Busy)
    );
    let mut tx = begin_write(&pool).await.unwrap();
    assert_eq!(activate(&mut tx, 1, 1).await, Err(BuildError::Failed));
    tx.rollback().await.unwrap();
    assert!(timeline(&pool).await.is_empty());
    pool.close().await;
    let pool = open(&dir).await;
    assert_eq!(
        build(&pool, &EntityLocker::new(), 1, "revision", ORDER).await,
        Ok(1)
    );
    assert!(!timeline(&pool).await.is_empty());
}

#[tokio::test]
async fn channel_package_playout_refuses_stale_or_changed_programming() {
    let dir = tempfile::tempdir().unwrap();
    let pool = fixture(&dir).await;
    let locker = EntityLocker::new();
    assert_eq!(
        build(&pool, &locker, 1, "revision", &[]).await,
        Err(BuildError::NoPlayableItems)
    );
    assert_eq!(
        build(&pool, &locker, 1, "old", ORDER).await,
        Err(BuildError::Conflict)
    );
    let id = build(&pool, &locker, 1, "revision", ORDER).await.unwrap();
    let before = timeline(&pool).await;
    pool.execute(r#"UPDATE "PlaylistItem" SET "MediaItemId" = 14 WHERE "Index" = 0"#)
        .await
        .unwrap();
    let mut tx = begin_write(&pool).await.unwrap();
    assert_eq!(activate(&mut tx, 1, id).await, Err(BuildError::Conflict));
    tx.rollback().await.unwrap();
    assert_eq!(
        build(&pool, &locker, 1, "revision", ORDER).await,
        Err(BuildError::Conflict)
    );
    assert_eq!(timeline(&pool).await, before);
    assert!(
        !sqlx::query_scalar::<_, bool>(r#"SELECT "IsEnabled" FROM "Channel" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap()
    );
}

const ACTIVE: &[(&str, i64)] = &[("a", 31), ("b", 14), ("c", 31), ("d", 29)];

async fn record_snapshot(conn: &mut sqlx::SqliteConnection, lineup: &[(&str, i64)]) {
    sqlx::query(r#"UPDATE "ChannelPackageItem" SET "Active"=0 WHERE "ChannelId"=1"#)
        .execute(&mut *conn)
        .await
        .unwrap();
    sqlx::query(r#"INSERT INTO "ChannelPackageItem" ("ChannelId","ItemId","Active","Position","MediaItemId")
        SELECT 1,json_extract(value,'$[0]'),1,key,json_extract(value,'$[1]') FROM json_each(?) WHERE 1
        ON CONFLICT ("ChannelId","ItemId") DO UPDATE SET "Active"=1,"Position"=excluded."Position",
            "MediaItemId"=excluded."MediaItemId""#)
        .bind(serde_json::to_string(lineup).unwrap()).execute(conn).await.unwrap();
}

async fn activated(dir: &tempfile::TempDir) -> (SqlitePool, i64) {
    let pool = fixture(dir).await;
    let id = build(&pool, &EntityLocker::new(), 1, "revision", ORDER)
        .await
        .unwrap();
    let mut tx = begin_write(&pool).await.unwrap();
    activate(&mut tx, 1, id).await.unwrap();
    record_snapshot(&mut tx, ACTIVE).await;
    tx.commit().await.unwrap();
    (pool, id)
}

async fn replace(pool: &SqlitePool, lineup: &[(&str, i64)]) -> Result<(), BuildError> {
    let mut tx = begin_write(pool).await?;
    refresh(&mut tx, 1, lineup).await?;
    record_snapshot(&mut tx, lineup).await;
    tx.commit().await?;
    Ok(())
}

async fn current(pool: &SqlitePool) -> Vec<(i64, i64, Option<String>)> {
    sqlx::query_as(r#"SELECT "Id","MediaItemId","PreferredAudioLanguageCode" FROM "PlaylistItem" ORDER BY "Index""#)
        .fetch_all(pool).await.unwrap()
}

async fn rebuild(
    pool: &SqlitePool,
    id: i64,
) -> Result<bool, ersatzrs_infra::maintenance::MaintenanceError> {
    use ersatzrs_core::scheduling::{PlayoutBuildMode, PlayoutBuildRequest};
    ersatzrs_infra::maintenance::run_requested_playout_build(
        pool,
        &EntityLocker::new(),
        PlayoutBuildRequest::new(id, PlayoutBuildMode::Refresh),
        ersatzrs_time::Utc::now(),
        None,
    )
    .await
}

#[tokio::test]
async fn channel_package_refresh_retains_slots_and_resumes_classic_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (pool, id) = activated(&dir).await;
    pool.execute(r#"UPDATE "PlaylistItem" SET "PreferredAudioLanguageCode"='deu' WHERE "Index"=2"#)
        .await
        .unwrap();
    let before = current(&pool).await;
    let timeline_before = timeline(&pool).await;
    replace(&pool, ACTIVE).await.unwrap();
    assert!(scan_refresh::pending_refreshes(&pool)
        .await
        .unwrap()
        .is_empty());
    replace(&pool, &[("d", 29), ("a", 31), ("e", 29)])
        .await
        .unwrap();
    assert_eq!(timeline(&pool).await, timeline_before);
    let next = current(&pool).await;
    assert_eq!(next[0], before[3]);
    assert_eq!(next[1], before[0]);
    assert!(next[2].0 > before[3].0);
    pool.close().await;
    let pool = open(&dir).await;
    let intents = scan_refresh::recoverable_refreshes(&pool).await.unwrap();
    assert_eq!(intents.len(), 1);
    assert_eq!(intents[0].playout_id, id);
    assert!(rebuild(&pool, id).await.unwrap());
    assert!(scan_refresh::pending_refreshes(&pool)
        .await
        .unwrap()
        .is_empty());
    let rebuilt = timeline(&pool).await;
    assert!(rebuilt.len() >= 8);
    // The future must follow the new cycle, including the repeated clip.
    // Its starting offset depends on the Classic checkpoint.
    let future = &rebuilt[rebuilt.len() - 8..];
    assert!(future.iter().all(|(_, _, graphic)| *graphic == Some(77)));
    assert!(future.windows(3).all(|w| matches!(
        (w[0].1, w[1].1, w[2].1),
        (29, 31, 29) | (31, 29, 29) | (29, 29, 31)
    )));
    replace(&pool, &[("c", 31), ("a", 31), ("d", 29), ("b", 14)])
        .await
        .unwrap();
    let returned = current(&pool).await;
    assert_eq!(returned[0], before[2]);
    assert_eq!(returned[1], before[0]);
    assert_eq!(returned[3], before[1]);
    replace(&pool, ACTIVE).await.unwrap();
    assert_eq!(current(&pool).await, before);
    assert_eq!(
        scan_refresh::pending_refreshes(&pool).await.unwrap().len(),
        1
    );
    assert!(rebuild(&pool, id).await.unwrap());
    assert!(timeline(&pool)
        .await
        .iter()
        .any(|(_, media, _)| *media == 14));
}

#[tokio::test]
async fn channel_package_refresh_keeps_the_airing_window_on_unsafe_classic_state() {
    use ersatzrs_core::scheduling::SchedulingError;
    use ersatzrs_infra::maintenance::MaintenanceError;
    let dir = tempfile::tempdir().unwrap();
    let (pool, id) = activated(&dir).await;
    let aired = timeline(&pool).await;
    replace(&pool, &[("d", 29)]).await.unwrap();
    pool.execute(r#"DELETE FROM "PlayoutClassicCheckpoint""#)
        .await
        .unwrap();
    assert!(matches!(
        rebuild(&pool, id).await,
        Err(MaintenanceError::Scheduling(
            SchedulingError::UnsafeClassicRefresh(_)
        ))
    ));
    assert_eq!(timeline(&pool).await, aired);
    assert!(scan_refresh::recoverable_refreshes(&pool)
        .await
        .unwrap()
        .is_empty());
    assert!(sqlx::query_scalar::<_, bool>(
        r#"SELECT "Diagnostic" IS NOT NULL FROM "ScanPlayoutRefreshIntent" WHERE "PlayoutId"=?"#
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap());
}

#[tokio::test]
async fn channel_package_refresh_refuses_operator_edits_pins_and_rolls_back_intent_failure() {
    let dir = tempfile::tempdir().unwrap();
    let (pool, _) = activated(&dir).await;
    let before = current(&pool).await;
    let aired = timeline(&pool).await;
    pool.execute(
        r#"CREATE TRIGGER "Refuse" BEFORE INSERT ON "ScanPlayoutRefreshIntent"
        BEGIN SELECT RAISE(ABORT,'failed queue'); END"#,
    )
    .await
    .unwrap();
    assert_eq!(replace(&pool, &[("d", 29)]).await, Err(BuildError::Storage));
    assert_eq!(current(&pool).await, before);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "ChannelPackageInactiveSlot""#)
            .fetch_one(&pool)
            .await
            .unwrap(),
        0
    );
    pool.execute(
        r#"DROP TRIGGER "Refuse"; UPDATE "PlaylistItem" SET "AudioStreamIndex"=2 WHERE "Index"=0"#,
    )
    .await
    .unwrap();
    assert_eq!(
        replace(&pool, &[("a", 14)]).await,
        Err(BuildError::Conflict)
    );
    assert_eq!(replace(&pool, &[]).await, Err(BuildError::NoPlayableItems));
    pool.execute(r#"UPDATE "PlaylistItem" SET "Index"=7 WHERE "Index"=0"#)
        .await
        .unwrap();
    let edited = current(&pool).await;
    assert_eq!(
        replace(&pool, &[("b", 14)]).await,
        Err(BuildError::Conflict)
    );
    assert_eq!(current(&pool).await, edited);
    assert_eq!(timeline(&pool).await, aired);
    assert!(scan_refresh::pending_refreshes(&pool)
        .await
        .unwrap()
        .is_empty());
}
