//! Active programme for direct IPTV, HLS and playback preview.

use std::time::Duration;

use ersatzrs_core::repositories::{ActivePlayback, ActiveRemoteStream, RepositoryError, Result};
use ersatzrs_time::{DateTime, NaiveDateTime, Utc};
use sqlx::Row;

use crate::{
    channel_playout::{load_channel_playout_context, ChannelPlayoutContext},
    db::{DbPool, DbRow},
    remote_stream::decode_persisted_liveness,
    repositories::{
        common::{decode_optional_enum_column, encode_datetime, try_decode_duration_text},
        SqlxResultExt as _,
    },
};

pub(super) async fn load(
    pool: &DbPool,
    channel_id: i64,
    now: DateTime<Utc>,
) -> Result<Option<ActivePlayback>> {
    let Some(playout_context) = load_channel_playout_context(pool, channel_id).await? else {
        return Ok(None);
    };
    let source_now = playout_context.source_time(now)?;
    let now_text = encode_datetime(source_now);
    let row = sqlx::query(
        r#"SELECT mf."Path" AS "MediaPath",
                  mf."Id" AS "MediaFileId",
                  pi."Id" AS "PlayoutItemId",
                  pi."JukeboxRequestId",
                  pi."MediaItemId" AS "MediaItemId",
                  mv."Id" AS "MediaVersionId",
                  mv."Duration" AS "ContentDuration",
                  pi."InPoint" AS "InPoint",
                  pi."OutPoint" AS "OutPoint",
                  pi."Start" AS "PlayoutStart",
                  pi."Finish" AS "PlayoutFinish",
                  pi."DisableWatermarks" AS "DisableWatermarks",
                  pi."PreferredAudioLanguageCode" AS "PreferredAudioLanguageCode",
                  pi."PreferredAudioTitle" AS "PreferredAudioTitle",
                  pi."PreferredSubtitleLanguageCode" AS "PreferredSubtitleLanguageCode",
                  pi."SubtitleMode" AS "SubtitleMode",
                  pi."MediaVersionId" AS "PinnedMediaVersionId",
                  pi."VideoStreamIndex" AS "VideoStreamIndex",
                  pi."AudioStreamIndex" AS "AudioStreamIndex",
                  pi."SubtitleStreamIndex" AS "SubtitleStreamIndex",
                  rs."Url" AS "RemoteUrl",
                  rs."Id" AS "RemoteStreamId",
                  rs."AddonId" AS "RemoteAddonId",
                  rs."Script" AS "RemoteLegacyScript",
                  rs."Duration" AS "RemoteDuration",
                  rs."FallbackQuery" AS "RemoteFallbackQuery",
                  rs."Liveness" AS "RemoteLiveness",
                  rs."IsLive" AS "RemoteIsLive"
           FROM "PlayoutItem" pi
           JOIN "Playout" p ON p."Id" = pi."PlayoutId"
           JOIN "MediaVersion" mv ON (
                  mv."MovieId" = pi."MediaItemId"
               OR mv."EpisodeId" = pi."MediaItemId"
               OR mv."MusicVideoId" = pi."MediaItemId"
               OR mv."OtherVideoId" = pi."MediaItemId"
               OR mv."RemoteStreamId" = pi."MediaItemId"
               OR mv."SongId" = pi."MediaItemId"
               OR mv."ImageId" = pi."MediaItemId"
           ) AND (pi."MediaVersionId" IS NULL OR mv."Id" = pi."MediaVersionId")
           JOIN "MediaFile" mf ON mf."MediaVersionId" = mv."Id"
           LEFT JOIN "RemoteStream" rs ON rs."Id" = mv."RemoteStreamId"
           WHERE p."ChannelId" = ?
             AND pi."Start" <= ?
             AND pi."Finish" > ?
             AND mf."Path" IS NOT NULL
           ORDER BY pi."Start" DESC, pi."Id" DESC, mv."Id"
           LIMIT 1"#,
    )
    .bind(playout_context.source_channel_id)
    .bind(&now_text)
    .bind(&now_text)
    .fetch_optional(pool)
    .await
    .repository()?;
    row.as_ref()
        .map(|row| decode(row, playout_context))
        .transpose()
}

fn decode(row: &DbRow, playout_context: ChannelPlayoutContext) -> Result<ActivePlayback> {
    let timestamp = |column| {
        let value = decode_active_item_column::<String>(row, column)?;
        let instant =
            NaiveDateTime::parse_from_str(&value, "%Y-%m-%d %H:%M:%S%.f").map_err(|_| {
                RepositoryError::Decode {
                    kind: "active playback item",
                    value: format!("{column}: invalid timestamp"),
                }
            })?;
        playout_context.target_time(instant.and_utc())
    };
    let duration = |column| parse_duration_text(&decode_active_item_column::<String>(row, column)?);
    Ok(ActivePlayback {
        playout_item_id: decode_active_item_column(row, "PlayoutItemId")?,
        jukebox_request_id: decode_active_item_column(row, "JukeboxRequestId")?,
        media_path: decode_active_item_column(row, "MediaPath")?,
        media_item_id: decode_active_item_column(row, "MediaItemId")?,
        media_version_id: decode_active_item_column(row, "MediaVersionId")?,
        media_file_id: decode_active_item_column(row, "MediaFileId")?,
        content_duration: duration("ContentDuration")?,
        in_point: duration("InPoint")?,
        out_point: duration("OutPoint")?,
        playout_start: timestamp("PlayoutStart")?,
        playout_finish: timestamp("PlayoutFinish")?,
        disable_watermarks: decode_active_item_bool(row, "DisableWatermarks")?,
        preferred_audio_language_code: decode_active_item_column(
            row,
            "PreferredAudioLanguageCode",
        )?,
        preferred_audio_title: decode_active_item_column(row, "PreferredAudioTitle")?,
        preferred_subtitle_language_code: decode_active_item_column(
            row,
            "PreferredSubtitleLanguageCode",
        )?,
        subtitle_mode: decode_optional_enum_column(
            "active playback subtitle mode",
            row,
            "SubtitleMode",
        )?,
        has_pinned_stream_selection: decode_active_item_column::<Option<i64>>(
            row,
            "PinnedMediaVersionId",
        )?
        .is_some(),
        video_stream_index: decode_active_item_column(row, "VideoStreamIndex")?,
        audio_stream_index: decode_active_item_column(row, "AudioStreamIndex")?,
        subtitle_stream_index: decode_active_item_column(row, "SubtitleStreamIndex")?,
        remote: remote_stream(row)?,
    })
}

fn parse_duration_text(text: &str) -> Result<Duration> {
    try_decode_duration_text(text)?
        .to_std()
        .map_err(|error| RepositoryError::Decode {
            kind: "active playback item duration",
            value: error.to_string(),
        })
}

fn remote_stream(row: &DbRow) -> Result<Option<ActiveRemoteStream>> {
    let remote_url = decode_active_item_column::<Option<String>>(row, "RemoteUrl")?;
    let remote_addon = decode_active_item_column::<Option<String>>(row, "RemoteAddonId")?;
    let remote_legacy_script =
        decode_active_item_column::<Option<String>>(row, "RemoteLegacyScript")?;
    if remote_legacy_script.is_some() {
        return Err(RepositoryError::Decode {
            kind: "active remote stream",
            value: "legacy script source requires migration to an add-on".to_owned(),
        });
    }
    if remote_url.is_none() && remote_addon.is_none() {
        return Ok(None);
    }
    let is_live = decode_active_item_bool(row, "RemoteIsLive")?;
    let liveness =
        decode_persisted_liveness(decode_active_item_column(row, "RemoteLiveness")?, is_live)
            .map_err(|error| RepositoryError::Decode {
                kind: "active remote stream",
                value: error.to_string(),
            })?;
    Ok(Some(ActiveRemoteStream {
        id: decode_active_item_column(row, "RemoteStreamId")?,
        url: remote_url,
        addon: remote_addon,
        duration: decode_active_item_column(row, "RemoteDuration")?,
        fallback_query: decode_active_item_column(row, "RemoteFallbackQuery")?,
        liveness,
        is_live,
    }))
}

fn decode_active_item_column<T>(row: &DbRow, column: &'static str) -> Result<T>
where
    for<'row> T: sqlx::Decode<'row, crate::db::Db> + sqlx::Type<crate::db::Db>,
{
    row.try_get(column)
        .map_err(|error| RepositoryError::Decode {
            kind: "active playback item",
            value: format!("{column}: {error}"),
        })
}

fn decode_active_item_bool(row: &DbRow, column: &'static str) -> Result<bool> {
    let value = decode_active_item_column::<i64>(row, column)?;
    match value {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(RepositoryError::Decode {
            kind: "active playback item",
            value: format!("{column}: expected 0 or 1, found {value}"),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_playback_duration_rejects_empty_fraction() {
        assert!(matches!(
            parse_duration_text("00:00:01."),
            Err(RepositoryError::Decode { .. })
        ));
        assert_eq!(
            parse_duration_text("00:00:01").expect("parse whole-second duration"),
            Duration::from_secs(1)
        );
        assert_eq!(
            parse_duration_text("00:00:01.5").expect("parse fractional duration"),
            Duration::from_millis(1_500)
        );
    }
}
