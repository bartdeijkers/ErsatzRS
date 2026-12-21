use std::{collections::BTreeSet, path::PathBuf};

use ersatzrs_core::repositories::{
    BlockRepository, ChannelRepository, CollectionRepository, ConfigRepository, DecoRepository,
    FfmpegProfileRepository, FillerRepository, GraphicsRepository, LibraryRepository,
    MediaItemRepository, MediaSourceRepository, MetadataRepository, PlayoutRepository,
    ProgramScheduleRepository, TemplateRepository, WatermarkRepository,
};
use ersatzrs_core::scheduling::SchedulingContentSource;
use ersatzrs_domain::MediaSourceKind;
use ersatzrs_infra::repositories::{make_repositories, Repositories};
use ersatzrs_time::{TimeZone as _, Utc};
use sqlx::sqlite::SqlitePoolOptions;
use sqlx::{Row, SqlitePool};

/// Import only into an isolated copy. The initial schema defines the trusted
/// identifiers and column order. Never run migrations on the source file.
async fn imported_database() -> SqlitePool {
    use ersatzrs_infra::db::assert_sql_safe;
    let path = real_world_db_path().expect("set ERSATZRS_REAL_WORLD_SQLITE");
    assert!(path.is_file(), "missing compatibility database");
    let mut uri = url::Url::from_file_path(path.canonicalize().unwrap()).unwrap();
    uri.set_query(Some("mode=ro"));
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    let migrations = sqlx::migrate!("../../migrations");
    migrations.run_to(1, &pool).await.unwrap();
    let mut conn = pool.acquire().await.unwrap();
    sqlx::query("ATTACH DATABASE ? AS legacy")
        .bind(uri.as_str())
        .execute(&mut *conn)
        .await
        .expect("attach read-only source");
    let mut tx = sqlx::Connection::begin(&mut *conn).await.unwrap();
    sqlx::query("PRAGMA defer_foreign_keys = ON")
        .execute(&mut *tx)
        .await
        .unwrap();
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM main.sqlite_schema WHERE type = 'table' AND name NOT GLOB 'sqlite_*' AND name <> '_sqlx_migrations' ORDER BY name",
    ).fetch_all(&mut *tx).await.unwrap();
    assert_eq!(tables.len(), 138);
    let source_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM legacy.sqlite_schema WHERE type = 'table' AND name NOT GLOB 'sqlite_*'",
    ).fetch_one(&mut *tx).await.unwrap();
    assert_eq!(source_count, 138);
    let mut populated = 0;
    for table in &tables {
        let columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info(?, 'main') ORDER BY name")
                .bind(table)
                .fetch_all(&mut *tx)
                .await
                .unwrap();
        let source_columns: Vec<String> =
            sqlx::query_scalar("SELECT name FROM pragma_table_info(?, 'legacy') ORDER BY name")
                .bind(table)
                .fetch_all(&mut *tx)
                .await
                .unwrap();
        assert!(
            source_columns == columns,
            "unexpected legacy columns in {table}"
        );
        let fields = columns
            .iter()
            .map(|name| format!(r#""{name}""#))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            r#"INSERT INTO main."{table}" ({fields}) SELECT {fields} FROM legacy."{table}""#
        );
        let count = sqlx::query(assert_sql_safe(&sql))
            .execute(&mut *tx)
            .await
            .unwrap_or_else(|_| panic!("copy {table} into migration 0001"))
            .rows_affected();
        if count > 0 {
            populated += 1;
            eprintln!("populated {table}");
        }
    }
    tx.commit()
        .await
        .expect("all imported foreign keys resolve");
    sqlx::query("DETACH DATABASE legacy")
        .execute(&mut *conn)
        .await
        .unwrap();
    drop(conn);
    migrations.run(&pool).await.expect("upgrade imported copy");
    eprintln!("imported {} tables, {populated} populated", tables.len());
    pool
}

#[tokio::test]
#[ignore = "requires ERSATZRS_REAL_WORLD_SQLITE"]
async fn real_world_ersatztv_sqlite_database_is_readable() {
    let pool = imported_database().await;
    let repos = make_repositories(pool.clone());
    let resolutions = repos
        .ffmpeg_profile
        .list_resolutions()
        .await
        .expect("decode resolutions");
    assert_eq!(resolutions.len(), ids(&pool, "Resolution").await.len());

    let watermarks = repos
        .watermark
        .list_admin()
        .await
        .expect("decode watermarks");
    assert_eq!(watermarks.len(), ids(&pool, "ChannelWatermark").await.len());
    let groups = repos
        .template
        .list_groups_admin()
        .await
        .expect("decode template groups");
    assert_eq!(groups.len(), ids(&pool, "TemplateGroup").await.len());
    assert_profiles_decode(&pool, &repos).await;
    assert_channels_decode(&repos).await;
    assert_libraries_decode(&pool, &repos).await;
    assert_media_sources_decode(&repos).await;
    assert_media_items_decode(&pool, &repos).await;
    assert_metadata_decode(&pool, &repos).await;
    assert_collections_decode(&pool, &repos).await;
    assert_playouts_decode(&pool, &repos).await;
    assert_program_schedules_decode(&pool, &repos).await;
    assert_block_scheduling_decode(&pool, &repos).await;
    assert_overlays_and_fillers_decode(&pool, &repos).await;
    assert_config_decode(&pool, &repos).await;
    assert_scheduling_sources_resolve(&pool, &repos).await;
}

#[tokio::test]
#[ignore = "requires the specific Music Videos profile in ERSATZRS_REAL_WORLD_SQLITE"]
async fn real_world_music_videos_smart_collection_search_matches_profile_pruned_count() {
    let pool = imported_database().await;
    let repos = make_repositories(pool.clone());

    let query = sqlx::query_scalar::<_, String>(
        r#"SELECT "Query" FROM "SmartCollection" WHERE "Name" = 'Music Videos' LIMIT 1"#,
    )
    .fetch_optional(&pool)
    .await
    .expect("load Music Videos smart collection query")
    .expect("required smart collection is absent");

    let direct_count = direct_music_video_pruned_count(&pool).await;
    assert_eq!(direct_count, 377);

    let (documents, total, _) = repos
        .scheduling
        .search_documents_page(&query, 0, 0)
        .await
        .expect("search Music Videos query");
    assert_eq!(total, direct_count);
    assert_eq!(documents.len(), direct_count);

    let excluded = excluded_music_video_artists();
    assert!(
        documents
            .iter()
            .flat_map(|document| document.artists.iter())
            .all(|artist| !excluded.contains(artist.as_str())),
        "Music Videos search result should not contain excluded artists"
    );
}

#[allow(clippy::disallowed_methods)]
fn real_world_db_path() -> Option<PathBuf> {
    std::env::var_os("ERSATZRS_REAL_WORLD_SQLITE").map(PathBuf::from)
}

async fn direct_music_video_pruned_count(pool: &SqlitePool) -> usize {
    sqlx::query_scalar::<_, i64>(
        r#"WITH excluded("Name") AS (
               VALUES ('Alice in Chains'), ('Beck'), ('Björk'), ('Metallica'),
                      ('MTV Unplugged'), ('Sonic Youth'), ('Soundgarden'),
                      ('Nirvana'), ('Beastie Boys')
           )
           SELECT COUNT(DISTINCT "mv"."Id")
           FROM "MusicVideo" AS "mv"
           JOIN "MediaItem" AS "mi" ON "mi"."Id" = "mv"."Id"
           JOIN "LibraryPath" AS "lp" ON "lp"."Id" = "mi"."LibraryPathId"
           LEFT JOIN "ArtistMetadata" AS "am" ON "am"."ArtistId" = "mv"."ArtistId"
           WHERE "lp"."LibraryId" = 3
             AND NOT EXISTS (
                 SELECT 1
                 FROM excluded AS "e"
                 WHERE "e"."Name" = "am"."Title"
             )
             AND NOT EXISTS (
                 SELECT 1
                 FROM "MusicVideoMetadata" AS "mvm"
                 JOIN "MusicVideoArtist" AS "mva"
                    ON "mva"."MusicVideoMetadataId" = "mvm"."Id"
                 JOIN excluded AS "e" ON "e"."Name" = "mva"."Name"
                 WHERE "mvm"."MusicVideoId" = "mv"."Id"
             )"#,
    )
    .fetch_one(pool)
    .await
    .expect("count pruned Music Videos rows")
    .try_into()
    .expect("direct Music Videos count should fit usize")
}

fn excluded_music_video_artists() -> BTreeSet<&'static str> {
    [
        "Alice in Chains",
        "Beck",
        "Björk",
        "Metallica",
        "MTV Unplugged",
        "Sonic Youth",
        "Soundgarden",
        "Nirvana",
        "Beastie Boys",
    ]
    .into_iter()
    .collect()
}

async fn assert_profiles_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "FFmpegProfile").await {
        repos
            .ffmpeg_profile
            .get(id)
            .await
            .unwrap_or_else(|_| panic!("decode FFmpegProfile"));
    }
}

async fn assert_channels_decode(repos: &Repositories) {
    let channels = repos
        .channel
        .list_enabled()
        .await
        .expect("enabled channels should decode");
    assert!(!channels.is_empty());
    for channel in channels {
        repos
            .channel
            .get_with_profile(channel.id)
            .await
            .unwrap_or_else(|_| panic!("decode Channel"));
        repos
            .channel
            .get_by_number(&channel.number)
            .await
            .unwrap_or_else(|_| panic!("decode Channel"));
    }
}

async fn assert_libraries_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "Library").await {
        repos
            .library
            .get_with_paths(id)
            .await
            .unwrap_or_else(|_| panic!("decode Library"));
    }
}

async fn assert_media_sources_decode(repos: &Repositories) {
    for source in repos
        .media_source
        .list_all()
        .await
        .expect("media sources should list")
    {
        match source.kind {
            MediaSourceKind::Plex => {
                repos
                    .media_source
                    .get_plex(source.id)
                    .await
                    .unwrap_or_else(|_| panic!("decode PlexMediaSource"));
            }
            MediaSourceKind::Jellyfin => {
                repos
                    .media_source
                    .get_jellyfin(source.id)
                    .await
                    .unwrap_or_else(|_| panic!("decode JellyfinMediaSource"));
            }
            MediaSourceKind::Emby => {
                repos
                    .media_source
                    .get_emby(source.id)
                    .await
                    .unwrap_or_else(|_| panic!("decode EmbyMediaSource"));
            }
            MediaSourceKind::Local => {}
        }
    }
}

async fn assert_media_items_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "MediaItem").await.into_iter().take(25) {
        repos
            .media_item
            .get_with_version(id)
            .await
            .unwrap_or_else(|_| panic!("decode MediaItem"));
    }
}

async fn assert_metadata_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in foreign_ids(pool, "MovieMetadata", "MovieId")
        .await
        .into_iter()
        .take(25)
    {
        repos
            .metadata
            .get_movie_metadata(id)
            .await
            .unwrap_or_else(|_| panic!("decode MovieMetadata"));
    }

    for id in foreign_ids(pool, "EpisodeMetadata", "EpisodeId")
        .await
        .into_iter()
        .take(25)
    {
        repos
            .metadata
            .get_episode_metadata(id)
            .await
            .unwrap_or_else(|_| panic!("decode EpisodeMetadata"));
    }

    for id in foreign_ids(pool, "MusicVideoMetadata", "MusicVideoId")
        .await
        .into_iter()
        .take(25)
    {
        repos
            .metadata
            .get_music_video_metadata(id)
            .await
            .unwrap_or_else(|_| panic!("decode MusicVideoMetadata"));
    }
}

async fn assert_collections_decode(pool: &SqlitePool, repos: &Repositories) {
    let groups = repos
        .collection
        .list_playlist_groups_admin()
        .await
        .expect("decode playlist groups");
    assert_eq!(groups.len(), ids(pool, "PlaylistGroup").await.len());
    for id in ids(pool, "MultiCollection").await {
        repos
            .collection
            .get_multi_admin(id)
            .await
            .expect("decode multi collection")
            .expect("multi collection exists");
    }
    for id in ids(pool, "Collection").await {
        repos
            .collection
            .get_with_items(id)
            .await
            .unwrap_or_else(|_| panic!("decode Collection"));
    }
    for id in ids(pool, "SmartCollection").await {
        repos
            .collection
            .get_smart(id)
            .await
            .unwrap_or_else(|_| panic!("decode SmartCollection"));
    }
    for id in ids(pool, "Playlist").await {
        repos
            .collection
            .get_playlist_with_items(id)
            .await
            .unwrap_or_else(|_| panic!("decode Playlist"));
    }
}

async fn assert_playouts_decode(pool: &SqlitePool, repos: &Repositories) {
    // Historical snapshots have no reason to overlap the test runner's clock.
    let start = Utc.with_ymd_and_hms(1, 1, 1, 0, 0, 0).single().unwrap();
    let end = Utc
        .with_ymd_and_hms(9999, 12, 31, 23, 59, 59)
        .single()
        .unwrap();
    for id in ids(pool, "Playout").await {
        let playout = repos
            .playout
            .get_with_anchor(id)
            .await
            .unwrap_or_else(|_| panic!("decode Playout"));

        let gap_count = child_count(pool, "PlayoutGap", "PlayoutId", id).await;
        let history_count = child_count(pool, "PlayoutHistory", "PlayoutId", id).await;
        let program_anchor_count =
            child_count(pool, "PlayoutProgramScheduleAnchor", "PlayoutId", id).await;
        let fill_group_count =
            child_count(pool, "PlayoutScheduleItemFillGroupIndex", "PlayoutId", id).await;
        let template_count = child_count(pool, "PlayoutTemplate", "PlayoutId", id).await;
        let anchor_count = child_count(pool, "PlayoutAnchor", "PlayoutId", id).await;

        assert_eq!(playout.gap_ids.len(), gap_count);
        assert_eq!(playout.playout_history_ids.len(), history_count);
        assert_eq!(
            playout.program_schedule_anchor_ids.len(),
            program_anchor_count
        );
        assert_eq!(playout.fill_group_index_ids.len(), fill_group_count);
        assert_eq!(playout.templates.len(), template_count);
        assert_eq!(usize::from(playout.anchor.is_some()), anchor_count);

        let items = repos
            .playout
            .items_in_range(id, start, end)
            .await
            .expect("decode playout items");
        assert_eq!(
            items.len(),
            child_count(pool, "PlayoutItem", "PlayoutId", id).await
        );
    }
}

async fn assert_program_schedules_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "ProgramSchedule").await {
        let schedule = repos
            .program_schedule
            .get_with_items(id)
            .await
            .expect("decode schedule");
        let items = repos
            .program_schedule
            .list_items(id)
            .await
            .expect("decode schedule items");
        assert_eq!(items.len(), schedule.item_ids.len());
    }
}

async fn assert_block_scheduling_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "Block").await {
        repos
            .block
            .get_with_items(id)
            .await
            .unwrap_or_else(|_| panic!("decode Block"));
    }
    for id in ids(pool, "Template").await {
        repos
            .template
            .get_with_items(id)
            .await
            .unwrap_or_else(|_| panic!("decode Template"));
    }
    for id in ids(pool, "Deco").await {
        repos
            .deco
            .get_with_watermarks(id)
            .await
            .unwrap_or_else(|_| panic!("decode Deco"));
    }
}

async fn assert_overlays_and_fillers_decode(pool: &SqlitePool, repos: &Repositories) {
    for id in ids(pool, "FillerPreset").await {
        repos
            .filler
            .get(id)
            .await
            .unwrap_or_else(|_| panic!("decode FillerPreset"));
    }
    for id in ids(pool, "GraphicsElement").await {
        repos
            .graphics
            .get_element(id)
            .await
            .unwrap_or_else(|_| panic!("decode GraphicsElement"));
    }
}

async fn assert_config_decode(pool: &SqlitePool, repos: &Repositories) {
    for key in keys(pool, "ConfigElement").await {
        repos
            .config
            .get(&key)
            .await
            .unwrap_or_else(|_| panic!("decode ConfigElement"));
    }
}

async fn assert_scheduling_sources_resolve(pool: &SqlitePool, repos: &Repositories) {
    for name in names(pool, "Collection").await.into_iter().take(10) {
        repos
            .scheduling
            .media_items_for_source(&SchedulingContentSource::Collection(name))
            .await
            .unwrap_or_else(|_| panic!("resolve Collection"));
    }

    for row in sqlx::query(
        r#"SELECT "pg"."Name" AS "GroupName", "p"."Name" AS "Name"
           FROM "Playlist" AS "p"
           LEFT JOIN "PlaylistGroup" AS "pg" ON "pg"."Id" = "p"."PlaylistGroupId"
           ORDER BY "p"."Id"
           LIMIT 10"#,
    )
    .fetch_all(pool)
    .await
    .expect("load playlist names")
    {
        let group: Option<String> = row.try_get("GroupName").expect("playlist group");
        let name: String = row.try_get("Name").expect("playlist name");
        repos
            .scheduling
            .playlist_items_for_source(&SchedulingContentSource::Playlist { group, name })
            .await
            .expect("playlist should resolve");
    }
}

async fn ids(pool: &SqlitePool, table: &str) -> Vec<i64> {
    let sql = format!(r#"SELECT "Id" FROM "{table}" ORDER BY "Id""#);
    sqlx::query_scalar(ersatzrs_infra::db::assert_sql_safe(&sql))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|error| panic!("load ids from {table}: {error}"))
}

async fn child_count(pool: &SqlitePool, table: &str, foreign_key: &str, id: i64) -> usize {
    let sql = format!(r#"SELECT COUNT(*) FROM "{table}" WHERE "{foreign_key}" = ?"#);
    let count: i64 = sqlx::query_scalar(ersatzrs_infra::db::assert_sql_safe(&sql))
        .bind(id)
        .fetch_one(pool)
        .await
        .unwrap_or_else(|error| panic!("count rows in {table} for {foreign_key}: {error}"));
    usize::try_from(count).expect("row count should fit in usize")
}

async fn foreign_ids(pool: &SqlitePool, table: &str, column: &str) -> Vec<i64> {
    let sql = format!(r#"SELECT "{column}" FROM "{table}" ORDER BY "Id""#);
    sqlx::query_scalar(ersatzrs_infra::db::assert_sql_safe(&sql))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|error| panic!("load foreign ids from {table}.{column}: {error}"))
}

async fn keys(pool: &SqlitePool, table: &str) -> Vec<String> {
    let sql = format!(r#"SELECT "Key" FROM "{table}" ORDER BY "Key""#);
    sqlx::query_scalar(ersatzrs_infra::db::assert_sql_safe(&sql))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|error| panic!("load keys from {table}: {error}"))
}

async fn names(pool: &SqlitePool, table: &str) -> Vec<String> {
    let sql = format!(r#"SELECT "Name" FROM "{table}" ORDER BY "Id""#);
    sqlx::query_scalar(ersatzrs_infra::db::assert_sql_safe(&sql))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|error| panic!("load names from {table}: {error}"))
}
