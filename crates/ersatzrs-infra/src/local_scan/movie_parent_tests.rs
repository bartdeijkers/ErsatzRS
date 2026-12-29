use std::path::Path;

use super::{find_movie_parent_by_folder, path_hash, DbPool};

async fn fixture() -> DbPool {
    let pool = crate::db::init("sqlite::memory:").await.unwrap();
    sqlx::raw_sql(
        r#"INSERT INTO "MediaSource" ("Id") VALUES (1);
           INSERT INTO "Library" ("Id", "MediaKind", "MediaSourceId") VALUES (1, 1, 1), (2, 1, 1);
           INSERT INTO "LibraryPath" ("Id", "LibraryId", "Path") VALUES (1, 1, 'Films'), (2, 2, 'Films');
           INSERT INTO "MediaItem" ("Id", "LibraryPathId") VALUES (11, 1), (12, 1), (21, 2);
           INSERT INTO "Movie" ("Id") VALUES (11), (12), (21);
           INSERT INTO "MediaVersion"
               ("Id", "MovieId", "DateAdded", "DateUpdated", "Duration", "Height", "Width", "VideoScanKind")
               SELECT "Id", "Id", '2026-01-01', '2026-01-01', '00:01:00', 720, 1280, 0 FROM "Movie";
           INSERT INTO "MediaFile" ("MediaVersionId", "Path", "PathHash") VALUES (11, NULL, 'missing');"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

async fn add_file(pool: &DbPool, version: i64, path: &str) {
    sqlx::query(
        r#"INSERT INTO "MediaFile" ("MediaVersionId", "Path", "PathHash") VALUES (?, ?, ?)"#,
    )
    .bind(version)
    .bind(path)
    .bind(path_hash(path))
    .execute(pool)
    .await
    .unwrap();
}

async fn parent(pool: &DbPool, library_path: i64, folder: &str, stem: Option<&str>) -> Option<i64> {
    find_movie_parent_by_folder(pool, library_path, Path::new(folder), stem)
        .await
        .unwrap()
}

#[tokio::test]
async fn movie_parent_requires_one_matching_file_in_the_requested_library_path() {
    let pool = fixture().await;
    let folder = "Films/Series";
    add_file(&pool, 11, "Films/Series/Film.mkv").await;
    add_file(&pool, 21, "Films/Series/Film.mp4").await;
    assert_eq!(parent(&pool, 1, folder, None).await, Some(11));
    assert_eq!(parent(&pool, 2, folder, Some("Film")).await, Some(21));

    add_file(&pool, 12, "Films/Series/Sequel.mkv").await;
    assert_eq!(parent(&pool, 1, folder, None).await, None);
    assert_eq!(parent(&pool, 1, folder, Some("Film")).await, Some(11));
    assert_eq!(parent(&pool, 1, folder, Some("film")).await, None);

    // Multiple files remain ambiguous even when they share the same movie.
    add_file(&pool, 11, "Films/Series/Film.avi").await;
    assert_eq!(parent(&pool, 1, folder, Some("Film")).await, None);
}

#[tokio::test]
async fn movie_parent_preserves_path_components_case_and_literal_metacharacters() {
    let pool = fixture().await;
    let folder = "Films/Été.01 [cut]*?_%]";
    let stem = "映画.part.1";
    add_file(&pool, 11, "Films//./Été.01 [cut]*?_%]/映画.part.1.mkv").await;
    // These are prefix candidates only. Their parents differ after Rust path comparison.
    add_file(&pool, 12, "Films/Été01 [cut]*?_%]/映画.part.1.mp4").await;
    add_file(&pool, 12, "Films/Été.01 [CUT]*?_%]/映画.part.1.mp4").await;
    add_file(&pool, 12, "Films/Été.01 [cut]*?_%]/sub/映画.part.1.mkv").await;
    assert_eq!(parent(&pool, 1, folder, Some(stem)).await, Some(11));
    assert_eq!(parent(&pool, 1, folder, None).await, Some(11));
    assert_eq!(
        parent(&pool, 1, "Films/Été01 [cut]*?_%]", None).await,
        Some(12)
    );

    add_file(&pool, 11, "Film.mkv").await;
    assert_eq!(parent(&pool, 1, "", None).await, Some(11));
    assert_eq!(parent(&pool, 1, "", Some("Film")).await, Some(11));
}

#[tokio::test]
async fn movie_parent_distinguishes_folders_beyond_the_indexed_prefix() {
    let pool = fixture().await;
    let common = format!("Films/{}/{}", "映画".repeat(32), "a".repeat(64));
    let folder = format!("{common}/First");
    add_file(&pool, 11, &format!("{folder}/Film.mkv")).await;
    add_file(&pool, 12, &format!("{common}/Second/Film.mkv")).await;
    assert_eq!(parent(&pool, 1, &folder, Some("Film")).await, Some(11));
}

#[tokio::test]
async fn movie_parent_observes_committed_path_and_content_kind_changes() {
    let pool = fixture().await;
    add_file(&pool, 11, "Films/Old/Film.mkv").await;
    assert_eq!(parent(&pool, 1, "Films/Old", None).await, Some(11));

    let moved = "Films/New/Film.mkv";
    sqlx::query(r#"UPDATE "MediaFile" SET "Path" = ?, "PathHash" = ? WHERE "Path" IS NOT NULL"#)
        .bind(moved)
        .bind(path_hash(moved))
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(parent(&pool, 1, "Films/Old", None).await, None);
    assert_eq!(parent(&pool, 1, "Films/New", None).await, Some(11));

    sqlx::query(r#"UPDATE "MediaItem" SET "ContentKind" = 1 WHERE "Id" = 11"#)
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(parent(&pool, 1, "Films/New", None).await, None);
}

#[tokio::test]
async fn movie_parent_probes_the_prefix_index() {
    let pool = fixture().await;
    let sql = format!("EXPLAIN QUERY PLAN {}", super::MOVIE_PARENT_CANDIDATES);
    let mut plan = sqlx::QueryBuilder::<crate::db::Db>::new(sql);
    let pattern = super::movie_parent_pattern(Path::new(r"\\?\C:\Films\[2026] Film"), None);
    assert_eq!(pattern, "c:films2026] film*");
    let steps: Vec<(i64, i64, i64, String)> = plan
        .build_query_as()
        .bind(pattern)
        .bind(1_i64)
        .fetch_all(&pool)
        .await
        .unwrap();
    assert!(
        steps
            .iter()
            .any(|(_, _, _, detail)| detail.contains("SEARCH mf")
                && detail.contains("IX_MediaFile_MoviePrefix")),
        "{steps:?}"
    );
}
