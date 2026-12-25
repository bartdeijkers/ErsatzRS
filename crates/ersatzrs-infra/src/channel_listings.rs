//! Channel listing projections shared by HLS, M3U and XMLTV.

use std::collections::HashMap;

use crate::db::{DbPool, DbRow};
use crate::repositories::{SqliteChannelRepository, SqlxResultExt as _};
pub use ersatzrs_core::repositories::ChannelStreamingSpec;
use ersatzrs_core::repositories::{ChannelListingRepository, Result as RepositoryResult};
use ersatzrs_core::xmltv::XmltvProgramme;
use ersatzrs_domain::{FFmpegProfileAudioFormat, FFmpegProfileVideoFormat};
use ersatzrs_time::{DateTime, Utc};
use sqlx::Row;

#[async_trait::async_trait]
impl ChannelListingRepository for SqliteChannelRepository {
    async fn streaming_specs(&self) -> RepositoryResult<HashMap<i64, ChannelStreamingSpec>> {
        load_all_specs(&self.0).await.repository()
    }

    async fn streaming_spec(
        &self,
        channel_id: i64,
    ) -> RepositoryResult<Option<ChannelStreamingSpec>> {
        load_spec(&self.0, channel_id).await.repository()
    }

    async fn logo_paths(&self) -> RepositoryResult<HashMap<i64, String>> {
        load_channel_logo_paths(&self.0).await.repository()
    }

    async fn programmes(
        &self,
        start: DateTime<Utc>,
        finish: DateTime<Utc>,
    ) -> RepositoryResult<Vec<XmltvProgramme>> {
        crate::xmltv::load_xmltv_programmes(&self.0, start, finish)
            .await
            .repository()
    }
}

const SELECT_SPECS_SQL: &str = r#"
    SELECT c."Id"            AS "ChannelId",
           fp."VideoFormat"  AS "VideoFormat",
           fp."AudioFormat"  AS "AudioFormat",
           fp."VideoBitrate" AS "VideoBitrate",
           fp."AudioBitrate" AS "AudioBitrate",
           r."Width"         AS "Width",
           r."Height"        AS "Height"
    FROM "Channel" c
    JOIN "FFmpegProfile" fp ON fp."Id" = c."FFmpegProfileId"
    JOIN "Resolution"    r  ON r."Id"  = fp."ResolutionId"
"#;

/// Load the playlist projections for all channels.
///
/// # Errors
/// Returns the database error if the projection cannot be read or decoded.
pub async fn load_all_specs(
    pool: &DbPool,
) -> Result<HashMap<i64, ChannelStreamingSpec>, sqlx::Error> {
    let rows = sqlx::query(SELECT_SPECS_SQL).fetch_all(pool).await?;
    let mut out = HashMap::with_capacity(rows.len());
    for row in &rows {
        let channel_id: i64 = row.try_get("ChannelId")?;
        out.insert(channel_id, map_spec(row)?);
    }
    Ok(out)
}

/// Look up the projection for a single HLS variant, if present.
///
/// # Errors
/// Returns the database error if the projection cannot be read or decoded.
pub async fn load_spec(
    pool: &DbPool,
    channel_id: i64,
) -> Result<Option<ChannelStreamingSpec>, sqlx::Error> {
    let sql = format!("{SELECT_SPECS_SQL} WHERE c.\"Id\" = ?");
    let row = sqlx::query(crate::db::assert_sql_safe(&sql))
        .bind(channel_id)
        .fetch_optional(pool)
        .await?;
    row.as_ref().map(map_spec).transpose()
}

fn map_spec(row: &DbRow) -> Result<ChannelStreamingSpec, sqlx::Error> {
    let video_int: i32 = row.try_get("VideoFormat")?;
    let audio_int: i32 = row.try_get("AudioFormat")?;
    Ok(ChannelStreamingSpec {
        video_format: map_video_format(video_int),
        audio_format: map_audio_format(audio_int),
        video_bitrate: row.try_get("VideoBitrate")?,
        audio_bitrate: row.try_get("AudioBitrate")?,
        width: row.try_get("Width")?,
        height: row.try_get("Height")?,
    })
}

fn map_video_format(value: i32) -> FFmpegProfileVideoFormat {
    match value {
        1 => FFmpegProfileVideoFormat::H264,
        2 => FFmpegProfileVideoFormat::Hevc,
        3 => FFmpegProfileVideoFormat::Mpeg2Video,
        4 => FFmpegProfileVideoFormat::Av1,
        99 => FFmpegProfileVideoFormat::Copy,
        _ => FFmpegProfileVideoFormat::None,
    }
}

fn map_audio_format(value: i32) -> FFmpegProfileAudioFormat {
    match value {
        1 => FFmpegProfileAudioFormat::Aac,
        2 => FFmpegProfileAudioFormat::Ac3,
        3 => FFmpegProfileAudioFormat::AacLatm,
        99 => FFmpegProfileAudioFormat::Copy,
        _ => FFmpegProfileAudioFormat::None,
    }
}

/// Return the latest non-empty logo path per channel in artwork order.
///
/// # Errors
/// Returns the database error if the projection cannot be read or decoded.
pub async fn load_channel_logo_paths(pool: &DbPool) -> Result<HashMap<i64, String>, sqlx::Error> {
    let rows = sqlx::query(
        r#"SELECT "ChannelId", "Path"
           FROM "Artwork"
           WHERE "ChannelId" IS NOT NULL AND "ArtworkKind" = 2
           ORDER BY "Id""#,
    )
    .fetch_all(pool)
    .await?;

    let mut paths = HashMap::new();
    for row in rows {
        let channel_id: i64 = row.try_get("ChannelId")?;
        let path: Option<String> = row.try_get("Path")?;
        if let Some(path) = path.filter(|path| !path.trim().is_empty()) {
            paths.insert(channel_id, path);
        }
    }

    Ok(paths)
}
