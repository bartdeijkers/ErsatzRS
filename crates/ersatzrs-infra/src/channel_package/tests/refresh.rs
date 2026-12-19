use super::*;
use crate::channel_package::{
    lifecycle::{list, manage, Action},
    programming::Job,
};
use sqlx::{Executor as _, SqlitePool};

// Only the tables referenced by the package migrations. Start with an
// activated P11D channel so an upgrade exercises the real slot backfill.
async fn profile() -> SqlitePool {
    let pool = SqlitePool::connect("sqlite::memory:").await.unwrap();
    pool.execute(
        r"CREATE TABLE Channel (Id INTEGER PRIMARY KEY, Name TEXT);
        INSERT INTO Channel VALUES (1,'News');
        CREATE TABLE AddonMediaList (Id INTEGER PRIMARY KEY);
        INSERT INTO AddonMediaList VALUES (1);
        CREATE TABLE MediaItem (Id INTEGER PRIMARY KEY);
        INSERT INTO MediaItem VALUES (7),(9);
        CREATE TABLE Playout (Id INTEGER PRIMARY KEY);
        CREATE TABLE ProgramSchedule (Id INTEGER PRIMARY KEY);
        CREATE TABLE Playlist (Id INTEGER PRIMARY KEY);
        CREATE TABLE GraphicsElement (Id INTEGER PRIMARY KEY);",
    )
    .await
    .unwrap();
    for migration in [
        include_str!("../../../../../migrations/202612181437_channel_package_identity.sql"),
        include_str!("../../../../../migrations/202612181522_channel_package_programming.sql"),
        include_str!("../../../../../migrations/202612181524_channel_package_playout.sql"),
    ] {
        pool.execute(migration).await.unwrap();
    }
    let bytes = archive(&[(MANIFEST, REMOTE), ("logo.png", LOGO)]);
    let digest = validate_package(&bytes).unwrap().sha256;
    sqlx::query("INSERT INTO ChannelPackage VALUES ('demo.news',1,?,?,'logo.png','now')")
        .bind(digest)
        .bind(bytes)
        .execute(&pool)
        .await
        .unwrap();
    pool.execute(r"INSERT INTO ChannelPackageJob(ChannelId,Sha256,Phase) SELECT 1,Sha256,'ready' FROM ChannelPackage;
        INSERT INTO ChannelPackageList VALUES (1,'provider',1,1,NULL);
        INSERT INTO ChannelPackageProgramme (ChannelId,ItemId,Position,SourceUrl,AddonId,ProviderId,Issue)
        VALUES (1,'a',0,'a','provider','a',NULL),(1,'gap',1,'x',NULL,NULL,'unsupported'),
               (1,'b',2,'b','provider','b',NULL),(1,'again',3,'a','provider','a',NULL);
        INSERT INTO ChannelPackagePlayout(ChannelId,OrderedMedia,Activated) VALUES(1,'[7,9,7]',1);").await.unwrap();
    pool.execute(include_str!(
        "../../../../../migrations/202612181615_channel_package_lifecycle.sql"
    ))
    .await
    .unwrap();
    pool.execute(include_str!(
        "../../../../../migrations/202612182203_channel_package_retained_programmes.sql"
    ))
    .await
    .unwrap();
    assert!(Job::claim(&pool).await.unwrap().is_none());
    pool
}

async fn accepted(pool: &SqlitePool) -> Vec<Option<i64>> {
    sqlx::query_scalar(
        "SELECT MediaItemId FROM ChannelPackageItem WHERE Active=1 ORDER BY Position",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn channel_package_report_bounds_pages_and_separates_provider_evidence() {
    use crate::channel_package::report::read;
    use ersatzrs_core::channel_packages::{Availability, Problem, State};

    let pool = profile().await;
    pool.execute(
        r#"UPDATE "ChannelPackageProgramme" SET "Resolved"=1;
        WITH RECURSIVE seq(n) AS (SELECT 4 UNION ALL SELECT n+1 FROM seq WHERE n<30)
        INSERT INTO "ChannelPackageProgramme"
           ("ChannelId","ItemId","Position","SourceUrl","Issue","Resolved")
        SELECT 1,'id-'||n,n,'https://example.org/private',
          CASE n WHEN 4 THEN 'unavailable' WHEN 5 THEN 'unknown' ELSE 'no-provider' END,1
        FROM seq;"#,
    )
    .await
    .unwrap();
    let report = read(&pool, 1, None, 1, false).await.unwrap();
    assert_eq!(report.state, State::Ready);
    assert!(report.has_lineup);
    assert_eq!(
        (report.available, report.unavailable, report.unknown),
        (3, 1, 27)
    );
    assert_eq!((report.items.len(), report.pages), (25, 2));
    assert_eq!(report.items[4].problem, Some(Problem::Unavailable));
    assert_eq!(report.items[5].problem, Some(Problem::Unknown));
    assert!(report.items[5].retryable);
    assert!(!format!("{report:?}").contains("private"));
    let page = read(&pool, 1, Some(Availability::Unknown), i64::MAX, false)
        .await
        .unwrap();
    assert_eq!(page.page, 2);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0].position, 29);
    let row = read(&pool, 1, Some(Availability::Unavailable), 0, false)
        .await
        .unwrap();
    assert_eq!(row.items.len(), 1);
    assert_eq!(row.items[0].item_id, "id-4");
    pool.execute(
        r#"UPDATE "ChannelPackageJob" SET "Phase"='failed',
        "Issue"='replacement_feed_invalid'"#,
    )
    .await
    .unwrap();
    let failed = read(&pool, 1, None, 1, false).await.unwrap();
    assert_eq!(failed.failure, Some(Problem::Feed));
    assert!(failed.items.iter().all(|i| !i.retryable));
    assert!(read(&pool, 2, None, 1, false).await.is_err());
}

async fn refresh(pool: &SqlitePool, action: Action) -> Job {
    let rev = list(pool).await.unwrap()[0].revision;
    manage(pool, 1, rev, action).await.unwrap();
    if action == Action::SetDaily(true) {
        pool.execute("UPDATE ChannelPackage SET RefreshAt=unixepoch()-1")
            .await
            .unwrap();
    }
    Job::claim(pool).await.unwrap().unwrap()
}

#[tokio::test]
async fn upgrade_and_failed_download_retain_active_gaps_and_repeated_slots() {
    let pool = profile().await;
    let active = vec![Some(7), None, Some(9), Some(7)];
    assert_eq!(accepted(&pool).await, active);
    let initial = refresh(&pool, Action::Refresh).await;
    initial
        .read_feed_using(async |package| {
            assert!(matches!(package.manifest.feed, ChannelFeed::Url(_)));
            Err(feed::FeedError::Invalid)
        })
        .await
        .unwrap();
    let due = refresh(&pool, Action::SetDaily(true)).await;
    due.read_feed_using(async |_| Err(feed::FeedError::Unavailable))
        .await
        .unwrap();
    assert!(Job::claim(&pool).await.unwrap().is_none());
    let issue: String = sqlx::query_scalar("SELECT Issue FROM ChannelPackageJob")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(issue, "feed_unavailable");
    assert_eq!(accepted(&pool).await, active);
}

// The fixture provides a trusted ephemeral CA and a loopback-only TLS
// endpoint serving tests/fixtures/channel-package/feed.ndjson for example.org.
// Inject the transport at the same boundary as the HTTP framing tests.
// Production DNS and its private-address rejection are never changed.
#[tokio::test]
#[ignore = "requires isolated HTTPS fixture and its ephemeral CA"]
#[expect(
    clippy::disallowed_methods,
    reason = "Test-only fixture endpoints are not application settings"
)]
async fn channel_package_manual_and_scheduled_tls() {
    let pool = profile().await;
    let address: std::net::SocketAddr = std::env::var("PACKAGE_TLS_ADDRESS")
        .unwrap()
        .parse()
        .unwrap();
    assert!(address.ip().is_loopback());
    let pem = std::fs::read(std::env::var_os("PACKAGE_TLS_CA").unwrap()).unwrap();
    for action in [Action::Refresh, Action::SetDaily(true)] {
        let job = refresh(&pool, action).await;
        job.read_feed_using(async |package| {
            let ChannelFeed::Url(raw) = package.manifest.feed else {
                panic!("HTTPS feed expected")
            };
            assert_eq!(raw, "https://example.org/programmes.ndjson");
            let client = feed::client()
                .add_root_certificate(reqwest::Certificate::from_pem(&pem).unwrap())
                .resolve("example.org", address);
            let bytes = feed::download(client, url::Url::parse(&raw).unwrap()).await?;
            Ok(parse_feed(&bytes).unwrap())
        })
        .await
        .unwrap();
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT ItemId FROM ChannelPackageProgramme ORDER BY Position")
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(ids, ["morning", "evening"]);
        Job::claim(&pool)
            .await
            .unwrap()
            .unwrap()
            .fail("interrupted")
            .await
            .unwrap();
    }
}
