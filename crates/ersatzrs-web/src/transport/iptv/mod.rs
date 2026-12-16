pub(crate) async fn require_streaming_available(
    axum::extract::State(state): axum::extract::State<crate::host::state::AppState>,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    use axum::response::IntoResponse;
    if state.legacy_streaming_key_configured {
        return (axum::http::StatusCode::SERVICE_UNAVAILABLE,
            "Remove JWT__IssuerSigningKey or JWT:IssuerSigningKey and restart ErsatzRS to enable IPTV and HDHomeRun.").into_response();
    }
    next.run(request).await
}
pub mod guide;
pub mod hls;
pub(crate) mod hls_teletext;
pub mod identifier;
pub(crate) mod legacy_wrapper_admission;
pub mod logos;
pub mod next_canvas;
pub mod next_media;
pub mod next_song_background;
pub mod next_source;
pub mod next_subtitles;
pub mod playlist;
mod retained_stream_buffer;
pub mod stream;
pub mod streaming_specs;
pub mod teletext_accepted_output;
pub mod teletext_binding;
mod teletext_discovery_output;
pub mod teletext_live_output;
pub mod teletext_optional_output;
pub mod teletext_output;
mod teletext_output_observation;
mod teletext_retained_output;
mod teletext_selected_output;
pub(crate) use teletext_selected_output::{
    begin_current_guide_preview_work, observe_selected_teletext_output_with_guide,
    prepare_current_guide_successor as recover_current_guide_for_preview, GuideRuntime,
};
pub mod teletext_source_policy;
mod teletext_source_probe;
mod teletext_startup;
pub mod variant;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};

use crate::host::state::AppState;

/// Private `FFmpeg` routes carry an exact wrapper lifetime independently of the
/// public IPTV query/authentication contract.
#[derive(Debug, Default, serde::Deserialize)]
pub struct LegacyWrapperQuery {
    pub mode: Option<String>,
    pub wrapper_id: Option<uuid::Uuid>,
}

/// Dispatches `/iptv/channel/{file}` between the MPEG-TS stream and the HLS
/// playlist based on the file extension. Ports the routing fanout from
/// `IptvController.GetTransportStreamVideo` / `GetHttpLiveStreamingVideo`.
pub async fn dispatch_channel_request(
    State(state): State<AppState>,
    Path(file): Path<String>,
    headers: HeaderMap,
    Query(query): Query<hls::HlsQuery>,
) -> Response {
    if let Some(channel_number) = file.strip_suffix(".m3u8") {
        return hls::serve_channel_m3u8(&state, channel_number, &headers, &query).await;
    }
    if let Some(channel_number) = file.strip_suffix(".ts") {
        return stream::serve_transport_stream(&state, channel_number, &headers, &query).await;
    }
    StatusCode::NOT_FOUND.into_response()
}

pub async fn get_concat_playlist(
    State(state): State<AppState>,
    Path(channel_number): Path<String>,
    headers: HeaderMap,
    Query(query): Query<LegacyWrapperQuery>,
) -> Response {
    stream::serve_concat_playlist(&state, &channel_number, &headers, &query).await
}

pub async fn get_internal_stream(
    State(state): State<AppState>,
    Path(channel_number): Path<String>,
    Query(query): Query<LegacyWrapperQuery>,
) -> Response {
    stream::serve_internal_legacy_stream_with_query(&state, &channel_number, &query).await
}

/// Refuse an incompatible configured output before any worker or wrapper starts.
/// The command builder separately guards copied AV1 discovered from source metadata.
#[allow(clippy::result_large_err)] // An axum `Response` is the idiomatic handler error here.
async fn validate_profile_output(
    state: &AppState,
    channel_id: i64,
    format: ersatzrs_ffmpeg::OutputFormat,
    deadline: tokio::time::Instant,
) -> Result<(), Response> {
    let profile = tokio::time::timeout_at(
        deadline,
        ersatzrs_infra::playback::load_channel_playback_profile(&state.pool, channel_id),
    )
    .await;
    match profile {
        Ok(Ok(Some(profile))) => {
            if ersatzrs_ffmpeg::profile_encodes_av1(&profile.profile) {
                if let Some(reason) = ersatzrs_ffmpeg::av1_output_error(format) {
                    return Err((StatusCode::UNSUPPORTED_MEDIA_TYPE, reason).into_response());
                }
            }
            Ok(())
        }
        Ok(Ok(None) | Err(_)) => Err(StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        Err(_) => Err(StatusCode::SERVICE_UNAVAILABLE.into_response()),
    }
}
