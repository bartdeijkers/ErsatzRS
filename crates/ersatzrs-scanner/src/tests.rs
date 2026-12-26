use ersatzrs_infra::local_scan::SqliteLocalScanRepository;

use super::is_scannable_for_kind;
use ersatzrs_domain::LibraryMediaKind;
use std::path::Path;
#[test]
fn local_teletext_transport_discovery_keeps_video_and_nonvideo_filters_separate() {
    use ersatzrs_domain::LibraryMediaKind;
    use std::path::Path;

    for suffix in ["ts", "TS", "mts", "m2ts", "m2t", "mpeg", "mpg"] {
        let name = format!("Synthetic.{suffix}");
        for kind in [
            LibraryMediaKind::Movies,
            LibraryMediaKind::OtherVideos,
            LibraryMediaKind::MusicVideos,
        ] {
            assert!(super::is_scannable_for_kind(Path::new(&name), kind));
            assert!(!super::is_scannable_for_kind(
                Path::new(&format!("._{name}")),
                kind
            ));
            assert!(!super::is_scannable_for_kind(
                Path::new("Synthetic.srt"),
                kind
            ));
        }
        for kind in [LibraryMediaKind::Songs, LibraryMediaKind::Images] {
            assert!(!super::is_scannable_for_kind(Path::new(&name), kind));
        }
    }
}

#[test]
fn remote_stream_work_orders_manifests_before_definitions_deterministically() {
    let temp = tempfile::tempdir().expect("remote stream root");
    let nested = temp.path().join("nested");
    std::fs::create_dir_all(&nested).expect("nested folder");
    let mut manifests = vec![
        temp.path().join("Zulu.playlist.yml"),
        nested.join("Alpha.playlist.yaml"),
    ];
    let mut definitions = vec![
        temp.path().join("000.yml"),
        nested.join("Beta.yaml"),
        nested.join("Upper.YAML"),
        temp.path().join("Mixed.YmL"),
    ];
    for name in ["ignored.txt", "ignored.yaml.bak", "._resource.yaml"] {
        std::fs::write(temp.path().join(name), b"fixture").expect("excluded fixture");
    }
    for path in manifests.iter().chain(&definitions) {
        std::fs::write(path, b"fixture").expect("remote stream fixture");
    }

    manifests.sort();
    definitions.sort();
    let expected = manifests
        .into_iter()
        .map(|path| (true, path))
        .chain(definitions.into_iter().map(|path| (false, path)))
        .collect::<Vec<_>>();
    let actual = super::collect_remote_stream_files(&temp.path().display().to_string())
        .iter()
        .map(|work| {
            (
                matches!(work, super::LocalScanWork::RemoteStreamPlaylist { .. }),
                super::work_path(work).to_owned(),
            )
        })
        .collect::<Vec<_>>();

    assert_eq!(actual, expected);
}

#[test]
fn local_scanner_classifies_extensions_by_library_kind() {
    assert!(is_scannable_for_kind(
        Path::new("/media/movie.mkv"),
        LibraryMediaKind::Movies
    ));
    assert!(is_scannable_for_kind(
        Path::new("/media/song.flac"),
        LibraryMediaKind::Songs
    ));
    assert!(is_scannable_for_kind(
        Path::new("/media/image.webp"),
        LibraryMediaKind::Images
    ));
    assert!(!is_scannable_for_kind(
        Path::new("/media/song.flac"),
        LibraryMediaKind::Movies
    ));
}

async fn remote_scan_fixture(root: &Path) -> (sqlx::SqlitePool, super::LocalScanConfig) {
    let pool = test_db().await;
    let library_path = super::LocalLibraryPath {
        id: 1,
        path: root.display().to_string(),
        media_kind: LibraryMediaKind::RemoteStreams,
    };
    seed_local_library(&pool, &library_path, "Remote Streams", 7).await;
    let config = super::LocalScanConfig {
        managed_claim: None,
        deep_scan: false,
        library_id: 1,
        ffprobe_path: "unused-definition-scan-probe".into(),
    };
    (pool, config)
}

async fn scripted_revision(pool: &sqlx::SqlitePool) -> Option<i64> {
    sqlx::query_scalar(r#"SELECT "Revision" FROM "ScriptedLibraryRevision" WHERE "LibraryId"=1"#)
        .fetch_optional(pool)
        .await
        .unwrap()
}

#[tokio::test]
async fn broken_manifest_reports_progress_and_keeps_the_last_successful_revision() {
    #[derive(Default)]
    struct Progress(std::sync::Mutex<Vec<f32>>);
    impl ersatzrs_domain::ScanProgressSink for Progress {
        fn report(&self, fraction: f32) {
            self.0.lock().unwrap().push(fraction);
        }
    }

    let root = tempfile::tempdir().unwrap();
    let (pool, config) = remote_scan_fixture(root.path()).await;
    let store = SqliteLocalScanRepository::new(pool.clone());
    super::scan_local_library(&store, &config).await.unwrap();
    let before = scripted_revision(&pool).await.unwrap();
    std::fs::write(root.path().join("Bad.playlist.yml"), "url: [").unwrap();
    std::fs::write(
        root.path().join("Valid.yml"),
        "url: https://example.test/live\nis_live: true\ntitle: Fixture\n",
    )
    .unwrap();
    let progress = Progress::default();
    let report = super::scan_local_library_with_progress(&store, &config, Some(&progress))
        .await
        .unwrap();
    assert_eq!((report.scanned_files, report.failed_files), (1, 1));
    assert!(report.issues[0].starts_with("Bad.playlist.yml:"));
    let fractions = progress.0.into_inner().unwrap();
    assert!(fractions.starts_with(&[0.0, 0.5]));
    assert_eq!(fractions.last(), Some(&1.0));
    assert_eq!(scripted_revision(&pool).await, Some(before));
}

#[tokio::test]
async fn losing_the_local_scan_lease_rolls_back_revision_and_last_scan() {
    use ersatzrs_core::repositories::{ManagedLibraryOperationRepository, ManagedLibraryScanSpec};
    use ersatzrs_domain::{ManagedLibraryOperationKind, MediaSourceKind};
    use ersatzrs_infra::repositories::SqliteManagedLibraryOperationRepository;
    use ersatzrs_time::Utc;
    let root = tempfile::tempdir().unwrap();
    let (pool, mut config) = remote_scan_fixture(root.path()).await;
    let store = SqliteLocalScanRepository::new(pool.clone());
    let operations = SqliteManagedLibraryOperationRepository(pool.clone());
    let operation = operations
        .enqueue_scan(
            ManagedLibraryOperationKind::ManualScan,
            1,
            ManagedLibraryScanSpec {
                provider: MediaSourceKind::Local,
                show_id: None,
                deep_scan: false,
            },
            false,
        )
        .await
        .unwrap()
        .unwrap();
    config.managed_claim = Some(
        operations
            .claim_operation(operation.id, Utc::now())
            .await
            .unwrap()
            .unwrap(),
    );
    let last_scan = || {
        sqlx::query_scalar::<_, Option<String>>(r#"SELECT "LastScan" FROM "Library" WHERE "Id"=1"#)
            .fetch_one(&pool)
    };
    let before = last_scan().await.unwrap();
    // Simulate expiry after the last file check but before the success receipt commits.
    sqlx::query(r#"CREATE TRIGGER expire_local_scan AFTER INSERT ON "ScriptedLibraryRevision"
        BEGIN UPDATE "ManagedLibraryLease" SET "LeaseExpiresAt" = '2000-01-01' WHERE "LibraryId"=NEW."LibraryId"; END"#)
        .execute(&pool).await.unwrap();
    let error = super::scan_local_library(&store, &config)
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        super::ScannerError::Repository(ersatzrs_core::repositories::RepositoryError::Conflict(_))
    ));
    assert_eq!(scripted_revision(&pool).await, None);
    assert_eq!(last_scan().await.unwrap(), before);
    sqlx::query("DROP TRIGGER expire_local_scan")
        .execute(&pool)
        .await
        .unwrap();
    super::scan_local_library(&store, &config).await.unwrap();
    assert_eq!(scripted_revision(&pool).await, Some(1));
    assert_ne!(last_scan().await.unwrap(), before);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Follow the same tracks through removal and restoration.
async fn remote_stream_subtitle_sidecars_reconcile_idempotently_after_removal_and_restore() {
    let root = tempfile::tempdir().unwrap();
    let yaml = root.path().join("Fixture.yml");
    let english = root.path().join("Fixture.en.srt");
    let dutch = root.path().join("Fixture.nl.vtt");
    std::fs::write(
        &yaml,
        "url: https://example.test/live\nis_live: true\ntitle: Fixture\n",
    )
    .unwrap();
    std::fs::write(&english, "1\n00:00:00,000 --> 00:00:01,000\nEnglish\n").unwrap();
    let dutch_bytes = "WEBVTT\n\n00:00.000 --> 00:01.000\nNederlands\n";
    std::fs::write(&dutch, dutch_bytes).unwrap();
    std::fs::write(root.path().join("Unrelated.fr.srt"), "unrelated").unwrap();
    let (pool, config) = remote_scan_fixture(root.path()).await;
    let report = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .unwrap();
    assert_eq!(report.failed_files, 0, "{:?}", report.issues);
    let identity = remote_stream_subtitle_fixture_identity(&pool).await;
    // An unprobed rescan must retain an earlier probe's embedded track.
    sqlx::query(r#"INSERT INTO "MediaStream" (
            "MediaVersionId", "Index", "MediaStreamKind", "Codec", "Language", "Title", "Default", "Forced", "Channels"
        ) VALUES (?, 5, 3, 'subrip', 'deu', 'Embedded', 0, 1, 0)"#)
            .bind(identity.1).execute(&pool).await.unwrap();
    let mut baseline = Vec::new();
    for phase in 0..4 {
        if phase == 2 {
            std::fs::remove_file(&dutch).unwrap();
        } else if phase == 3 {
            // Model recovery restoring the previous candidate's sidecar.
            std::fs::write(&dutch, dutch_bytes).unwrap();
        }
        let report =
            super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
                .await
                .unwrap();
        assert_eq!(report.failed_files, 0, "{:?}", report.issues);
        let rows: Vec<(i64, String, Option<String>, String, i32)> = sqlx::query_as(
                r#"SELECT "Id", "Language", "Path", "Codec", "SubtitleKind"
                   FROM "Subtitle" WHERE "RemoteStreamMetadataId" = ? ORDER BY "SubtitleKind", "Codec""#,
            )
            .bind(identity.2)
            .fetch_all(&pool)
            .await
            .unwrap();
        assert_eq!(
            rows.iter().map(|row| row.1.as_str()).collect::<Vec<_>>(),
            if phase == 2 {
                vec!["deu", "eng"]
            } else {
                vec!["deu", "eng", "dut"]
            }
        );
        assert_eq!(rows[0].3, "subrip");
        assert_eq!(rows[0].4, 0);
        assert_eq!(rows[1].2.as_deref(), english.to_str());
        assert_eq!(rows[1].3, "subrip");
        assert_eq!(rows[1].4, 1);
        if phase != 2 {
            assert_eq!(rows[2].2.as_deref(), dutch.to_str());
            assert_eq!(rows[2].3, "webvtt");
        }
        if phase == 0 {
            baseline = rows;
        } else if phase == 1 {
            assert_eq!(rows, baseline, "rescans must not recreate subtitle rows");
        } else {
            assert_eq!(rows[..2], baseline[..2], "unaffected tracks stay stable");
        }
        assert_eq!(
            remote_stream_subtitle_fixture_identity(&pool).await,
            identity
        );
    }
}

async fn remote_stream_subtitle_fixture_identity(pool: &sqlx::SqlitePool) -> (i64, i64, i64) {
    sqlx::query_as(
            r#"SELECT "stream"."Id", "version"."Id", "metadata"."Id"
               FROM "RemoteStream" AS "stream"
               JOIN "MediaVersion" AS "version" ON "version"."RemoteStreamId" = "stream"."Id"
               JOIN "RemoteStreamMetadata" AS "metadata" ON "metadata"."RemoteStreamId" = "stream"."Id""#,
        ).fetch_one(pool).await.unwrap()
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Verify all metadata and error isolation for a single mixed scan.
async fn remote_stream_scan_persists_definition_metadata_and_continues_after_invalid_yaml() {
    use sqlx::Row;
    use tempfile::TempDir;

    let temp = TempDir::new().expect("temp dir");
    let news = temp.path().join("News");
    std::fs::create_dir_all(&news).expect("news dir");
    let definition_path = news.join("Example.yaml");
    std::fs::write(
        &definition_path,
        r"
url: https://example.test/live.m3u8
is_live: true
duration: 01:02:03
fallback_query: tag:backup
title: Example Live
plot: Example plot
year: 2024
release_date: 2024-03-17T21:15:00+01:00
content_rating: example:12
genres: [Magazine]
tags: [Television]
collection: Example collection
people:
  - name: Example Presenter
    role: presenter
  - name: Example Director
    role: director
producers: [Example Productions]
original_broadcasters: [Original Network]
broadcasters: [Current Network]
",
    )
    .expect("definition");
    std::fs::write(news.join("Example.jpg"), b"artwork").expect("artwork");
    std::fs::write(
        temp.path().join("Broken.yml"),
        "is_live: false\nduration: invalid",
    )
    .expect("broken definition");

    let pool = test_db().await;
    let library_path = super::LocalLibraryPath {
        id: 1,
        path: temp.path().display().to_string(),
        media_kind: LibraryMediaKind::RemoteStreams,
    };
    seed_local_library(&pool, &library_path, "Remote Streams", 7).await;

    let report = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "ffprobe-unused-for-definition-scan".to_owned(),
        },
    )
    .await
    .expect("scan");
    assert_eq!(report.scanned_files, 1);
    assert_eq!(report.failed_files, 1);
    assert_eq!(report.issues.len(), 1);
    assert!(report.issues[0].starts_with("Broken.yml:"));

    let row = sqlx::query(
            r#"SELECT rs."Url", rs."AddonId", rs."Script", rs."Duration", rs."FallbackQuery", rs."IsLive",
                      rsm."Title", rsm."Plot", rsm."Year", rsm."ReleaseDate",
                      rsm."ContentRating", rsm."CollectionName",
                      rsm."OriginalBroadcasters", rsm."Broadcasters",
                      mv."Duration" AS "VersionDuration", mf."Path"
               FROM "RemoteStream" rs
               JOIN "RemoteStreamMetadata" rsm ON rsm."RemoteStreamId" = rs."Id"
               JOIN "MediaVersion" mv ON mv."RemoteStreamId" = rs."Id"
               JOIN "MediaFile" mf ON mf."MediaVersionId" = mv."Id""#,
        )
        .fetch_one(&pool)
        .await
        .expect("remote stream row");
    assert_eq!(
        row.get::<Option<String>, _>("Url").as_deref(),
        Some("https://example.test/live.m3u8")
    );
    assert_eq!(row.get::<Option<String>, _>("AddonId"), None);
    assert_eq!(row.get::<Option<String>, _>("Script"), None);
    assert_eq!(
        row.get::<Option<String>, _>("Duration").as_deref(),
        Some("01:02:03")
    );
    assert_eq!(
        row.get::<Option<String>, _>("FallbackQuery").as_deref(),
        Some("tag:backup")
    );
    assert_eq!(row.get::<i64, _>("IsLive"), 1);
    assert_eq!(
        row.get::<Option<String>, _>("Title").as_deref(),
        Some("Example Live")
    );
    assert_eq!(
        row.get::<Option<String>, _>("Plot").as_deref(),
        Some("Example plot")
    );
    assert_eq!(row.get::<Option<i32>, _>("Year"), Some(2024));
    assert_eq!(
        row.get::<Option<String>, _>("ReleaseDate").as_deref(),
        Some("2024-03-17T21:15:00+01:00")
    );
    assert_eq!(
        row.get::<Option<String>, _>("ContentRating").as_deref(),
        Some("example:12")
    );
    assert_eq!(
        row.get::<Option<String>, _>("CollectionName").as_deref(),
        Some("Example collection")
    );
    assert_eq!(
        row.get::<Option<String>, _>("OriginalBroadcasters")
            .as_deref(),
        Some(r#"["Original Network"]"#)
    );
    assert_eq!(
        row.get::<Option<String>, _>("Broadcasters").as_deref(),
        Some(r#"["Current Network"]"#)
    );
    assert_eq!(row.get::<String, _>("VersionDuration"), "01:02:03");
    assert_eq!(
        row.get::<String, _>("Path"),
        definition_path.display().to_string()
    );

    let tags = sqlx::query_scalar::<_, String>(r#"SELECT "Name" FROM "Tag" ORDER BY "Name""#)
        .fetch_all(&pool)
        .await
        .expect("tags");
    assert!(tags.contains(&"News".to_owned()));
    assert!(tags.contains(&"Television".to_owned()));
    assert!(tags.contains(&"Example collection".to_owned()));
    assert!(tags.contains(
        &temp
            .path()
            .file_name()
            .and_then(|name| name.to_str())
            .expect("root folder name")
            .to_owned()
    ));
    assert_eq!(
        sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "Artwork""#)
            .fetch_one(&pool)
            .await
            .expect("artwork count"),
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, Vec<u8>>(
            r#"SELECT CAST(GROUP_CONCAT("Name", '|') AS BLOB)
                   FROM (SELECT "Name" FROM "Genre" ORDER BY "Name")"#,
        )
        .fetch_one(&pool)
        .await
        .expect("genres"),
        b"Magazine"
    );
    let people = sqlx::query(r#"SELECT "Name", "Role" FROM "Actor" ORDER BY "Order", "Id""#)
        .fetch_all(&pool)
        .await
        .expect("people");
    assert_eq!(
        people
            .iter()
            .map(|row| (row.get::<String, _>("Name"), row.get::<String, _>("Role")))
            .collect::<Vec<_>>(),
        [
            ("Example Presenter".to_owned(), "presenter".to_owned()),
            ("Example Director".to_owned(), "director".to_owned()),
            ("Example Productions".to_owned(), "producer".to_owned()),
        ]
    );

    let media_item_id = sqlx::query_scalar::<_, i64>(
        r#"SELECT mi."Id"
               FROM "MediaItem" mi
               JOIN "RemoteStream" rs ON rs."Id" = mi."Id""#,
    )
    .fetch_one(&pool)
    .await
    .expect("remote stream media item id");
    let repository =
        ersatzrs_infra::repositories::SqliteSchedulingContentRepository::new(pool.clone());
    for query in [
        "actor:\"Example Presenter\"",
        "genre:Magazine",
        "studio:\"Current Network\"",
        "tag:Television",
        "tag:\"Example collection\"",
    ] {
        assert_eq!(search_ids(&repository, query).await, vec![media_item_id]);
    }

    std::fs::write(&definition_path, "is_live: false\n").expect("invalidate definition");
    let second_report = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "ffprobe-unused-for-definition-scan".to_owned(),
        },
    )
    .await
    .expect("second scan");
    assert_eq!(second_report.failed_files, 2);
    assert_eq!(
        sqlx::query_scalar::<_, i64>(
            r#"SELECT "State"
                   FROM "MediaItem"
                   JOIN "RemoteStream" ON "RemoteStream"."Id" = "MediaItem"."Id""#,
        )
        .fetch_one(&pool)
        .await
        .expect("remote stream state"),
        1
    );
}

async fn search_ids(
    repository: &ersatzrs_infra::repositories::SqliteSchedulingContentRepository,
    query: &str,
) -> Vec<i64> {
    let (hits, _, _) = repository
        .search_documents_page(query, 0, 0)
        .await
        .expect("search page");
    hits.into_iter()
        .map(|ersatzrs_core::search::SearchDocument { media_item_id, .. }| media_item_id)
        .collect()
}

async fn test_db() -> sqlx::SqlitePool {
    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::Executor;

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("connect sqlite");
    pool.execute("PRAGMA foreign_keys = ON")
        .await
        .expect("foreign keys");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrate");
    pool
}

async fn file_test_db(path: &Path) -> sqlx::SqlitePool {
    use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
    use sqlx::Executor;
    use std::time::Duration as StdDuration;

    let database_url = format!("sqlite:{}", path.display());
    let options = database_url
        .parse::<SqliteConnectOptions>()
        .expect("sqlite options")
        .create_if_missing(true)
        .foreign_keys(true)
        .busy_timeout(StdDuration::from_secs(5));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("connect file-backed sqlite");
    pool.execute("PRAGMA foreign_keys = ON")
        .await
        .expect("foreign keys");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrate");
    pool
}

#[allow(clippy::too_many_lines)] // Prepare the provider package and its matching library and journal together.
async fn seed_managed_remote_stream_playlist(
    pool: &sqlx::SqlitePool,
    library_root: &Path,
    package_root: &Path,
) {
    use sqlx::Executor;

    const ADDON_ID: &str = "org.ersatzrs.addon.fixture";
    std::fs::create_dir_all(library_root).expect("remote stream library root");
    std::fs::create_dir_all(package_root).expect("fixture add-on package");
    std::fs::write(package_root.join("fixture.bin"), b"not executed")
        .expect("fixture add-on entrypoint");
    let manifest_path = library_root.join("Fixture.playlist.yml");
    std::fs::write(
        &manifest_path,
        format!(
            r"name: Fixture
url: https://example.test/playlist
addon: {ADDON_ID}
sync:
  interval: 24h
  max_items: 10
  order: upstream
  on_removed: trash
create_playlist: true
",
        ),
    )
    .expect("playlist manifest");

    let library_path = super::LocalLibraryPath {
        id: 1,
        path: library_root.display().to_string(),
        media_kind: LibraryMediaKind::RemoteStreams,
    };
    seed_local_library(pool, &library_path, "Remote Streams", 7).await;

    let addon_manifest = serde_json::json!({
        "manifest_version": 1,
        "id": ADDON_ID,
        "version": "1.0.0",
        "name": {"en-US": "Fixture"},
        "summary": {"en-US": "Fixture playlist add-on"},
        "license": "GPL-3.0-or-later",
        "source_url": "https://example.test/source",
        "host_version": "*",
        "capabilities": [
            {"id": "addon.check.v1"},
            {"id": "remote-stream.list.v4"},
            {"id": "remote-stream.play.v1"}
        ],
        "entrypoints": {
            "any": {"path": "fixture.bin", "kind": "native"}
        },
        "permissions": {},
        "settings": [],
        "panels": []
    });
    let content_sha256 = ersatzrs_infra::addons::calculate_addon_content_sha256(package_root)
        .await
        .expect("fixture add-on hash");
    let now = ersatzrs_time::Utc::now().to_rfc3339();
    sqlx::query(
        r#"INSERT INTO "AddonInstallation" (
                   "AddonId", "RepositoryId", "Version", "Enabled", "PackageSha256",
                   "ContentSha256", "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt"
               ) VALUES (?, NULL, '1.0.0', 1, ?, ?, ?, ?, ?, ?)"#,
    )
    .bind(ADDON_ID)
    .bind("a".repeat(64))
    .bind(content_sha256)
    .bind(addon_manifest.to_string())
    .bind(package_root.to_string_lossy().into_owned())
    .bind(&now)
    .bind(&now)
    .execute(pool)
    .await
    .expect("fixture add-on installation");
    // A staged publication owns a journal even when it has no playback
    // selections; an absent journal must remain a production error.
    let publication_journal = serde_json::json!({
        "previous_review_state": ersatzrs_domain::AddonMediaListReviewState::Ready,
        "previous_presentation_kind": ersatzrs_domain::AddonMediaListPresentationKind::RemoteStreams,
        "previous_items": [],
        "previous_playlist": null
    });
    sqlx::query(
        r#"INSERT INTO "AddonMediaList" (
                   "Id", "AddonId", "ProviderId", "SourceUrl", "Name",
                   "ContentKindOverride", "ReviewState", "PublicationJournalJson"
               ) VALUES (
                   50, 'org.ersatzrs.addon.fixture', 'fixture/list',
                   'https://example.test/playlist', 'Fixture', 0, 3, ?
               )"#,
    )
    .bind(publication_journal.to_string())
    .execute(pool)
    .await
    .expect("managed add-on list");
    sqlx::query(
        r#"INSERT INTO "AddonMediaListLibrary" (
                   "AddonMediaListId", "LibraryId", "FolderName", "ManifestPath"
               ) VALUES (50, 1, 'Fixture', ?)"#,
    )
    .bind(manifest_path.to_string_lossy().into_owned())
    .execute(pool)
    .await
    .expect("managed add-on list library");
    pool.execute(
        r#"INSERT INTO "AddonMediaListItem" (
                   "AddonMediaListId", "ProviderId", "DisplayTitle", "Kind", "Rank",
                   "Title", "SourceUrl", "DurationSeconds", "Published",
                   "ProviderMetadataJson", "ContentKind", "PublishedLiveness"
               ) VALUES (
                   50, 'one', 'OldMatch', 4, 0, 'OldMatch',
                   'https://example.test/one', 60, 1, '{"title":"OldMatch"}', 4, 1
               )"#,
    )
    .await
    .expect("published add-on list item");
}

#[tokio::test]
async fn remote_stream_incompatible_addon_preserves_items_and_rescan_recovers_trash() {
    let temp = tempfile::tempdir().expect("fixture");
    let root = temp.path().join("library");
    let pool = test_db().await;
    seed_managed_remote_stream_playlist(&pool, &root, &temp.path().join("addon")).await;
    let config = super::LocalScanConfig {
        library_id: 1,
        ffprobe_path: "unused-ffprobe".to_owned(),
        deep_scan: false,
        managed_claim: None,
    };
    let first = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .unwrap();
    assert_eq!(first.failed_files, 0, "{:?}", first.issues);

    let registration = || {
        sqlx::query_as::<_, (i64, i64)>(
            r#"SELECT mi."Id", mi."State" FROM "MediaItem" mi
                   JOIN "RemoteStream" rs ON rs."Id" = mi."Id""#,
        )
        .fetch_all(&pool)
    };
    let initial = registration().await.unwrap();
    assert_eq!(initial.len(), 1);
    assert_eq!(initial[0].1, 0);

    let set_host_range = |range| {
        sqlx::query(
            r#"UPDATE "AddonInstallation"
                   SET "ManifestJson" = json_set("ManifestJson", '$.host_version', ?)"#,
        )
        .bind(range)
        .execute(&pool)
    };
    set_host_range("<0.1.0").await.unwrap();
    let failed = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .unwrap();
    assert!(
        failed
            .issues
            .iter()
            .any(|issue| issue.contains("OldMatch-one.yml") && issue.contains("incompatible")),
        "{:?}",
        failed.issues
    );
    assert_eq!(registration().await.unwrap(), initial);

    // An absent definition still belongs in Trash. Restoring it exercises
    // the same state transition as a rescan of a false legacy Trash entry.
    // Take the list manifest offline too so it cannot regenerate the file.
    let manifest = root.join("Fixture.playlist.yml");
    let saved_manifest = temp.path().join("saved.playlist.yml");
    std::fs::rename(&manifest, &saved_manifest).unwrap();
    let definition = root.join("Fixture/OldMatch-one.yml");
    let saved = temp.path().join("saved.yml");
    std::fs::rename(&definition, &saved).unwrap();
    super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .unwrap();
    assert_eq!(registration().await.unwrap(), [(initial[0].0, 1)]);

    std::fs::rename(saved, definition).unwrap();
    std::fs::rename(saved_manifest, manifest).unwrap();
    set_host_range("*").await.unwrap();
    let recovered =
        super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
            .await
            .unwrap();
    assert_eq!(recovered.failed_files, 0, "{:?}", recovered.issues);
    assert_eq!(registration().await.unwrap(), initial);
}

#[tokio::test]
async fn playlist_publication_failure_marks_resolution_and_replays_on_restart() {
    use ersatzrs_domain::ScanPlayoutRefreshReason;
    use sqlx::Row as _;

    let temp = tempfile::tempdir().expect("playlist fixture");
    let library_root = temp.path().join("remote-streams");
    let package_root = temp.path().join("addon-package");
    let pool = test_db().await;
    seed_managed_remote_stream_playlist(&pool, &library_root, &package_root).await;
    let managed_folder = library_root.join("Fixture");
    std::fs::create_dir_all(&managed_folder).expect("managed folder");
    let blocked_nfo = managed_folder.join("OldMatch-one.nfo");
    std::fs::create_dir(&blocked_nfo).expect("NFO publication blocker");

    let failed = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("failed file is reported without aborting the library scan");
    assert_eq!(failed.failed_files, 1, "issues: {:?}", failed.issues);
    let failed_resolution = sqlx::query(
        r#"SELECT "Generation", "State", "Reason", "Diagnostic"
               FROM "ScanRefreshResolution" WHERE "LibraryId" = 1"#,
    )
    .fetch_one(&pool)
    .await
    .expect("failed refresh resolution");
    assert_eq!(failed_resolution.get::<i64, _>("Generation"), 1);
    assert_eq!(failed_resolution.get::<i64, _>("State"), 2);
    assert_eq!(
        failed_resolution.get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipMixed.as_str()
    );
    assert!(failed_resolution
        .get::<Option<String>, _>("Diagnostic")
        .is_some());
    assert!(!managed_folder.join("OldMatch-one.yml").is_file());

    std::fs::remove_dir(&blocked_nfo).expect("remove NFO publication blocker");
    let replayed = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("restart replay");
    assert_eq!(replayed.failed_files, 0, "issues: {:?}", replayed.issues);
    assert!(managed_folder.join("OldMatch-one.yml").is_file());
    assert!(blocked_nfo.is_file());
    let replayed_resolution = sqlx::query(
        r#"SELECT "Generation", "State", "Reason", "Diagnostic"
               FROM "ScanRefreshResolution" WHERE "LibraryId" = 1"#,
    )
    .fetch_one(&pool)
    .await
    .expect("replayed refresh resolution");
    assert_eq!(replayed_resolution.get::<i64, _>("Generation"), 2);
    assert_eq!(replayed_resolution.get::<i64, _>("State"), 1);
    assert_eq!(
        replayed_resolution.get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipAdded.as_str()
    );
    assert!(replayed_resolution
        .get::<Option<String>, _>("Diagnostic")
        .is_none());
    let intent_count: i64 =
        sqlx::query_scalar(r#"SELECT COUNT(*) FROM "ScanPlayoutRefreshIntent""#)
            .fetch_one(&pool)
            .await
            .expect("refresh intent count");
    assert_eq!(intent_count, 0);
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Compare pre-crash and reopened state using one durable database.
async fn playlist_crash_after_database_commit_replays_without_losing_intent() {
    use super::{LocalLibraryPath, PlaylistSyncBoundary};
    use ersatzrs_domain::ScanPlayoutRefreshReason;
    use sqlx::{Executor, Row as _};

    let temp = tempfile::tempdir().expect("playlist fixture");
    let library_root = temp.path().join("remote-streams");
    let package_root = temp.path().join("addon-package");
    let database_path = temp.path().join("scan-refresh.db");
    let manifest_path = library_root.join("Fixture.playlist.yml");
    let managed_folder = library_root.join("Fixture");
    let sidecar_path = managed_folder.join(".ersatzrs-playlist.json");
    let library_path = LocalLibraryPath {
        id: 1,
        path: library_root.display().to_string(),
        media_kind: LibraryMediaKind::RemoteStreams,
    };
    let pool = file_test_db(&database_path).await;
    seed_managed_remote_stream_playlist(&pool, &library_root, &package_root).await;

    let baseline = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("initial playlist scan");
    assert_eq!(baseline.failed_files, 0, "issues: {:?}", baseline.issues);
    let baseline_sidecar = std::fs::read(&sidecar_path).expect("baseline sidecar");
    let playlist_id: i64 = sqlx::query_scalar(
        r#"SELECT "Id" FROM "Playlist"
               WHERE "ManagedSource" LIKE 'remote-stream-playlist:v1:1:%'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("managed playlist");

    pool.execute("PRAGMA foreign_keys = OFF")
        .await
        .expect("disable fixture foreign keys");
    sqlx::query(
        r#"INSERT INTO "ProgramSchedule" (
                   "Id", "FixedStartTimeBehavior", "KeepMultiPartEpisodesTogether", "Name",
                   "RandomStartPoint", "ShuffleScheduleItems", "TreatCollectionsAsShows"
               ) VALUES (70, 0, 0, 'Managed playlist schedule', 0, 0, 0);
               INSERT INTO "ProgramScheduleItem" (
                   "Id", "CollectionType", "FillWithGroupMode", "GuideMode", "Index",
                   "MarathonGroupBy", "MarathonShuffleGroups", "MarathonShuffleItems",
                   "PlaybackOrder", "ProgramScheduleId", "PlaylistId"
               ) VALUES (71, 6, 0, 0, 0, 0, 0, 0, 0, 70, ?);
               INSERT INTO "Playout" (
                   "Id", "ChannelId", "ProgramScheduleId", "ScheduleKind", "Seed"
               ) VALUES (80, 80, 70, 1, 123)"#,
    )
    .bind(playlist_id)
    .execute(&pool)
    .await
    .expect("classic managed-playlist dependency");
    pool.execute(
        r#"INSERT INTO "AddonMediaListItem" (
                   "AddonMediaListId", "ProviderId", "DisplayTitle", "Kind", "Rank",
                   "Title", "SourceUrl", "DurationSeconds", "Published",
                   "ProviderMetadataJson", "ContentKind", "PublishedLiveness"
               ) VALUES (
                   50, 'two', 'Second', 4, 1, 'Second',
                   'https://example.test/two', 60, 1, '{"title":"Second"}', 4, 1
               )"#,
    )
    .await
    .expect("second published add-on list item");

    let interrupted = super::synchronize_remote_stream_playlist_to_boundary(
        &SqliteLocalScanRepository::new(pool.clone()),
        1,
        &library_path,
        &manifest_path,
        "unused-ffprobe",
        PlaylistSyncBoundary::DatabaseCommitted,
        None,
    )
    .await
    .expect("commit database boundary before simulated crash");
    assert_eq!(interrupted.len(), 1);
    assert_eq!(interrupted[0].playout_id, 80);
    assert_eq!(
        interrupted[0].reason,
        ScanPlayoutRefreshReason::RemoteStreamMembershipAdded
    );
    assert_eq!(
        std::fs::read(&sidecar_path).expect("unpublished sidecar"),
        baseline_sidecar,
        "the ownership sidecar must not move at the database boundary"
    );
    assert!(managed_folder.join("Second-two.yml").is_file());
    let committed_playlist_items: i64 =
        sqlx::query_scalar(r#"SELECT COUNT(*) FROM "PlaylistItem" WHERE "PlaylistId" = ?"#)
            .bind(playlist_id)
            .fetch_one(&pool)
            .await
            .expect("committed playlist items");
    assert_eq!(committed_playlist_items, 2);
    let resolution = sqlx::query(
        r#"SELECT "Generation", "State" FROM "ScanRefreshResolution"
               WHERE "LibraryId" = 1"#,
    )
    .fetch_one(&pool)
    .await
    .expect("unresolved database boundary");
    assert_eq!(resolution.get::<i64, _>("Generation"), 2);
    assert_eq!(resolution.get::<i64, _>("State"), 0);
    let committed_intent = sqlx::query(
        r#"SELECT "PlayoutId", "LibraryId", "Generation", "State", "Reason"
               FROM "ScanPlayoutRefreshIntent""#,
    )
    .fetch_one(&pool)
    .await
    .expect("committed refresh intent");
    assert_eq!(committed_intent.get::<i64, _>("PlayoutId"), 80);
    assert_eq!(committed_intent.get::<Option<i64>, _>("LibraryId"), Some(1));
    assert_eq!(committed_intent.get::<i64, _>("Generation"), 1);
    assert_eq!(committed_intent.get::<i64, _>("State"), 0);
    assert_eq!(
        committed_intent.get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipAdded.as_str()
    );

    pool.close().await;
    drop(pool);
    let reopened = file_test_db(&database_path).await;
    let recoverable = ersatzrs_infra::scan_refresh::interrupted_resolutions(&reopened)
        .await
        .expect("load interrupted resolution after restart");
    assert_eq!(recoverable.len(), 1);
    assert_eq!(recoverable[0].library_id, 1);
    assert_eq!(recoverable[0].generation, 2);

    let replayed = super::synchronize_remote_stream_playlist(
        &SqliteLocalScanRepository::new(reopened.clone()),
        1,
        &library_path,
        &manifest_path,
        "unused-ffprobe",
    )
    .await
    .expect("replay and publish interrupted boundary");
    assert_eq!(replayed.len(), 1);
    assert_eq!(replayed[0].playout_id, 80);
    ersatzrs_infra::scan_refresh::complete_interrupted_replay(
        &reopened,
        recoverable[0].library_id,
        recoverable[0].generation,
    )
    .await
    .expect("acknowledge replayed interrupted generation");

    let published_sidecar = std::fs::read(&sidecar_path).expect("published replay sidecar");
    assert_ne!(published_sidecar, baseline_sidecar);
    let published_state: serde_json::Value =
        serde_json::from_slice(&published_sidecar).expect("parse published replay sidecar");
    assert!(published_state["entries"]
        .as_array()
        .expect("sidecar entries")
        .iter()
        .any(|entry| entry["provider_id"] == "two"));
    let completed = sqlx::query(
        r#"SELECT "Generation", "State", "Reason", "Diagnostic"
               FROM "ScanRefreshResolution" WHERE "LibraryId" = 1"#,
    )
    .fetch_one(&reopened)
    .await
    .expect("completed replay resolution");
    assert_eq!(completed.get::<i64, _>("Generation"), 3);
    assert_eq!(completed.get::<i64, _>("State"), 1);
    assert_eq!(
        completed.get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipAdded.as_str()
    );
    assert!(completed.get::<Option<String>, _>("Diagnostic").is_none());
    let replayed_intents = sqlx::query(
        r#"SELECT "PlayoutId", "LibraryId", "Generation", "State", "Reason"
               FROM "ScanPlayoutRefreshIntent" ORDER BY "PlayoutId""#,
    )
    .fetch_all(&reopened)
    .await
    .expect("replayed refresh intents");
    assert_eq!(replayed_intents.len(), 1);
    assert_eq!(replayed_intents[0].get::<i64, _>("PlayoutId"), 80);
    assert_eq!(
        replayed_intents[0].get::<Option<i64>, _>("LibraryId"),
        Some(1)
    );
    assert_eq!(replayed_intents[0].get::<i64, _>("Generation"), 2);
    assert_eq!(replayed_intents[0].get::<i64, _>("State"), 0);
    assert_eq!(
        replayed_intents[0].get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipAdded.as_str()
    );
}

#[tokio::test]
async fn successful_manifest_removal_does_not_scan_stale_queued_definitions() {
    use sqlx::Executor;

    let temp = tempfile::tempdir().expect("playlist fixture");
    let library_root = temp.path().join("remote-streams");
    let package_root = temp.path().join("addon-package");
    let pool = test_db().await;
    seed_managed_remote_stream_playlist(&pool, &library_root, &package_root).await;
    pool.execute(
        r#"INSERT INTO "AddonMediaListItem" (
            "AddonMediaListId", "ProviderId", "DisplayTitle", "Kind", "Rank",
            "Title", "SourceUrl", "DurationSeconds", "Published",
            "ProviderMetadataJson", "ContentKind", "PublishedLiveness"
        ) VALUES (50, 'two', 'Second', 4, 1, 'Second',
            'https://example.test/two', 60, 1, '{"title":"Second"}', 4, 1)"#,
    )
    .await
    .expect("second published item");
    let config = super::LocalScanConfig {
        managed_claim: None,
        deep_scan: false,
        library_id: 1,
        ffprobe_path: "unused-ffprobe".to_owned(),
    };
    let first = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .expect("initial scan");
    assert_eq!(first.failed_files, 0, "{:?}", first.issues);
    let removed = library_root.join("Fixture/Second-two.yml");
    assert!(removed.is_file());
    pool.execute(
        r#"UPDATE "AddonMediaListItem" SET "Published"=0
            WHERE "AddonMediaListId"=50 AND "ProviderId"='two'"#,
    )
    .await
    .expect("stage exclusion");
    let second = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .expect("republish subset");
    assert_eq!(second.failed_files, 0, "{:?}", second.issues);
    assert!(!removed.exists());
    let count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "PlaylistItem" AS "pi"
            JOIN "Playlist" AS "p" ON "p"."Id"="pi"."PlaylistId"
            WHERE "p"."ManagedSource" LIKE 'remote-stream-playlist:v1:1:%'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("published membership");
    assert_eq!(count, 1);

    // A successful manifest never suppresses an unrelated broken definition.
    let standalone = library_root.join("broken.yml");
    std::fs::write(&standalone, b"[").expect("invalid standalone definition");
    let third = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .expect("scan standalone error");
    assert_eq!(third.failed_files, 1, "{:?}", third.issues);
    assert!(third.issues[0].contains("broken.yml"));

    // A failed manifest confers no handled-path exemption on its definitions.
    std::fs::write(library_root.join("Fixture.playlist.yml"), b"[").expect("invalid manifest");
    std::fs::write(library_root.join("Fixture/OldMatch-one.yml"), b"[")
        .expect("invalid previously managed definition");
    let failed = super::scan_local_library(&SqliteLocalScanRepository::new(pool.clone()), &config)
        .await
        .expect("scan manifest error");
    assert_eq!(failed.failed_files, 3, "{:?}", failed.issues);
    assert!(failed.issues.iter().any(|issue| issue.contains("one.yml")));
    assert!(failed
        .issues
        .iter()
        .any(|issue| issue.contains("Fixture.playlist.yml")));
}

#[tokio::test]
#[allow(clippy::too_many_lines)] // Observe the old search match and the refresh intent across the same rescan.
async fn manifest_first_preserves_old_search_match_for_invalidation() {
    use ersatzrs_domain::ScanPlayoutRefreshReason;
    use sqlx::{Executor, Row as _};

    let temp = tempfile::tempdir().expect("playlist fixture");
    let library_root = temp.path().join("remote-streams");
    let package_root = temp.path().join("addon-package");
    let pool = test_db().await;
    seed_managed_remote_stream_playlist(&pool, &library_root, &package_root).await;

    let first = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("initial playlist scan");
    assert_eq!(first.failed_files, 0, "issues: {:?}", first.issues);
    sqlx::query(r#"UPDATE "AddonMediaList" SET "ReviewState" = 2 WHERE "Id" = 50"#)
        .execute(&pool)
        .await
        .expect("finish staged publication");

    let nfo_path = library_root.join("Fixture").join("OldMatch-one.nfo");
    let old_nfo = std::fs::read_to_string(&nfo_path).expect("generated NFO");
    let new_nfo = old_nfo.replace("<title>OldMatch</title>", "<title>NewMatch</title>");
    assert_ne!(new_nfo, old_nfo);
    std::fs::write(&nfo_path, new_nfo).expect("interrupted-generation NFO");

    let work = super::collect_remote_stream_files(&library_root.display().to_string());
    assert_eq!(work.len(), 2);
    assert!(matches!(
        &work[0],
        super::LocalScanWork::RemoteStreamPlaylist { .. }
    ));
    assert!(matches!(
        &work[1],
        super::LocalScanWork::RemoteStream { .. }
    ));

    pool.execute("PRAGMA foreign_keys = OFF")
        .await
        .expect("disable fixture foreign keys");
    pool.execute(
        r#"INSERT INTO "ProgramSchedule" (
                   "Id", "FixedStartTimeBehavior", "KeepMultiPartEpisodesTogether", "Name",
                   "RandomStartPoint", "ShuffleScheduleItems", "TreatCollectionsAsShows"
               ) VALUES (70, 0, 0, 'Old metadata search', 0, 0, 0);
               INSERT INTO "ProgramScheduleItem" (
                   "Id", "CollectionType", "FillWithGroupMode", "GuideMode", "Index",
                   "MarathonGroupBy", "MarathonShuffleGroups", "MarathonShuffleItems",
                   "PlaybackOrder", "ProgramScheduleId", "SearchQuery"
               ) VALUES (71, 9, 0, 0, 0, 0, 0, 0, 0, 70, 'title = OldMatch');
               INSERT INTO "Playout" (
                   "Id", "ChannelId", "ProgramScheduleId", "ScheduleKind", "Seed"
               ) VALUES (80, 80, 70, 1, 123)"#,
    )
    .await
    .expect("classic search dependency");

    let rescanned = super::scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &super::LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("manifest-first rescan");
    assert_eq!(rescanned.failed_files, 0, "issues: {:?}", rescanned.issues);
    assert_eq!(rescanned.playout_refreshes.len(), 1);
    assert_eq!(rescanned.playout_refreshes[0].playout_id, 80);
    assert_eq!(
        rescanned.playout_refreshes[0].reason,
        ScanPlayoutRefreshReason::RemoteStreamMembershipReplaced
    );
    let persisted_title: String = sqlx::query_scalar(
        r#"SELECT "Title" FROM "RemoteStreamMetadata" WHERE "RemoteStreamId" = (
                   SELECT "Id" FROM "RemoteStream" WHERE "ProviderId" = 'one'
               )"#,
    )
    .fetch_one(&pool)
    .await
    .expect("rescanned metadata");
    assert_eq!(persisted_title, "NewMatch");
    let intent = sqlx::query(r#"SELECT "PlayoutId", "Reason" FROM "ScanPlayoutRefreshIntent""#)
        .fetch_one(&pool)
        .await
        .expect("durable search invalidation");
    assert_eq!(intent.get::<i64, _>("PlayoutId"), 80);
    assert_eq!(
        intent.get::<String, _>("Reason"),
        ScanPlayoutRefreshReason::RemoteStreamMembershipReplaced.as_str()
    );
    let resolution_reason: String =
        sqlx::query_scalar(r#"SELECT "Reason" FROM "ScanRefreshResolution" WHERE "LibraryId" = 1"#)
            .fetch_one(&pool)
            .await
            .expect("completed refresh resolution");
    assert_eq!(
        resolution_reason,
        ScanPlayoutRefreshReason::RemoteStreamMembershipReplaced.as_str()
    );
}

async fn seed_local_library(
    pool: &sqlx::SqlitePool,
    library_path: &super::LocalLibraryPath,
    name: &str,
    media_kind: i32,
) {
    use sqlx::Executor;

    pool.execute(r#"INSERT INTO "MediaSource" ("Id") VALUES (1)"#)
        .await
        .expect("media source");
    pool.execute(r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (1)"#)
        .await
        .expect("local source");
    sqlx::query(
        r#"INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
               VALUES (1, ?, ?, 1)"#,
    )
    .bind(name)
    .bind(media_kind)
    .execute(pool)
    .await
    .expect("library");
    pool.execute(r#"INSERT INTO "LocalLibrary" ("Id") VALUES (1)"#)
        .await
        .expect("local library");
    sqlx::query(r#"INSERT INTO "LibraryPath" ("Id", "LibraryId", "Path") VALUES (1, 1, ?)"#)
        .bind(&library_path.path)
        .execute(pool)
        .await
        .expect("library path");
}

#[cfg(unix)]
#[tokio::test]
#[allow(clippy::too_many_lines)] // Track generated definitions, tags and playlist order across rescans.
async fn remote_stream_playlist_scan_materializes_definitions_tags_and_order() {
    use super::{scan_local_library, LocalScanConfig};
    use ersatzrs_core::scheduling::SchedulingContentSource;
    use sqlx::sqlite::SqlitePoolOptions;
    use sqlx::Row as _;
    use std::os::unix::fs::PermissionsExt as _;

    let temp = tempfile::TempDir::new().expect("temp dir");
    let library_root = temp.path().join("remote-streams");
    std::fs::create_dir_all(&library_root).expect("library root");
    let package_root = temp.path().join("addon-package");
    std::fs::create_dir_all(&package_root).expect("package root");
    let script = package_root.join("fixture.sh");
    std::fs::write(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \\\n",
                "  '{\"id\":\"first-chapter\",\"provider_id\":\"item:first:chapter:0\",\"url\":\"https://example.test/1?start=0&end=30\",\"title\":\"First - Intro\",\"duration_seconds\":30,\"parent_provider_id\":\"item:first\",\"fragment_start_seconds\":0,\"fragment_end_seconds\":30}' \\\n",
                "  '{\"id\":\"first\",\"provider_id\":\"item:first\",\"url\":\"https://example.test/1\",\"title\":\"First\",\"original_title\":\"Original First\",\"sort_title\":\"A First\",\"outline\":\"First outline\",\"plot\":\"First plot\",\"tagline\":\"First tagline\",\"duration_seconds\":60,\"year\":2001,\"release_date\":\"2001-02-03T04:05:06Z\",\"content_rating\":\"12\",\"collection\":\"Example Collection\",\"original_broadcasters\":[\"Original Network\"],\"broadcasters\":[\"Current Network\"],\"content_kind\":\"other_video\"}' \\\n",
                "  '{\"id\":\"second\",\"url\":\"https://example.test/2\",\"title\":\"Second\",\"duration_seconds\":120}'\n"
            ),
        )
        .expect("fixture add-on");
    let mut permissions = std::fs::metadata(&script)
        .expect("add-on metadata")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&script, permissions).expect("add-on permissions");
    let manifest_path = library_root.join("Fixture.playlist.yml");
    std::fs::write(
        &manifest_path,
        r"name: Fixture order
url: https://example.test/playlist
addon: org.ersatzrs.addon.fixture
sync:
  interval: 24h
  max_items: 10
  order: upstream
  on_removed: trash
create_playlist: true
tags: [Fixture Tag]
defaults:
  content_rating: TV-G
  year: 1999
",
    )
    .expect("manifest");

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("connect sqlite");
    sqlx::migrate!("../../migrations")
        .run(&pool)
        .await
        .expect("migrate");
    sqlx::query(r#"INSERT INTO "MediaSource" ("Id") VALUES (1)"#)
        .execute(&pool)
        .await
        .expect("media source");
    sqlx::query(r#"INSERT INTO "LocalMediaSource" ("Id") VALUES (1)"#)
        .execute(&pool)
        .await
        .expect("local source");
    sqlx::query(
        r#"INSERT INTO "Library" ("Id", "Name", "MediaKind", "MediaSourceId")
               VALUES (1, 'Remote Streams', 7, 1)"#,
    )
    .execute(&pool)
    .await
    .expect("library");
    sqlx::query(r#"INSERT INTO "LocalLibrary" ("Id") VALUES (1)"#)
        .execute(&pool)
        .await
        .expect("local library");
    sqlx::query(r#"INSERT INTO "LibraryPath" ("Id", "LibraryId", "Path") VALUES (1, 1, ?)"#)
        .bind(library_root.display().to_string())
        .execute(&pool)
        .await
        .expect("library path");
    let addon_manifest = serde_json::json!({
        "manifest_version": 1,
        "id": "org.ersatzrs.addon.fixture",
        "version": "1.0.0",
        "name": {"en-US": "Fixture"},
        "summary": {"en-US": "Fixture playlist add-on"},
        "license": "GPL-3.0-or-later",
        "source_url": "https://example.test/source",
        "host_version": "*",
        "capabilities": [
            {"id": "addon.check.v1"},
            {"id": "remote-stream.list.v3"},
            {"id": "remote-stream.play.v1"}
        ],
        "entrypoints": {
            "any": {"path": "fixture.sh", "kind": "posix_shell"}
        },
        "permissions": {},
        "settings": [],
        "panels": []
    });
    let now = ersatzrs_time::Utc::now().to_rfc3339();
    let content_sha256 = ersatzrs_infra::addons::calculate_addon_content_sha256(&package_root)
        .await
        .expect("hash fixture package");
    sqlx::query(
            r#"INSERT INTO "AddonInstallation" (
                   "AddonId", "RepositoryId", "Version", "Enabled", "PackageSha256", "ContentSha256",
                   "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt"
               ) VALUES (?, NULL, '1.0.0', 1, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind("org.ersatzrs.addon.fixture")
        .bind("a".repeat(64))
        .bind(content_sha256)
        .bind(addon_manifest.to_string())
        .bind(package_root.to_string_lossy().into_owned())
        .bind(&now)
        .bind(&now)
        .execute(&pool)
        .await
        .expect("add-on installation");
    sqlx::query(
        r#"INSERT INTO "AddonMediaList" (
                   "Id", "AddonId", "ProviderId", "SourceUrl", "Name",
                   "ContentKindOverride", "ReviewState"
               ) VALUES (50, 'org.ersatzrs.addon.fixture', 'fixture/list',
                         'https://example.test/playlist', 'Fixture order', 0, 2)"#,
    )
    .execute(&pool)
    .await
    .expect("saved add-on list");
    sqlx::query(
        r#"INSERT INTO "AddonMediaListLibrary" (
                   "AddonMediaListId", "LibraryId", "FolderName", "ManifestPath"
               ) VALUES (50, 1, 'Fixture', ?)"#,
    )
    .bind(manifest_path.to_string_lossy().into_owned())
    .execute(&pool)
    .await
    .expect("managed list library");
    let published_metadata = [
        (
            "item:first:chapter:0",
            "First - Intro",
            "https://example.test/1?start=0&end=30",
            serde_json::json!({"title": "First - Intro"}),
        ),
        (
            "item:first",
            "First",
            "https://example.test/1",
            serde_json::json!({
                "title": "First",
                "original_title": "Original First",
                "sort_title": "A First",
                "outline": "First outline",
                "plot": "First plot",
                "tagline": "First tagline",
                "year": 2001,
                "release_date": "2001-02-03T04:05:06Z",
                "content_ratings": ["12"],
                "collection": "Example Collection",
                "original_broadcasters": ["Original Network"],
                "broadcasters": ["Current Network"]
            }),
        ),
        (
            "second",
            "Second",
            "https://example.test/2",
            serde_json::json!({"title": "Second"}),
        ),
    ];
    for (rank, (provider_id, title, source_url, metadata)) in
        published_metadata.into_iter().enumerate()
    {
        sqlx::query(
            r#"INSERT INTO "AddonMediaListItem" (
                       "AddonMediaListId", "ProviderId", "DisplayTitle", "Kind", "Rank",
                       "Title", "SourceUrl", "Published", "ProviderMetadataJson"
                   ) VALUES (50, ?, ?, 4, ?, ?, ?, 1, ?)"#,
        )
        .bind(provider_id)
        .bind(title)
        .bind(i32::try_from(rank).expect("published rank"))
        .bind(title)
        .bind(source_url)
        .bind(metadata.to_string())
        .execute(&pool)
        .await
        .expect("published list item");
    }

    let report = scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("playlist scan");
    assert_eq!(report.failed_files, 0, "issues: {:?}", report.issues);
    assert_eq!(report.scanned_files, 1);
    let metadata = sqlx::query(
        r#"SELECT "rsm"."Title", "rsm"."OriginalTitle", "rsm"."SortTitle",
                      "rsm"."Outline", "rsm"."Plot", "rsm"."Tagline", "rsm"."Year",
                      "rsm"."ReleaseDate", "rsm"."ContentRating", "rsm"."CollectionName",
                      "rsm"."OriginalBroadcasters", "rsm"."Broadcasters"
               FROM "RemoteStreamMetadata" AS "rsm"
               JOIN "RemoteStream" AS "rs" ON "rs"."Id" = "rsm"."RemoteStreamId"
               WHERE "rs"."ProviderId" = 'item:first'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("first metadata");
    assert_eq!(metadata.get::<String, _>("Title"), "First");
    assert_eq!(metadata.get::<String, _>("OriginalTitle"), "Original First");
    assert_eq!(metadata.get::<String, _>("SortTitle"), "A First");
    assert_eq!(metadata.get::<String, _>("Outline"), "First outline");
    assert_eq!(metadata.get::<String, _>("Plot"), "First plot");
    assert_eq!(metadata.get::<String, _>("Tagline"), "First tagline");
    assert_eq!(metadata.get::<i32, _>("Year"), 2001);
    assert_eq!(
        metadata.get::<String, _>("ReleaseDate"),
        "2001-02-03T04:05:06+00:00"
    );
    assert_eq!(metadata.get::<String, _>("ContentRating"), "12");
    assert_eq!(
        metadata.get::<String, _>("CollectionName"),
        "Example Collection"
    );
    assert_eq!(
        metadata.get::<String, _>("OriginalBroadcasters"),
        r#"["Original Network"]"#
    );
    assert_eq!(
        metadata.get::<String, _>("Broadcasters"),
        r#"["Current Network"]"#
    );
    let second_defaults = sqlx::query_as::<_, (Option<i32>, Option<String>)>(
        r#"SELECT "rsm"."Year", "rsm"."ContentRating"
               FROM "RemoteStreamMetadata" AS "rsm"
               JOIN "RemoteStream" AS "rs" ON "rs"."Id" = "rsm"."RemoteStreamId"
               WHERE "rs"."ProviderId" = 'second'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("second metadata defaults");
    assert_eq!(second_defaults, (Some(1999), Some("TV-G".to_owned())));
    let full_item_id: i64 =
        sqlx::query_scalar(r#"SELECT "Id" FROM "RemoteStream" WHERE "ProviderId" = 'item:first'"#)
            .fetch_one(&pool)
            .await
            .expect("full episode item");
    let chapter_item_id: i64 = sqlx::query_scalar(
        r#"SELECT "Id" FROM "RemoteStream" WHERE "ProviderId" = 'item:first:chapter:0'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("chapter item");
    let chapter_parent_id: i64 =
        sqlx::query_scalar(r#"SELECT "ParentMediaItemId" FROM "MediaItem" WHERE "Id" = ?"#)
            .bind(chapter_item_id)
            .fetch_one(&pool)
            .await
            .expect("chapter parent");
    assert_ne!(full_item_id, chapter_item_id);
    assert_eq!(chapter_parent_id, full_item_id);
    sqlx::query(
        r#"INSERT INTO "Collection" ("Id", "Name", "UseCustomPlaybackOrder")
               VALUES (80, 'Episode and chapter', 0)"#,
    )
    .execute(&pool)
    .await
    .expect("test collection");
    for (index, media_item_id) in [full_item_id, chapter_item_id].into_iter().enumerate() {
        sqlx::query(
            r#"INSERT INTO "CollectionItem" ("CollectionId", "MediaItemId", "CustomIndex")
                   VALUES (80, ?, ?)"#,
        )
        .bind(media_item_id)
        .bind(i32::try_from(index).expect("collection index"))
        .execute(&pool)
        .await
        .expect("independent collection item");
    }
    let collection_item_count: i64 =
        sqlx::query_scalar(r#"SELECT COUNT(*) FROM "CollectionItem" WHERE "CollectionId" = 80"#)
            .fetch_one(&pool)
            .await
            .expect("collection item count");
    assert_eq!(collection_item_count, 2);

    for (override_value, expected_kind, expected_root) in [
        (1, 1, "episodedetails"),
        (2, 2, "movie"),
        (3, 3, "musicvideo"),
        (4, 4, "movie"),
        (0, 4, "movie"),
    ] {
        sqlx::query(r#"UPDATE "AddonMediaList" SET "ContentKindOverride" = ? WHERE "Id" = 50"#)
            .bind(override_value)
            .execute(&pool)
            .await
            .expect("content-kind override");
        let override_scan = scan_local_library(
            &SqliteLocalScanRepository::new(pool.clone()),
            &LocalScanConfig {
                managed_claim: None,
                deep_scan: false,
                library_id: 1,
                ffprobe_path: "unused-ffprobe".to_owned(),
            },
        )
        .await
        .expect("override rescan");
        assert_eq!(
            override_scan.failed_files, 0,
            "issues: {:?}",
            override_scan.issues
        );
        let persisted_kind: i32 = sqlx::query_scalar(
            r#"SELECT "ContentKind" FROM "RemoteStream" WHERE "ProviderId" = 'item:first'"#,
        )
        .fetch_one(&pool)
        .await
        .expect("persisted content kind");
        assert_eq!(persisted_kind, expected_kind);
        let nfo = std::fs::read_to_string(library_root.join("Fixture").join("First-first.nfo"))
            .expect("generated NFO");
        assert!(nfo.contains(&format!("<{expected_root} ")));
    }

    std::fs::write(
            &script,
            concat!(
                "#!/bin/sh\n",
                "printf '%s\\n' \\\n",
                "  '{\"id\":\"first-chapter\",\"provider_id\":\"item:first:chapter:0\",\"url\":\"https://example.test/1?start=0&end=30\",\"title\":\"Updated First - Intro\",\"duration_seconds\":30,\"parent_provider_id\":\"item:first\",\"fragment_start_seconds\":0,\"fragment_end_seconds\":30}' \\\n",
                "  '{\"id\":\"first\",\"provider_id\":\"item:first\",\"url\":\"https://example.test/1\",\"title\":\"Updated First\",\"original_title\":\"Updated Original\",\"sort_title\":\"Updated Sort\",\"outline\":\"Updated outline\",\"plot\":\"Updated plot\",\"tagline\":\"Updated tagline\",\"duration_seconds\":60,\"year\":2002,\"release_date\":\"2002-03-04T05:06:07Z\",\"content_rating\":\"16\",\"collection\":\"Updated Collection\",\"original_broadcasters\":[\"Earlier Network\"],\"broadcasters\":[\"Later Network\"],\"content_kind\":\"other_video\"}' \\\n",
                "  '{\"id\":\"second\",\"url\":\"https://example.test/2\",\"title\":\"Second\",\"duration_seconds\":120}'\n"
            ),
        )
        .expect("update fixture add-on");
    let updated_content_sha256 =
        ersatzrs_infra::addons::calculate_addon_content_sha256(&package_root)
            .await
            .expect("hash updated fixture package");
    sqlx::query(
        r#"UPDATE "AddonInstallation"
               SET "PackageSha256" = ?, "ContentSha256" = ?
               WHERE "AddonId" = 'org.ersatzrs.addon.fixture'"#,
    )
    .bind("b".repeat(64))
    .bind(updated_content_sha256)
    .execute(&pool)
    .await
    .expect("update fixture installation integrity");
    for (provider_id, metadata) in [
        (
            "item:first:chapter:0",
            serde_json::json!({"title": "Updated First - Intro"}),
        ),
        (
            "item:first",
            serde_json::json!({
                "title": "Updated First",
                "original_title": "Updated Original",
                "sort_title": "Updated Sort",
                "outline": "Updated outline",
                "plot": "Updated plot",
                "tagline": "Updated tagline",
                "year": 2002,
                "release_date": "2002-03-04T05:06:07Z",
                "content_ratings": ["16"],
                "collection": "Updated Collection",
                "original_broadcasters": ["Earlier Network"],
                "broadcasters": ["Later Network"]
            }),
        ),
    ] {
        sqlx::query(
            r#"UPDATE "AddonMediaListItem" SET "ProviderMetadataJson" = ?
                   WHERE "AddonMediaListId" = 50 AND "ProviderId" = ?"#,
        )
        .bind(metadata.to_string())
        .bind(provider_id)
        .execute(&pool)
        .await
        .expect("update reviewed provider metadata");
    }
    sqlx::query(r#"UPDATE "AddonMediaList" SET "PublishedRevision" = 2 WHERE "Id" = 50"#)
        .execute(&pool)
        .await
        .expect("advance published revision");
    let rescan = scan_local_library(
        &SqliteLocalScanRepository::new(pool.clone()),
        &LocalScanConfig {
            managed_claim: None,
            deep_scan: false,
            library_id: 1,
            ffprobe_path: "unused-ffprobe".to_owned(),
        },
    )
    .await
    .expect("playlist rescan");
    assert_eq!(rescan.failed_files, 0, "issues: {:?}", rescan.issues);
    let updated = sqlx::query(
        r#"SELECT "rsm"."Title", "rsm"."OriginalTitle", "rsm"."SortTitle",
                      "rsm"."Outline", "rsm"."Plot", "rsm"."Tagline", "rsm"."Year",
                      "rsm"."ReleaseDate", "rsm"."ContentRating", "rsm"."CollectionName",
                      "rsm"."OriginalBroadcasters", "rsm"."Broadcasters"
               FROM "RemoteStreamMetadata" AS "rsm"
               JOIN "RemoteStream" AS "rs" ON "rs"."Id" = "rsm"."RemoteStreamId"
               WHERE "rs"."ProviderId" = 'item:first'"#,
    )
    .fetch_one(&pool)
    .await
    .expect("updated first metadata");
    assert_eq!(updated.get::<String, _>("Title"), "Updated First");
    assert_eq!(
        updated.get::<String, _>("OriginalTitle"),
        "Updated Original"
    );
    assert_eq!(updated.get::<String, _>("SortTitle"), "Updated Sort");
    assert_eq!(updated.get::<String, _>("Outline"), "Updated outline");
    assert_eq!(updated.get::<String, _>("Plot"), "Updated plot");
    assert_eq!(updated.get::<String, _>("Tagline"), "Updated tagline");
    assert_eq!(updated.get::<i32, _>("Year"), 2002);
    assert_eq!(
        updated.get::<String, _>("ReleaseDate"),
        "2002-03-04T05:06:07+00:00"
    );
    assert_eq!(updated.get::<String, _>("ContentRating"), "16");
    assert_eq!(
        updated.get::<String, _>("CollectionName"),
        "Updated Collection"
    );
    assert_eq!(
        updated.get::<String, _>("OriginalBroadcasters"),
        r#"["Earlier Network"]"#
    );
    assert_eq!(
        updated.get::<String, _>("Broadcasters"),
        r#"["Later Network"]"#
    );
    let rows = sqlx::query(
        r#"SELECT "pi"."Index", "rsm"."Title"
               FROM "Playlist" AS "p"
               JOIN "PlaylistItem" AS "pi" ON "pi"."PlaylistId" = "p"."Id"
               JOIN "RemoteStreamMetadata" AS "rsm" ON "rsm"."RemoteStreamId" = "pi"."MediaItemId"
               WHERE "p"."ManagedSource" IS NOT NULL
               ORDER BY "pi"."Index""#,
    )
    .fetch_all(&pool)
    .await
    .expect("playlist items");
    assert_eq!(
        rows.iter()
            .map(|row| (row.get::<i64, _>("Index"), row.get::<String, _>("Title")))
            .collect::<Vec<_>>(),
        [
            (0, "Updated First - Intro".to_owned()),
            (1, "Updated First".to_owned()),
            (2, "Second".to_owned())
        ]
    );
    let repositories = ersatzrs_infra::repositories::make_repositories(pool.clone());
    let scheduled = repositories
        .scheduling
        .playlist_items_for_source(&SchedulingContentSource::Playlist {
            group: Some("System".to_owned()),
            name: "Fixture order".to_owned(),
        })
        .await
        .expect("load managed playlist for scheduling")
        .expect("managed playlist scheduling items");
    assert_eq!(
        scheduled
            .iter()
            .flat_map(|item| item.media_items.iter())
            .filter_map(|item| item.title.as_deref())
            .collect::<Vec<_>>(),
        ["Updated First - Intro", "Updated First", "Second"]
    );
    let tag_count: i64 = sqlx::query_scalar(
        r#"SELECT COUNT(*) FROM "Tag" WHERE "Name" IN ('Fixture', 'Fixture Tag')"#,
    )
    .fetch_one(&pool)
    .await
    .expect("tag count");
    assert_eq!(tag_count, 6);
}
