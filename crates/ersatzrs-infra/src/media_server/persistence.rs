//! Persistence shared by Plex, Jellyfin and Emby within each provider's scan transaction.

use crate::repositories::SqlxResultExt as _;
use ersatzrs_core::repositories::Result;
use ersatzrs_domain::{MediaStream, MediaStreamKind};
use sqlx::{Row, Transaction};

pub(crate) async fn ensure_library_path(
    tx: &mut Transaction<'_, crate::db::Db>,
    library_id: i64,
    path: &str,
) -> Result<i64> {
    if let Some(row) = sqlx::query(r#"SELECT "Id" FROM "LibraryPath" WHERE "LibraryId" = ?"#)
        .bind(library_id)
        .fetch_optional(&mut **tx)
        .await
        .repository()?
    {
        return Ok(row.get("Id"));
    }
    let result = sqlx::query(r#"INSERT INTO "LibraryPath" ("LibraryId", "Path") VALUES (?, ?)"#)
        .bind(library_id)
        .bind(path)
        .execute(&mut **tx)
        .await
        .repository()?;
    Ok(crate::db::last_insert_id(result))
}

pub(crate) async fn replace_streams(
    tx: &mut Transaction<'_, crate::db::Db>,
    version_id: i64,
    streams: &[MediaStream],
) -> Result<()> {
    sqlx::query(r#"DELETE FROM "MediaStream" WHERE "MediaVersionId" = ?"#)
        .bind(version_id)
        .execute(&mut **tx)
        .await
        .repository()?;
    for stream in streams {
        sqlx::query(
            r#"INSERT INTO "MediaStream" (
                "Index", "Codec", "Profile", "MediaStreamKind", "Language", "Channels",
                "Title", "Default", "Forced", "MediaVersionId",
                "PixelFormat", "ColorRange", "ColorSpace", "ColorTransfer", "ColorPrimaries",
                "BitsPerRawSample", "AttachedPic", "FileName", "MimeType",
                "Rotation", "MasteringDisplay", "MaxCll", "MaxFall",
                "DolbyVisionProfile", "DolbyVisionBlCompatibilityId",
                "DolbyVisionBlPresent", "DolbyVisionElPresent", "DolbyVisionRpuPresent",
                "DolbyVisionMetadataState", "DolbyVisionMetadataHint"
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(stream.index)
        .bind(&stream.codec)
        .bind(&stream.profile)
        .bind(encode_stream_kind(stream.kind))
        .bind(&stream.language)
        .bind(stream.channels.unwrap_or_default())
        .bind(&stream.title)
        .bind(stream.default)
        .bind(stream.forced)
        .bind(version_id)
        .bind(&stream.pixel_format)
        .bind(&stream.color_range)
        .bind(&stream.color_space)
        .bind(&stream.color_transfer)
        .bind(&stream.color_primaries)
        .bind(stream.bits_per_raw_sample)
        .bind(stream.attached_pic)
        .bind(&stream.file_name)
        .bind(&stream.mime_type)
        .bind(stream.rotation)
        .bind(&stream.mastering_display)
        .bind(stream.max_cll)
        .bind(stream.max_fall)
        .bind(stream.dolby_vision_profile)
        .bind(stream.dolby_vision_bl_compatibility_id)
        .bind(stream.dolby_vision_bl_present)
        .bind(stream.dolby_vision_el_present)
        .bind(stream.dolby_vision_rpu_present)
        .bind(stream.dolby_vision_metadata_state.as_i32())
        .bind(&stream.dolby_vision_metadata_hint)
        .execute(&mut **tx)
        .await
        .repository()?;
    }
    Ok(())
}

const fn encode_stream_kind(kind: MediaStreamKind) -> i32 {
    // Matches ErsatzTV.Core/Domain/MediaItem/MediaStreamKind.cs: 1-based enum.
    match kind {
        MediaStreamKind::Video => 1,
        MediaStreamKind::Audio => 2,
        MediaStreamKind::Subtitle => 3,
        MediaStreamKind::Attachment => 4,
        MediaStreamKind::ExternalSubtitle => 5,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_domain::DolbyVisionMetadataState;

    #[tokio::test]
    async fn library_path_reuses_only_its_library_and_honors_the_caller_transaction() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::query(
            r#"CREATE TABLE "LibraryPath" (
                "Id" INTEGER PRIMARY KEY, "LibraryId" INTEGER NOT NULL, "Path" TEXT
            )"#,
        )
        .execute(&pool)
        .await
        .unwrap();
        let mut tx = pool.begin().await.unwrap();
        let first = ensure_library_path(&mut tx, 1, "plex://1").await.unwrap();
        let reused = ensure_library_path(&mut tx, 1, "new path").await.unwrap();
        let other = ensure_library_path(&mut tx, 2, "plex://1").await.unwrap();
        assert_eq!(reused, first);
        assert_ne!(other, first);
        tx.rollback().await.unwrap();
        let count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "LibraryPath""#)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(count, 0);
    }

    #[tokio::test]
    async fn provider_stream_persistence_round_trips_dolby_vision_and_hdr_fields() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("open provider stream database");
        sqlx::query(
            r#"CREATE TABLE "MediaStream" (
                "Id" INTEGER PRIMARY KEY,
                "Index" INTEGER NOT NULL, "Codec" TEXT, "Profile" TEXT,
                "MediaStreamKind" INTEGER NOT NULL, "Language" TEXT,
                "Channels" INTEGER NOT NULL, "Title" TEXT, "Default" INTEGER NOT NULL,
                "Forced" INTEGER NOT NULL, "MediaVersionId" INTEGER NOT NULL,
                "PixelFormat" TEXT, "ColorRange" TEXT, "ColorSpace" TEXT,
                "ColorTransfer" TEXT, "ColorPrimaries" TEXT,
                "BitsPerRawSample" INTEGER NOT NULL, "AttachedPic" INTEGER NOT NULL,
                "FileName" TEXT, "MimeType" TEXT, "Rotation" INTEGER,
                "MasteringDisplay" TEXT, "MaxCll" INTEGER, "MaxFall" INTEGER,
                "DolbyVisionProfile" INTEGER, "DolbyVisionBlCompatibilityId" INTEGER,
                "DolbyVisionBlPresent" INTEGER, "DolbyVisionElPresent" INTEGER,
                "DolbyVisionRpuPresent" INTEGER,
                "DolbyVisionMetadataState" INTEGER NOT NULL DEFAULT 0,
                "DolbyVisionMetadataHint" TEXT
            )"#,
        )
        .execute(&pool)
        .await
        .expect("create media stream table");

        let stream = MediaStream {
            index: 0,
            kind: MediaStreamKind::Video,
            codec: Some("hevc".to_owned()),
            profile: Some("Main 10".to_owned()),
            rotation: Some(90),
            mastering_display: Some("G(8500,39850)".to_owned()),
            max_cll: Some(1000),
            max_fall: Some(400),
            dolby_vision_profile: Some(8),
            dolby_vision_bl_compatibility_id: Some(1),
            dolby_vision_bl_present: Some(true),
            dolby_vision_el_present: Some(false),
            dolby_vision_rpu_present: Some(true),
            dolby_vision_metadata_state: DolbyVisionMetadataState::Complete,
            ..MediaStream::default()
        };
        let mut tx = pool.begin().await.expect("begin stream replacement");
        replace_streams(&mut tx, 42, &[stream])
            .await
            .expect("replace provider streams");
        tx.commit().await.expect("commit provider streams");

        let row = sqlx::query(
            r#"SELECT "Rotation", "MasteringDisplay", "MaxCll", "MaxFall",
                      "DolbyVisionProfile", "DolbyVisionBlCompatibilityId",
                      "DolbyVisionBlPresent", "DolbyVisionElPresent",
                      "DolbyVisionRpuPresent", "DolbyVisionMetadataState"
               FROM "MediaStream" WHERE "MediaVersionId" = 42"#,
        )
        .fetch_one(&pool)
        .await
        .expect("reload provider stream");

        assert_eq!(row.get::<i32, _>("Rotation"), 90);
        assert_eq!(row.get::<String, _>("MasteringDisplay"), "G(8500,39850)");
        assert_eq!(row.get::<i32, _>("MaxCll"), 1000);
        assert_eq!(row.get::<i32, _>("MaxFall"), 400);
        assert_eq!(row.get::<i32, _>("DolbyVisionProfile"), 8);
        assert_eq!(row.get::<i32, _>("DolbyVisionBlCompatibilityId"), 1);
        assert_eq!(row.get::<i32, _>("DolbyVisionBlPresent"), 1);
        assert_eq!(row.get::<i32, _>("DolbyVisionElPresent"), 0);
        assert_eq!(row.get::<i32, _>("DolbyVisionRpuPresent"), 1);
        assert_eq!(
            row.get::<i32, _>("DolbyVisionMetadataState"),
            DolbyVisionMetadataState::Complete.as_i32()
        );
    }
}
