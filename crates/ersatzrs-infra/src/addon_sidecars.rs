//! Discover registered compound extensions beside one item in a local library.
use crate::db::DbPool;
use std::path::{Component, Path};

pub(crate) async fn discover(
    pool: &DbPool,
    media_item_id: i64,
    suffixes: &str,
) -> Result<Vec<String>, sqlx::Error> {
    // Nullable owner columns are indexed, as is MediaFile.MediaVersionId.
    // Fetch one extra row to reject an over-limit edition without publishing a partial path list.
    let rows = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        r"SELECT DISTINCT lp.Path, f.Path FROM MediaItem i
          JOIN LibraryPath lp ON lp.Id = i.LibraryPathId
          JOIN LocalLibrary l ON l.Id = lp.LibraryId
          JOIN MediaVersion v ON v.MovieId = i.Id OR v.EpisodeId = i.Id OR v.MusicVideoId = i.Id OR
               v.OtherVideoId = i.Id OR v.SongId = i.Id OR v.ImageId = i.Id OR v.RemoteStreamId = i.Id
          JOIN MediaFile f ON f.MediaVersionId = v.Id
          WHERE i.Id = ? ORDER BY f.Path LIMIT 129",
    )
    .bind(media_item_id)
    .fetch_all(pool)
    .await?;
    if rows.is_empty() || rows.len() > 128 {
        return Ok(Vec::new());
    }
    let mut paths = std::collections::BTreeSet::new();
    for (root, file) in rows {
        let Some(file) = file else {
            return Ok(Vec::new());
        };
        let path = Path::new(&file);
        let Some(root) = root.as_deref().map(Path::new) else {
            return Ok(Vec::new());
        };
        if !root.is_absolute()
            || !path.starts_with(root)
            || path == root
            || file.len() > 4096
            || file.chars().any(char::is_control)
            || path
                .components()
                .any(|part| matches!(part, Component::ParentDir))
        {
            return Ok(Vec::new());
        }
        for suffix in suffixes.split(',') {
            let Some(extension) = suffix.strip_prefix('.') else {
                return Ok(Vec::new());
            };
            let candidate = path.with_extension(extension);
            if candidate.as_os_str().eq_ignore_ascii_case(path.as_os_str()) {
                continue;
            }
            let Some(name) = candidate.to_str().filter(|s| s.len() <= 4096) else {
                return Ok(Vec::new());
            };
            match tokio::fs::symlink_metadata(&candidate).await {
                Ok(metadata) if metadata.is_file() => {
                    paths.insert(name.to_owned());
                }
                Ok(_) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => return Ok(Vec::new()),
            }
            if paths.len() > 128 {
                return Ok(Vec::new());
            }
        }
    }
    Ok(paths.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;
    #[tokio::test]
    async fn sidecars_follow_new_library_ids_and_declared_extensions() {
        let root = tempfile::tempdir().unwrap();
        let db = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::raw_sql("CREATE TABLE MediaItem(Id INTEGER PRIMARY KEY, LibraryPathId INTEGER);
            CREATE TABLE LibraryPath(Id INTEGER PRIMARY KEY, Path TEXT, LibraryId INTEGER);
            CREATE TABLE LocalLibrary(Id INTEGER PRIMARY KEY);
            CREATE TABLE MediaVersion(Id INTEGER PRIMARY KEY, MovieId INTEGER, EpisodeId INTEGER, MusicVideoId INTEGER,
                OtherVideoId INTEGER, SongId INTEGER, ImageId INTEGER, RemoteStreamId INTEGER);
            CREATE TABLE MediaFile(MediaVersionId INTEGER, Path TEXT);
            INSERT INTO LocalLibrary VALUES(1);
            INSERT INTO MediaItem VALUES(50,1),(51,1),(52,2);
            INSERT INTO MediaVersion(Id,MovieId) VALUES(1,50),(2,51),(3,52);").execute(&db).await.unwrap();
        sqlx::query("INSERT INTO LibraryPath VALUES(1,?,1),(2,?,2)")
            .bind(root.path().to_str())
            .bind(root.path().to_str())
            .execute(&db)
            .await
            .unwrap();
        for (version, file) in [
            (1, "Other.mkv"),
            (2, "Feature.cut.mp4"),
            (3, "Provider.mp4"),
        ] {
            sqlx::query("INSERT INTO MediaFile VALUES(?,?)")
                .bind(version)
                .bind(root.path().join(file).to_str())
                .execute(&db)
                .await
                .unwrap();
        }
        let notes = root.path().join("Feature.cut.notes.json");
        std::fs::write(&notes, b"any payload").unwrap();
        std::fs::write(root.path().join("Feature.cut.labels.txt"), b"").unwrap();
        std::fs::create_dir(root.path().join("Feature.cut.directory")).unwrap();
        std::fs::write(root.path().join("Provider.notes.json"), b"").unwrap();
        assert_eq!(
            discover(&db, 51, ".notes.json,.missing,.directory")
                .await
                .unwrap(),
            [notes.to_str().unwrap()]
        );
        assert_eq!(discover(&db, 51, ".labels.txt").await.unwrap().len(), 1);
        for id in [50, 52, 53] {
            assert!(discover(&db, id, ".notes.json").await.unwrap().is_empty());
        }
        std::fs::remove_file(notes).unwrap();
        assert!(discover(&db, 51, ".notes.json").await.unwrap().is_empty());
    }
}
