//! Package graphics follow package updates until edited, and the legacy
//! standalone request QR moves to the channel's decoration on upgrade.
mod common;

use serde_json::json;
use sqlx::{Executor, SqlitePool};

const VERSION: i64 = 202_612_072_000;

fn manifest(ticker: &str, request: &str, qr: &str) -> String {
    json!({
        "capabilities":[{"id":"jukebox.viewer.v1"}],
        "jukebox_graphics":{
            "ticker":{"name":"Jukebox ticker","template":ticker},
            "request":{"name":"Jukebox request alert","template":request},
            "qr":{"name":"Jukebox request QR","template":qr}
        }
    })
    .to_string()
}

async fn template(pool: &SqlitePool, id: i64) -> String {
    sqlx::query_scalar("SELECT Config->>'$.template' FROM GraphicsElement WHERE Id=?")
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn role(pool: &SqlitePool, role: &str) -> i64 {
    if role == "ticker" {
        return sqlx::query_scalar("SELECT GraphicsElementId FROM JukeboxTickerGraphic")
            .fetch_one(pool)
            .await
            .unwrap();
    }
    sqlx::query_scalar("SELECT GraphicsElementId FROM JukeboxPackageGraphic WHERE Role=?")
        .bind(role)
        .fetch_one(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn channel_binding_round_trips_request_graphic_and_default_theme() {
    use ersatzrs_infra::jukebox_viewer::{bind_graphic, binding, ChannelGraphics};
    let pool = common::test_db().await;
    common::seed_legacy_channel(&pool).await;
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES ('viewer','1',1,'d','d',?,'fixture','2026-01-01','2026-01-01')")
        .bind(manifest("{{ JukeboxCrawl }}", "; JukeboxRequest:", "QR"))
        .execute(&pool).await.unwrap();
    pool.execute(
        "UPDATE FFmpegProfile SET TranscodeVideo=1,VideoFormat=1 WHERE Id=1;
                  INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES (9,'Music',0);
                  INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document)
                  VALUES (9,'viewer','d','1','{}')",
    )
    .await
    .unwrap();
    let ticker = role(&pool, "ticker").await;
    let alert = role(&pool, "request").await;
    for request in [None, Some(alert)] {
        let graphics = ChannelGraphics {
            catalogue: Some(ticker),
            request,
            ..Default::default()
        };
        bind_graphic(&pool, 1, 9, "viewer", true, graphics)
            .await
            .unwrap();
        let saved = binding(&pool, 1).await.unwrap().unwrap();
        assert_eq!(saved.catalogue_graphic_id, Some(ticker));
        assert_eq!(saved.request_graphic_id, request);
        assert!(saved.request_theme_addon_id.is_none());
        assert!(!saved.show_request_qr);
    }
}

#[tokio::test]
async fn package_update_refreshes_unedited_graphics_and_keeps_edits() {
    let pool = common::test_db().await;
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES ('viewer','1',1,'d','d',?,'fixture','2026-01-01','2026-01-01')")
        .bind(manifest("crawl v1\n", "alert v1\n", "qr v1\n"))
        .execute(&pool)
        .await
        .unwrap();
    let (ticker, request, qr) = (
        role(&pool, "ticker").await,
        role(&pool, "request").await,
        role(&pool, "qr").await,
    );
    assert_eq!(template(&pool, ticker).await, "crawl v1\n");
    // A browser save converts line endings and drops the final newline; that
    // is not an edit. A renamed element with the stock source still follows
    // the package. An edited alert keeps its source.
    sqlx::query(
        "UPDATE GraphicsElement SET Config=json_set(Config,'$.template','crawl v1') WHERE Id=?",
    )
    .bind(ticker)
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query("UPDATE GraphicsElement SET Name='Station QR' WHERE Id=?")
        .bind(qr)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE GraphicsElement SET Config=json_set(Config,'$.template','my alert') WHERE Id=?",
    )
    .bind(request)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query("UPDATE AddonInstallation SET ManifestJson=? WHERE AddonId='viewer'")
        .bind(manifest("crawl\r\nv2\n", "alert v2\n", "qr v2\n"))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(template(&pool, ticker).await, "crawl\r\nv2\n");
    assert_eq!(template(&pool, qr).await, "qr v2\n");
    assert_eq!(template(&pool, request).await, "my alert");
    let name: String = sqlx::query_scalar("SELECT Name FROM GraphicsElement WHERE Id=?")
        .bind(qr)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(name, "Station QR");
    let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM GraphicsElement")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(count, 3);

    // The next update compares with the latest package source.
    sqlx::query("UPDATE AddonInstallation SET ManifestJson=? WHERE AddonId='viewer'")
        .bind(manifest("crawl v3\n", "alert v3\n", "qr v3\n"))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(template(&pool, ticker).await, "crawl v3\n");
    assert_eq!(template(&pool, qr).await, "qr v3\n");
    assert_eq!(template(&pool, request).await, "my alert");
}

async fn channel(pool: &SqlitePool, id: i64) {
    sqlx::query(
        r#"INSERT INTO "Channel" (
            "Id", "UniqueId", "Number", "Name", "SortNumber", "FFmpegProfileId",
            "IdleBehavior", "MusicVideoCreditsMode", "PlayoutMode", "PlayoutSource",
            "SongVideoMode", "StreamSelectorMode", "StreamingMode", "SubtitleMode",
            "TranscodeMode", "IsEnabled", "ShowInEpg"
           ) VALUES (?, ?, ?, ?, ?, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 1)"#,
    )
    .bind(id)
    .bind(format!("00000000-0000-0000-0000-{id:012}"))
    .bind(id.to_string())
    .bind(format!("Channel {id}"))
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (?,?,3,0)"#,
    )
    .bind(id)
    .bind(id)
    .execute(pool)
    .await
    .unwrap();
}

async fn deco(pool: &SqlitePool, id: i64, mode: i64) {
    sqlx::query(
        r#"INSERT INTO "Deco" ("Id","DecoGroupId","Name","BreakContentMode","DefaultFillerMode",
            "DefaultFillerCollectionType","DefaultFillerTrimToFit","DeadAirFallbackMode",
            "DeadAirFallbackCollectionType","GraphicsElementsMode","UseGraphicsElementsDuringFiller",
            "UseWatermarkDuringFiller","WatermarkMode") VALUES (?,1,?,0,0,0,0,0,0,?,0,0,0)"#,
    )
    .bind(id)
    .bind(format!("Deco {id}"))
    .bind(mode)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn upgrade_moves_the_standalone_request_qr_to_the_decoration_once() {
    let dir = tempfile::tempdir().unwrap();
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(dir.path().join("upgrade.db"))
                .create_if_missing(true)
                .foreign_keys(true),
        )
        .await
        .unwrap();
    let migrations = sqlx::migrate!("../../migrations");
    sqlx::migrate::Migrator::with_migrations(
        migrations
            .iter()
            .filter(|m| m.version < VERSION)
            .cloned()
            .collect(),
    )
    .run(&pool)
    .await
    .unwrap();

    common::seed_legacy_channel(&pool).await;
    sqlx::query(
        r#"INSERT INTO "Playout" ("Id","ChannelId","ScheduleKind","Seed") VALUES (1,1,3,0)"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    for id in 2..=5 {
        channel(&pool, id).await;
    }
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES ('viewer','1',1,'d','d',?,'fixture','2026-01-01','2026-01-01')")
        .bind(manifest("crawl\n", "alert\n", "{{ JukeboxQrDark }}\n"))
        .execute(&pool)
        .await
        .unwrap();
    let qr = role(&pool, "qr").await;
    pool.execute(
        "INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES (1,'Jukebox',0);
         INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document)
             VALUES (1,'viewer','c','one','{\"entries\":[]}');
         INSERT INTO DecoGroup(Id,Name) VALUES (1,'Operator');
         INSERT INTO GraphicsElement(Id,Kind,Name,ZIndex,Config)
             VALUES (90,0,'The Box QR',80,json_object('kind','image','image','qr:{{ JukeboxRequestUrl }}'));",
    )
    .await
    .unwrap();
    // 1: no decoration. 2: own decoration that already shows a QR.
    // 3 and 4 share a decoration, so 3 keeps the legacy option.
    // 5: no legacy option.
    deco(&pool, 2, 3).await;
    deco(&pool, 3, 3).await;
    pool.execute(
        "UPDATE Playout SET DecoId=2 WHERE Id=2;
         UPDATE Playout SET DecoId=3 WHERE Id IN (3,4);
         INSERT INTO DecoGraphicsElement(DecoId,GraphicsElementId) VALUES (2,90);",
    )
    .await
    .unwrap();
    for (channel, show) in [(1, 1), (2, 1), (3, 1), (4, 0), (5, 0)] {
        sqlx::query("INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES (?,1)")
            .bind(channel)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval,ShowRequestQr) VALUES (?,1,1,?)")
            .bind(channel)
            .bind(show)
            .execute(&pool)
            .await
            .unwrap();
    }

    migrations.run(&pool).await.unwrap();

    let flags: Vec<(i64, bool)> =
        sqlx::query_as("SELECT ChannelId,ShowRequestQr FROM JukeboxViewerBinding ORDER BY 1")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        flags,
        vec![(1, false), (2, false), (3, true), (4, false), (5, false)]
    );
    let attached: Vec<(i64, i64, i64)> = sqlx::query_as(
        "SELECT p.ChannelId,dg.GraphicsElementId,d.GraphicsElementsMode FROM Playout p
         JOIN Deco d ON d.Id=p.DecoId JOIN DecoGraphicsElement dg ON dg.DecoId=d.Id ORDER BY 1,2",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    // Channel 1 gets its own merging decoration with the package QR; channel
    // 2 keeps its single QR; the shared decoration is unchanged.
    assert_eq!(attached, vec![(1, qr, 3), (2, 90, 3)]);
    let filler: bool = sqlx::query_scalar(
        "SELECT d.UseGraphicsElementsDuringFiller FROM Playout p JOIN Deco d ON d.Id=p.DecoId WHERE p.Id=1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(filler);
}
