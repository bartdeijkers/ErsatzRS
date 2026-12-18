//! Exercise SQLite package ownership and restart boundaries.
mod common;
#[path = "channel_package_identity/lifecycle.rs"]
mod lifecycle;
#[path = "channel_package_identity/programming.rs"]
mod programming;
#[path = "channel_package_identity/retry.rs"]
mod retry;

use ersatzrs_core::repositories::{ChannelLogoForm, ChannelRepository as _};
use ersatzrs_infra::addons::set_unverified_sources_enabled;
use ersatzrs_infra::channel_package::{
    identity::{import_channel_package, recover_channel_package_imports, ImportError},
    validate_package,
};
use ersatzrs_infra::repositories::SqliteChannelRepository;
use sqlx::{sqlite::SqliteConnectOptions, Executor as _, Row as _, SqlitePool};
use std::io::{Cursor, Write as _};
use std::path::Path;
use zip::{write::SimpleFileOptions, ZipWriter};

const LOGO: &[u8] = include_bytes!("../../../tests/fixtures/channel-package/logo.png");

fn package(id: &str) -> (Vec<u8>, String) {
    let manifest = include_str!("../../../tests/fixtures/channel-package/channel.json")
        .replace("demo.news", id);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, data) in [
        ("channel.json", manifest.as_bytes()),
        ("logo.png", LOGO),
        (
            "feed.ndjson",
            include_bytes!("../../../tests/fixtures/channel-package/feed.ndjson").as_slice(),
        ),
    ] {
        zip.start_file(name, SimpleFileOptions::default()).unwrap();
        zip.write_all(data).unwrap();
    }
    let bytes = zip.finish().unwrap().into_inner();
    let digest = validate_package(&bytes).unwrap().sha256;
    (bytes, digest)
}

async fn setup(root: &Path) -> SqlitePool {
    let pool = SqlitePool::connect_with(
        SqliteConnectOptions::new()
            .filename(root.join("test.db"))
            .foreign_keys(true)
            .create_if_missing(true),
    )
    .await
    .unwrap();
    sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
    common::seed_legacy_channel(&pool).await;
    set_unverified_sources_enabled(&pool, true).await.unwrap();
    pool
}

#[tokio::test]
async fn channel_package_identity_preserves_editor_defaults_assets_and_local_edits() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let pool = setup(root).await;
    pool.execute(
        r#"UPDATE "Channel" SET "Number" = '8.2', "Name" = 'News';
           INSERT INTO "GraphicsElement" ("Kind", "Name", "ZIndex", "Config")
           VALUES (0, 'demo.news / station', 0, '{"kind":"image","image":"custom.png"}')"#,
    )
    .await
    .unwrap();
    let (bytes, sha) = package("demo.news");
    let id = import_channel_package(&pool, root, bytes.clone(), &sha)
        .await
        .unwrap();
    let repo = SqliteChannelRepository(pool.clone());
    let state = repo.get_editor_state(Some(id)).await.unwrap().unwrap();
    let mut form = state.form;
    assert_eq!(form.name, "News");
    assert_eq!(form.number, "9");
    assert_eq!(form.ffmpeg_profile_id, 1);
    assert_eq!((form.streaming_engine, form.streaming_mode), (1, 5));
    assert!(!form.is_enabled && !form.show_in_epg);
    assert_eq!(state.playout_count, 0);
    let row = sqlx::query(
        r#"SELECT p."Archive", p."Sha256", p."LogoFile", a."Path", pg."ImageFile",
                  g."Name", g."Location", g."ScaleWidthPercent", g."OpacityPercent", g."Config"
           FROM "ChannelPackage" p
           JOIN "Artwork" a ON a."ChannelId" = p."ChannelId" AND a."ArtworkKind" = 2
           JOIN "ChannelPackageGraphic" pg ON pg."PackageId" = p."PackageId"
           JOIN "GraphicsElement" g ON g."Id" = pg."GraphicsElementId"
           WHERE p."ChannelId" = ? AND pg."GraphicId" = 'station'"#,
    )
    .bind(id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.get::<Vec<u8>, _>("Archive"), bytes);
    assert_eq!(row.get::<String, _>("Sha256"), sha);
    let logo = row.get::<String, _>("LogoFile");
    assert_eq!(row.get::<String, _>("Path"), logo);
    assert_eq!(
        std::fs::read(root.join("iptv/logos").join(logo)).unwrap(),
        LOGO
    );
    let path = root
        .join("channel-packages")
        .join(row.get::<String, _>("ImageFile"));
    let config: serde_json::Value = serde_json::from_str(row.get("Config")).unwrap();
    assert_eq!(config["image"], path.to_str().unwrap());
    assert_eq!(std::fs::read(path).unwrap(), LOGO);
    assert_eq!(row.get::<String, _>("Name"), "demo.news / station (2)");
    assert_eq!(row.get::<i32, _>("Location"), 2);
    assert_eq!(row.get::<f64, _>("ScaleWidthPercent"), 12.0);
    assert_eq!(row.get::<i32, _>("OpacityPercent"), 80);

    form.name = "My channel".into();
    form.preferred_audio_language_code = Some("nld".into());
    form.preferred_subtitle_language_code = Some("fra".into());
    form.logo = ChannelLogoForm::default();
    assert!(repo
        .save_editor_form(form)
        .await
        .unwrap()
        .validation_errors
        .is_empty());
    assert_eq!(
        import_channel_package(&pool, root, bytes, &sha).await,
        Err(ImportError::AlreadyImported)
    );
    let saved = repo.get_editor_state(Some(id)).await.unwrap().unwrap().form;
    assert_eq!(saved.name, "My channel");
    assert_eq!(saved.preferred_audio_language_code.as_deref(), Some("nld"));
    assert_eq!(
        saved.preferred_subtitle_language_code.as_deref(),
        Some("fra")
    );
    assert!(saved.logo.path.is_none());
}

#[tokio::test]
async fn channel_package_identity_serializes_duplicate_and_distinct_confirmations() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let pool = setup(root).await;
    let (a, sha) = package("demo.news");
    let (b, other) = package("demo.weather");
    let (first, retry, second) = tokio::join!(
        import_channel_package(&pool, root, a.clone(), &sha),
        import_channel_package(&pool, root, a, &sha),
        import_channel_package(&pool, root, b, &other),
    );
    assert!(matches!(
        (first, retry),
        (Ok(_), Err(ImportError::AlreadyImported)) | (Err(ImportError::AlreadyImported), Ok(_))
    ));
    second.unwrap();
    let numbers: Vec<String> =
        sqlx::query_scalar(r#"SELECT "Number" FROM "Channel" ORDER BY "SortNumber""#)
            .fetch_all(&pool)
            .await
            .unwrap();
    assert_eq!(numbers, ["1", "2", "3"]);
    assert_eq!(
        std::fs::read_dir(root.join("iptv/logos")).unwrap().count(),
        2
    );
    assert_eq!(
        std::fs::read_dir(root.join("channel-packages"))
            .unwrap()
            .count(),
        2
    );
}

#[tokio::test]
async fn channel_package_identity_rechecks_permission_before_publication() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let pool = setup(root).await;
    let (bytes, sha) = package("demo.news");
    assert_eq!(
        import_channel_package(&pool, root, bytes.clone(), "old").await,
        Err(ImportError::Stale)
    );
    assert_eq!(
        import_channel_package(&pool, root, vec![1], &sha).await,
        Err(ImportError::InvalidPackage)
    );
    assert!(!root.join("iptv").exists());
    pool.execute(
        r#"CREATE TRIGGER "Revoke" AFTER INSERT ON "ChannelPackagePending" BEGIN
           UPDATE "ConfigElement" SET "Value" = 'false' WHERE "Key" = 'addons.allow_unverified_sources';
           END"#,
    ).await.unwrap();
    assert_eq!(
        import_channel_package(&pool, root, bytes, &sha).await,
        Err(ImportError::UnknownSourcesDisabled)
    );
    assert_empty(&pool, root).await;
}

async fn assert_empty(pool: &SqlitePool, root: &Path) {
    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        r#"SELECT (SELECT COUNT(*) FROM "Channel"), (SELECT COUNT(*) FROM "ChannelPackage"),
                  (SELECT COUNT(*) FROM "GraphicsElement"), (SELECT COUNT(*) FROM "ChannelPackagePending")"#,
    ).fetch_one(pool).await.unwrap();
    assert_eq!(counts, (1, 0, 0, 0));
    assert_eq!(
        std::fs::read_dir(root.join("iptv/logos")).unwrap().count(),
        0
    );
    assert_eq!(
        std::fs::read_dir(root.join("channel-packages"))
            .unwrap()
            .count(),
        0
    );
}

#[tokio::test]
async fn channel_package_identity_recovers_after_rollback_and_restart() {
    let temp = tempfile::tempdir().unwrap();
    let root = temp.path();
    let pool = setup(root).await;
    let (bytes, sha) = package("demo.news");
    pool.execute(
        r#"CREATE TRIGGER "Failure" BEFORE INSERT ON "ChannelPackageGraphic" BEGIN
           SELECT RAISE(ABORT, 'fixture failure after writing logo');
           END"#,
    )
    .await
    .unwrap();
    assert_eq!(
        import_channel_package(&pool, root, bytes, &sha).await,
        Err(ImportError::Storage)
    );
    assert_empty(&pool, root).await;
    let orphan = format!("{}.png", uuid::Uuid::new_v4());
    let dir = root.join("iptv/logos");
    let operator_logo = dir.join(format!("{}.png", uuid::Uuid::new_v4()));
    std::fs::write(&operator_logo, LOGO).unwrap();
    std::fs::write(dir.join(&orphan), b"partial").unwrap();
    sqlx::query(r#"INSERT INTO "ChannelPackagePending" ("FileName", "ImportId", "IsLogo") VALUES (?, 'aborted', 1)"#)
        .bind(&orphan).execute(&pool).await.unwrap();
    pool.close().await;
    let pool = SqlitePool::connect_with(SqliteConnectOptions::new().filename(root.join("test.db")))
        .await
        .unwrap();
    recover_channel_package_imports(&pool, root).await.unwrap();
    recover_channel_package_imports(&pool, root).await.unwrap();
    assert!(!dir.join(&orphan).exists());
    assert_eq!(std::fs::read(operator_logo).unwrap(), LOGO);
}
