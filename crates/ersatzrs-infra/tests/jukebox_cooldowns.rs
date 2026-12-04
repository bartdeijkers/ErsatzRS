mod common;

use ersatzrs_infra::{
    db,
    jukebox_cooldowns::{for_editor, save_collection, save_item, MAX_MINUTES},
    jukebox_viewer::{self, ViewerError},
};
use serde_json::json;
use sqlx::{Executor, SqlitePool};

async fn seed_edition(pool: &SqlitePool) {
    common::seed_media_path(pool, 1, 1, 1).await;
    common::seed_media_item(pool, 100, 1).await;
    pool.execute("INSERT INTO Artist(Id) VALUES (100)")
        .await
        .unwrap();
    pool.execute(
        "INSERT INTO Collection(Id, Name, UseCustomPlaybackOrder) VALUES (1,'Day',0),(2,'Night',0)",
    )
    .await
    .unwrap();
    for id in [10, 11] {
        common::seed_media_item(pool, id, 1).await;
        sqlx::query("INSERT INTO MusicVideo(Id,ArtistId) VALUES (?,100)")
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO CollectionItem(CollectionId,MediaItemId) VALUES (1,?),(2,?)")
            .bind(id)
            .bind(id)
            .execute(pool)
            .await
            .unwrap();
    }
    let doc = json!({"title":"Jukebox","generation":"one","prompt":"Choose","entries":[
        {"code":"001","media_item_id":10,"artist":"Band","title":"Single"},
        {"code":"002","media_item_id":11,"artist":"Band","title":"Encore"}
    ]});
    sqlx::query(
        "INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document)
                 VALUES (1,'viewer','content','one',?),(2,'viewer','content','one',?)",
    )
    .bind(doc.to_string())
    .bind(doc.to_string())
    .execute(pool)
    .await
    .unwrap();
}

async fn minutes(pool: &SqlitePool, collection: i64, media: i64) -> (u32, u32) {
    let effective = for_editor(pool, collection)
        .await
        .unwrap()
        .effective(Some(media));
    (effective.video_minutes, effective.artist_minutes)
}

#[tokio::test]
async fn jukebox_cooldown_migration_resolves_each_setting_of_the_selected_producer() {
    let pool = common::test_db().await;
    seed_edition(&pool).await;
    assert_eq!(minutes(&pool, 1, 10).await, (60, 15));
    let manifest = json!({"capabilities":[{"id":"jukebox.viewer.v1"}],"settings":[
        {"key":"VIDEO_COOLDOWN_MINUTES","kind":"integer","default":"90"},
        {"key":"ARTIST_COOLDOWN_MINUTES","kind":"integer","default":"30"}
    ]});
    sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,
                 ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES ('viewer','0.1.1',1,'digest','content',?,'fixture','2026-12-02','2026-12-02')")
        .bind(manifest.to_string()).execute(&pool).await.unwrap();
    pool.execute("INSERT INTO AddonSetting(AddonId,Key,Value) VALUES ('viewer','ARTIST_COOLDOWN_MINUTES','0')")
        .await.unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (90, 0));
    // No published edition for the independent adapter catalogue.
    assert_eq!(minutes(&pool, 3, 10).await, (60, 15));

    save_collection(&pool, 1, "one", (None, None), (Some(120), Some(25)))
        .await
        .unwrap();
    save_item(&pool, 1, "one", 10, None, Some(0)).await.unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (0, 25));
    assert_eq!(minutes(&pool, 1, 11).await, (120, 25));
    assert_eq!(minutes(&pool, 2, 10).await, (90, 0));
    jukebox_viewer::swap_codes(&pool, 1, "one", 10, 2)
        .await
        .unwrap();
    let edition = jukebox_viewer::collection_catalog(&pool, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edition.entries[0].media_item_id, 11);
    assert_eq!(
        minutes(&pool, 1, edition.entries[0].media_item_id).await,
        (120, 25)
    );
    assert_eq!(
        minutes(&pool, 1, edition.entries[1].media_item_id).await,
        (0, 25)
    );
    save_item(&pool, 1, &edition.generation, 10, Some(0), None)
        .await
        .unwrap();
    save_collection(
        &pool,
        1,
        &edition.generation,
        (Some(120), Some(25)),
        (None, None),
    )
    .await
    .unwrap();
    pool.execute("UPDATE AddonSetting SET Value='12' WHERE Key='ARTIST_COOLDOWN_MINUTES'")
        .await
        .unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (90, 12));

    // An old manifest may lack one field while the other remains configured.
    sqlx::query(
        "UPDATE AddonInstallation SET ManifestJson=json_remove(ManifestJson,'$.settings[0]')",
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (60, 12));
    pool.execute("UPDATE AddonSetting SET Value='-2' WHERE Key='ARTIST_COOLDOWN_MINUTES'")
        .await
        .unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (60, 15));
    pool.execute("UPDATE AddonInstallation SET Enabled=0")
        .await
        .unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (60, 15));
}

#[tokio::test]
async fn jukebox_cooldown_migration_rejects_stale_invalid_and_out_of_collection_edits() {
    let dir = tempfile::tempdir().unwrap();
    let url = format!("sqlite://{}", dir.path().join("cooldown.db").display());
    let pool = db::init(&url).await.unwrap();
    seed_edition(&pool).await;
    let (a, b) = tokio::join!(
        save_item(&pool, 1, "one", 10, None, Some(7)),
        save_item(&pool, 1, "one", 10, None, Some(9))
    );
    let winner = match (a, b) {
        (Ok(()), Err(ViewerError::Changed)) => 7,
        (Err(ViewerError::Changed), Ok(())) => 9,
        results => panic!("unexpected results: {results:?}"),
    };
    save_collection(&pool, 1, "one", (None, None), (None, Some(0)))
        .await
        .unwrap();
    assert!(matches!(
        save_collection(&pool, 1, "one", (None, None), (Some(1), None)).await,
        Err(ViewerError::Changed)
    ));
    assert!(matches!(
        save_item(&pool, 1, "stale", 10, Some(winner), None).await,
        Err(ViewerError::Changed)
    ));
    assert!(matches!(
        save_item(&pool, 1, "one", 10, Some(winner), Some(MAX_MINUTES + 1)).await,
        Err(ViewerError::Invalid(_))
    ));
    assert!(pool
        .execute("UPDATE JukeboxEdition SET ArtistCooldownMinutes=-1 WHERE CollectionId=1")
        .await
        .is_err());
    pool.execute("DELETE FROM CollectionItem WHERE CollectionId=1 AND MediaItemId=11")
        .await
        .unwrap();
    assert!(matches!(
        save_item(&pool, 1, "one", 11, None, Some(1)).await,
        Err(ViewerError::Changed)
    ));

    pool.close().await;
    let pool = db::init(&url).await.unwrap();
    assert_eq!(minutes(&pool, 1, 10).await, (winner, 0));
}

#[tokio::test]
async fn jukebox_cooldown_migration_upgrades_published_codes_and_confirmed_starts() {
    const VERSION: i64 = 202_612_020_806;
    const FIRST: &str = "2026-12-01 10:00:00";
    const SECOND: &str = "2026-12-01 12:00:00";
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("upgrade.db");
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            sqlx::sqlite::SqliteConnectOptions::new()
                .filename(&path)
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
    seed_edition(&pool).await;
    common::seed_legacy_channel(&pool).await;
    pool.execute("INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES (1,1)")
        .await
        .unwrap();

    // All three original timeline rows have already been trimmed. The last
    // request failed before any confirmed start; the second failed after one.
    for (id, media, start, observed, terminal) in [
        (71, 10, FIRST, true, "Played"),
        (72, 11, SECOND, true, "Failed"),
        (73, 11, "2026-12-01 13:00:00", false, "Failed"),
    ] {
        sqlx::query("INSERT INTO JukeboxRequest(Id, ChannelId, MediaItemId, JukeboxCollectionId,
                     SourceId, RequesterId, IdempotencyKey, CreatedAt, UpdatedAt, ExpiresAt,
                     ScheduledStart, State) VALUES (?,1,?,1,'adapter','viewer',?,?4,?4,'2026-12-02',?4,'Queued')")
            .bind(id).bind(media).bind(id.to_string()).bind(start).execute(&pool).await.unwrap();
        if observed {
            sqlx::query("UPDATE JukeboxRequest SET State='Playing' WHERE Id=?")
                .bind(id)
                .execute(&pool)
                .await
                .unwrap();
        }
        sqlx::query("UPDATE JukeboxRequest SET State=? WHERE Id=?")
            .bind(terminal)
            .bind(id)
            .execute(&pool)
            .await
            .unwrap();
    }

    migrations.run(&pool).await.unwrap();
    pool.close().await;
    let pool = db::init(&format!("sqlite://{}", path.display()))
        .await
        .unwrap();
    let edition = jukebox_viewer::collection_catalog(&pool, 1)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(edition.generation, "one");
    let codes = edition
        .entries
        .iter()
        .map(|entry| (entry.media_item_id, entry.code.as_str()))
        .collect::<Vec<_>>();
    assert_eq!(codes, [(10, "001"), (11, "002")]);
    let policy = for_editor(&pool, 1).await.unwrap();
    assert_eq!(
        (policy.collection_video, policy.collection_artist),
        (None, None)
    );
    assert!(policy.items.is_empty());
    assert_eq!(minutes(&pool, 1, 10).await, (60, 15));
    let ledger: Vec<(i64, String)> =
        sqlx::query_as("SELECT Id, State FROM JukeboxRequest WHERE ChannelId=1 ORDER BY Id")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(
        ledger,
        [
            (71, "Played".into()),
            (72, "Failed".into()),
            (73, "Failed".into())
        ]
    );
    let videos: Vec<(i64,String)> = sqlx::query_as("SELECT MediaItemId,Start FROM JukeboxLastVideoStart WHERE ChannelId=1 ORDER BY MediaItemId")
        .fetch_all(&pool).await.unwrap();
    assert_eq!(videos, [(10, FIRST.into()), (11, SECOND.into())]);
    let artists: Vec<(String, String)> =
        sqlx::query_as("SELECT ArtistKey,Start FROM JukeboxLastArtistStart WHERE ChannelId=1")
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(artists, [("artist:100".into(), SECOND.into())]);
}
