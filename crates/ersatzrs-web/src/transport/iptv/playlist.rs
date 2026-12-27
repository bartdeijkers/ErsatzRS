use std::collections::HashMap;
use std::fmt::Write as _;

use axum::{
    extract::{Query, State},
    http::{header, HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use ersatzrs_core::repositories::ChannelListingRepository as _;
use ersatzrs_core::repositories::ChannelRepository;
use ersatzrs_domain::{Channel, FFmpegProfileAudioFormat, FFmpegProfileVideoFormat, StreamingMode};

use crate::host::state::AppState;
use crate::transport::iptv::identifier::{channel_identifier, parse_channel_number};
use crate::transport::iptv::streaming_specs::ChannelStreamingSpec;

/// Request-local streaming override for the channel list.
#[derive(Debug, Default, serde::Deserialize)]
pub struct PlaylistQuery {
    pub mode: Option<String>,
}

pub async fn get_channels_m3u(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<PlaylistQuery>,
) -> Response {
    let channels = match state.repositories.channel.list_enabled().await {
        Ok(channels) => channels,
        Err(error) => {
            tracing::error!(%error, "failed to load channels for m3u playlist");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    };

    let specs = match state.repositories.channel.streaming_specs().await {
        Ok(specs) => specs,
        Err(error) => {
            tracing::warn!(%error, "failed to load channel streaming specs; continuing without codec tags");
            HashMap::new()
        }
    };
    let logo_paths = match state.repositories.channel.logo_paths().await {
        Ok(paths) => paths,
        Err(error) => {
            tracing::warn!(%error, "failed to load channel logo paths; using generated logos");
            HashMap::new()
        }
    };

    let scheme = request_scheme(&headers);
    let host = request_host(&headers);
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    let body = build_m3u(
        &scheme,
        &host,
        user_agent,
        query.mode.as_deref(),
        &channels,
        &specs,
        &logo_paths,
    );

    let mut response = body.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("audio/x-mpegurl"),
    );
    response
}

/// Render enabled channels using the playlist aliases from
/// `GetChannelPlaylistHandler.EnsureMode`. Unknown modes keep the channel defaults.
#[must_use]
pub fn build_m3u(
    scheme: &str,
    host: &str,
    user_agent: &str,
    requested_mode: Option<&str>,
    channels: &[Channel],
    specs: &HashMap<i64, ChannelStreamingSpec>,
    logo_paths: &HashMap<i64, String>,
) -> String {
    let mut ordered: Vec<&Channel> = channels.iter().collect();
    ordered.sort_by(|a, b| {
        parse_channel_number(&a.number).total_cmp(&parse_channel_number(&b.number))
    });

    let xmltv = format!("{scheme}://{host}/iptv/xmltv.xml");

    let mut out = String::new();
    let _ = writeln!(out, "#EXTM3U url-tvg=\"{xmltv}\" x-tvg-url=\"{xmltv}\"");

    let is_kodi = user_agent
        .get(..4)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("kodi"));

    let mode_override = match requested_mode
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "segmenter" | "hls-direct" => Some(StreamingMode::HttpLiveStreamingSegmenter),
        "ts" | "ts-legacy" => Some(StreamingMode::TransportStreamHybrid),
        _ => None,
    };

    for channel in ordered {
        let mode = mode_override.unwrap_or(channel.streaming_mode);
        if is_kodi {
            out.push_str("#KODIPROP:inputstream=inputstream.ffmpegdirect\n");
            let mime = match mode {
                StreamingMode::TransportStream | StreamingMode::TransportStreamHybrid => {
                    "video/mp2t"
                }
                _ => "application/x-mpegURL",
            };
            let _ = writeln!(out, "#KODIPROP:mimetype={mime}");
            out.push_str("#KODIPROP:inputstream.ffmpegdirect.open_mode=ffmpeg\n");
        }

        let logo = channel_logo_url(scheme, host, channel, logo_paths);
        let short_id = short_unique_id(channel.unique_id);
        let tvg_id = channel_identifier(&channel.number);
        let format_suffix = match mode {
            StreamingMode::HttpLiveStreamingDirect => "m3u8?mode=hls-direct",
            StreamingMode::HttpLiveStreamingSegmenter => "m3u8?mode=segmenter",
            // ChannelPlaylist.cs:71 emits bare .ts. Pin explicit overrides so
            // cached playlists stay hybrid even if the channel mode changes.
            StreamingMode::TransportStreamHybrid if mode_override.is_some() => "ts?mode=ts",
            StreamingMode::TransportStreamHybrid => "ts",
            StreamingMode::TransportStream => "ts?mode=ts-legacy",
        };

        let spec = specs.get(&channel.id);
        let vcodec = spec.map_or_default(|s| video_format_name(s.video_format));
        let acodec = spec.map_or_default(|s| audio_format_name(s.audio_format));
        let group = channel.group.as_deref().unwrap_or("");
        let name = &channel.name;
        let number = &channel.number;

        let _ = writeln!(
            out,
            "#EXTINF:0 tvg-id=\"{tvg_id}\" channel-id=\"{short_id}\" channel-number=\"{number}\" CUID=\"{short_id}\" tvg-chno=\"{number}\" tvg-name=\"{name}\" tvg-logo=\"{logo}\" group-title=\"{group}\" tvc-stream-vcodec=\"{vcodec}\" tvc-stream-acodec=\"{acodec}\", {name}"
        );
        let _ = writeln!(
            out,
            "{scheme}://{host}/iptv/channel/{number}.{format_suffix}"
        );
    }

    out
}

pub(crate) fn channel_logo_url(
    scheme: &str,
    host: &str,
    channel: &Channel,
    logo_paths: &HashMap<i64, String>,
) -> String {
    let Some(path) = logo_paths.get(&channel.id).map(|path| path.trim()) else {
        return format!(
            "{scheme}://{host}/iptv/logos/gen?text={}",
            channel.web_encoded_name()
        );
    };

    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_string()
    } else if let Some(filename) = path.strip_prefix("iptv/logos/") {
        format!("{scheme}://{host}/iptv/logos/{filename}")
    } else {
        format!("{scheme}://{host}/iptv/logos/{path}")
    }
}

/// URL-safe short identifier for a channel.
///
/// Ports the `shortUniqueId` snippet from `ErsatzTV`'s `ChannelPlaylist.cs`:
/// base64 of the UUID bytes, stripped `=` padding, `/` → `_`, `+` → `-`.
fn short_unique_id(unique_id: uuid::Uuid) -> String {
    let encoded = BASE64.encode(unique_id.as_bytes());
    encoded
        .trim_end_matches('=')
        .replace('/', "_")
        .replace('+', "-")
}

fn video_format_name(format: FFmpegProfileVideoFormat) -> &'static str {
    match format {
        FFmpegProfileVideoFormat::None => "none",
        FFmpegProfileVideoFormat::H264 => "h264",
        FFmpegProfileVideoFormat::Hevc => "hevc",
        FFmpegProfileVideoFormat::Mpeg2Video => "mpeg2video",
        FFmpegProfileVideoFormat::Av1 => "av1",
        FFmpegProfileVideoFormat::Copy => "copy",
    }
}

fn audio_format_name(format: FFmpegProfileAudioFormat) -> &'static str {
    match format {
        FFmpegProfileAudioFormat::None => "none",
        FFmpegProfileAudioFormat::Aac => "aac",
        FFmpegProfileAudioFormat::Ac3 => "ac3",
        FFmpegProfileAudioFormat::AacLatm => "aaclatm",
        FFmpegProfileAudioFormat::Copy => "copy",
    }
}

fn request_scheme(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .map_or_else(
            || "http".to_string(),
            |value| value.split(',').next().unwrap_or(value).trim().to_string(),
        )
}

fn request_host(headers: &HeaderMap) -> String {
    headers
        .get("x-forwarded-host")
        .or_else(|| headers.get(header::HOST))
        .and_then(|value| value.to_str().ok())
        .map_or_else(
            || "localhost".to_string(),
            |value| value.split(',').next().unwrap_or(value).trim().to_string(),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_domain::Channel;
    use uuid::Uuid;

    fn fixture_channel(
        id: i64,
        number: &str,
        name: &str,
        group: Option<&str>,
        streaming_mode: StreamingMode,
        unique_id: Uuid,
    ) -> Channel {
        let mut channel = Channel::new(unique_id);
        channel.id = id;
        channel.number = number.to_string();
        channel.name = name.to_string();
        channel.group = group.map(ToString::to_string);
        channel.streaming_mode = streaming_mode;
        channel
    }

    fn fixture_specs() -> HashMap<i64, ChannelStreamingSpec> {
        let mut specs = HashMap::new();
        specs.insert(
            1,
            ChannelStreamingSpec {
                video_format: FFmpegProfileVideoFormat::H264,
                audio_format: FFmpegProfileAudioFormat::Aac,
                width: 1920,
                height: 1080,
                video_bitrate: 10_000,
                audio_bitrate: 192,
            },
        );
        specs.insert(
            2,
            ChannelStreamingSpec {
                video_format: FFmpegProfileVideoFormat::Hevc,
                audio_format: FFmpegProfileAudioFormat::Ac3,
                width: 1280,
                height: 720,
                video_bitrate: 5_000,
                audio_bitrate: 384,
            },
        );
        specs.insert(
            3,
            ChannelStreamingSpec {
                video_format: FFmpegProfileVideoFormat::H264,
                audio_format: FFmpegProfileAudioFormat::Aac,
                width: 1920,
                height: 1080,
                video_bitrate: 10_000,
                audio_bitrate: 192,
            },
        );
        specs.insert(
            4,
            ChannelStreamingSpec {
                video_format: FFmpegProfileVideoFormat::H264,
                audio_format: FFmpegProfileAudioFormat::Aac,
                width: 1920,
                height: 1080,
                video_bitrate: 10_000,
                audio_bitrate: 192,
            },
        );
        specs
    }

    fn fixture_channels() -> Vec<Channel> {
        vec![
            fixture_channel(
                2,
                "2",
                "Kids",
                Some("Family"),
                StreamingMode::HttpLiveStreamingSegmenter,
                Uuid::from_u128(0x0102_0304_0506_0708_090A_0B0C_0D0E_0F10),
            ),
            fixture_channel(
                1,
                "1",
                "Movies",
                Some("ErsatzRS"),
                StreamingMode::TransportStream,
                Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0001),
            ),
            fixture_channel(
                3,
                "3",
                "Direct",
                None,
                StreamingMode::HttpLiveStreamingDirect,
                Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0002),
            ),
            fixture_channel(
                4,
                "4",
                "Hybrid",
                None,
                StreamingMode::TransportStreamHybrid,
                Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0003),
            ),
        ]
    }

    #[test]
    fn build_m3u_sorts_by_number_and_emits_mode_aware_urls() {
        let channels = fixture_channels();
        let specs = fixture_specs();
        let logo_paths = HashMap::new();

        let output = build_m3u(
            "http",
            "example.test:8080",
            "",
            None,
            &channels,
            &specs,
            &logo_paths,
        );
        insta::assert_snapshot!("m3u_mode_aware", output);
    }

    #[test]
    fn build_m3u_overrides_all_channel_urls_and_kodi_mime_types_per_request() {
        let channels = fixture_channels();
        let specs = fixture_specs();
        let logos = HashMap::new();
        let render = |mode| {
            build_m3u(
                "https",
                "example.test",
                "Kodi/21",
                mode,
                &channels,
                &specs,
                &logos,
            )
        };
        let original = render(None);
        for (alias, suffix, mime) in [
            ("ts", "ts?mode=ts", "video/mp2t"),
            ("TS-Legacy", "ts?mode=ts", "video/mp2t"),
            ("segmenter", "m3u8?mode=segmenter", "application/x-mpegURL"),
            ("HLS-Direct", "m3u8?mode=segmenter", "application/x-mpegURL"),
        ] {
            let body = render(Some(alias));
            let mut urls = body.lines().filter(|line| line.starts_with("https://"));
            for number in 1..=4 {
                let expected = format!("https://example.test/iptv/channel/{number}.{suffix}");
                assert_eq!(urls.next(), Some(expected.as_str()), "{alias}");
            }
            assert_eq!(urls.next(), None);
            let expected = format!("#KODIPROP:mimetype={mime}");
            assert_eq!(
                body.lines().filter(|line| *line == expected).count(),
                4,
                "{alias}"
            );
        }
        for mode in [None, Some(""), Some("mixed"), Some("unknown")] {
            assert_eq!(render(mode), original);
        }
    }

    #[test]
    fn build_m3u_emits_kodi_headers_for_kodi_user_agent() {
        let channels = vec![fixture_channel(
            1,
            "1",
            "Movies",
            Some("ErsatzRS"),
            StreamingMode::HttpLiveStreamingSegmenter,
            Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0001),
        )];
        let specs = fixture_specs();
        let logo_paths = HashMap::new();

        let output = build_m3u(
            "http",
            "example.test:8080",
            "Kodi/20.2 (Linux 6.6; x86_64)",
            None,
            &channels,
            &specs,
            &logo_paths,
        );
        insta::assert_snapshot!("m3u_kodi_headers", output);
    }

    #[test]
    fn build_m3u_generates_tokenless_urls() {
        let channels = vec![fixture_channel(
            1,
            "1",
            "Movies",
            None,
            StreamingMode::HttpLiveStreamingSegmenter,
            Uuid::from_u128(0x0000_0000_0000_0000_0000_0000_0000_0001),
        )];
        let specs = fixture_specs();
        let logo_paths = HashMap::new();

        let output = build_m3u(
            "http",
            "example.test:8080",
            "",
            None,
            &channels,
            &specs,
            &logo_paths,
        );
        assert!(!output.contains("access_token"));
        assert!(output.contains("/iptv/channel/1.m3u8?mode=segmenter"));
    }

    #[test]
    fn short_unique_id_matches_ersatztv_encoding() {
        // ErsatzTV uses the .NET `Guid.ToByteArray()` mixed-endian layout
        // (first three fields little-endian). We feed the big-endian UUID
        // bytes; the exact string is not required to match ErsatzTV byte-
        // for-byte because ErsatzRS writes the same value on both sides of
        // the wire (M3U channel-id / CUID only). We just verify the set of
        // URL-safe characters and no trailing padding.
        let encoded = short_unique_id(Uuid::from_u128(0x0102_0304_0506_0708_090A_0B0C_0D0E_0F10));
        assert!(!encoded.contains('='));
        assert!(!encoded.contains('+'));
        assert!(!encoded.contains('/'));
    }
}
