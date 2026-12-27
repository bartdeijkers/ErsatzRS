//! General API routes from the upstream channel, library, session, resolution,
//! version and maintenance controllers. Authentication precedes extraction.

use super::machine::{parse_json, MachineError};
use crate::host::state::AppState;
use axum::{
    extract::{rejection::JsonRejection, Path, Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use ersatzrs_app::commands::{
    RequestLibraryScan, RequestPlayoutBuildOutcome, RequestScanOutcome, RequestScanRejection,
};
use serde::Deserialize;
use serde_json::{json, Value};

pub async fn version() -> Json<Value> {
    Json(json!({"apiVersion":3, "appVersion":env!("CARGO_PKG_VERSION")}))
}

pub async fn channels(State(state): State<AppState>) -> Result<Json<Vec<Value>>, MachineError> {
    let rows = state.application.channels_for_api().await?;
    Ok(Json(
        rows.into_iter()
            .map(|row| {
                let mode = match row.streaming_mode {
                    1 => "MPEG-TS (Legacy)",
                    2 => "HLS Direct",
                    4 => "HLS Segmenter",
                    5 => "MPEG-TS",
                    _ => "Unknown",
                };
                json!({"id":row.id,"number":row.number,"name":row.name,
            "ffmpegProfile":row.ffmpeg_profile_name,"language":row.preferred_audio_language_code,
            "streamingMode":mode})
            })
            .collect(),
    ))
}

pub async fn resolution(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Response, MachineError> {
    Ok(match state.application.resolution_by_name(&name).await? {
        Some(r) => Json(json!({"id":r.id,"name":r.name,"width":r.width,"height":r.height,"isCustom":r.is_custom})).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    })
}

pub async fn reset(
    State(state): State<AppState>,
    Path(number): Path<String>,
) -> Result<StatusCode, MachineError> {
    use RequestPlayoutBuildOutcome as Outcome;
    Ok(
        match state.application.reset_channel_playout(&number).await? {
            Some(Outcome::Accepted | Outcome::AlreadyQueued) => StatusCode::OK,
            Some(Outcome::AlreadyBuilding) => StatusCode::CONFLICT,
            Some(Outcome::Unavailable { .. }) => StatusCode::SERVICE_UNAVAILABLE,
            None | Some(Outcome::Rejected(_)) => StatusCode::NOT_FOUND,
        },
    )
}

pub async fn stop(
    State(state): State<AppState>,
    Path(number): Path<String>,
) -> Result<StatusCode, MachineError> {
    Ok(if state.application.stop_channel_session(&number).await? {
        StatusCode::NO_CONTENT
    } else {
        StatusCode::NOT_FOUND
    })
}

pub async fn scan(
    State(state): State<AppState>,
    id: Result<Path<i32>, axum::extract::rejection::PathRejection>,
) -> StatusCode {
    // Match the upstream {id:int} route constraint before looking up the library.
    let Ok(Path(id)) = id else {
        return StatusCode::NOT_FOUND;
    };
    match state
        .application
        .request_library_scan(RequestLibraryScan::if_idle(i64::from(id)))
        .await
    {
        RequestScanOutcome::Accepted { .. }
        | RequestScanOutcome::Rejected(RequestScanRejection::AlreadyActive) => StatusCode::OK,
        RequestScanOutcome::Rejected(_) => StatusCode::NOT_FOUND,
        RequestScanOutcome::Unavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShowRequest {
    #[serde(alias = "ShowTitle")]
    show_title: Option<String>,
    #[serde(default, alias = "DeepScan")]
    deep_scan: bool,
}

pub async fn scan_show(
    State(state): State<AppState>,
    id: Result<Path<i32>, axum::extract::rejection::PathRejection>,
    input: Result<Json<ShowRequest>, JsonRejection>,
) -> Result<Response, MachineError> {
    let Ok(Path(id)) = id else {
        return Ok(StatusCode::NOT_FOUND.into_response());
    };
    let request = parse_json(input)?;
    let raw_title = request.show_title.as_deref().unwrap_or_default();
    let title = raw_title.trim();
    let invalid =
        |message: &str| (StatusCode::BAD_REQUEST, Json(json!({"error":message}))).into_response();
    if title.is_empty() {
        return Ok(invalid("ShowTitle is required"));
    }
    Ok(match state.application.scan_show_by_title(i64::from(id), title, request.deep_scan).await? {
        Some(RequestScanOutcome::Accepted { .. }) => StatusCode::OK.into_response(),
        Some(RequestScanOutcome::Unavailable { .. }) => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Some(RequestScanOutcome::Rejected(_)) => invalid("Unable to queue show scan. Library may not exist, may not support single show scanning, or may already be scanning."),
        None => invalid(&format!("Unable to locate show with title {raw_title} in library {id}")),
    })
}

#[derive(Deserialize)]
pub struct MemoryQuery {
    #[serde(default, alias = "Force", deserialize_with = "query_bool")]
    force: bool,
}

// ASP.NET binds Boolean query values case-insensitively. In particular,
// .NET clients stringify a Boolean as "True" or "False".
fn query_bool<'de, D: serde::Deserializer<'de>>(input: D) -> Result<bool, D::Error> {
    let value = String::deserialize(input)?;
    value
        .trim()
        .to_ascii_lowercase()
        .parse()
        .map_err(serde::de::Error::custom)
}

pub async fn release_memory(
    State(state): State<AppState>,
    Query(query): Query<MemoryQuery>,
) -> Result<StatusCode, MachineError> {
    state.application.release_idle_memory(query.force).await?;
    Ok(StatusCode::OK)
}

pub(crate) fn describe(document: &mut Value) {
    for (path, method, operation, status, errors) in [
        ("/api/version", "get", "GetVersion", "200", &[][..]),
        ("/api/channels", "get", "GetAllChannels", "200", &[500][..]),
        (
            "/api/channels/{channelNumber}/playout/reset",
            "post",
            "ResetPlayout",
            "200",
            &[404, 409, 500, 503][..],
        ),
        (
            "/api/session/{channelNumber}",
            "delete",
            "StopSession",
            "204",
            &[400, 404, 500][..],
        ),
        (
            "/api/ffmpeg/resolution/by-name/{name}",
            "get",
            "GetResolutionByName",
            "200",
            &[404, 500][..],
        ),
        (
            "/api/libraries/{id}/scan",
            "post",
            "ScanLibrary",
            "200",
            &[404, 503][..],
        ),
        (
            "/api/libraries/{id}/scan-show",
            "post",
            "ScanShow",
            "200",
            &[400, 404, 413, 415, 500, 503][..],
        ),
        (
            "/api/maintenance/gc",
            "get",
            "ReleaseMemory",
            "200",
            &[400, 500][..],
        ),
    ] {
        let mut entry = json!({"operationId":operation,"responses":{(status):{"description":"Completed"},"401":{"description":"API key required"}}});
        for code in errors {
            let description = match code {
                400 => "Invalid request or unsupported scan",
                404 => "Requested resource does not exist",
                409 => "Playout build already in progress",
                413 => "Request body too large",
                415 => "Expected application/json",
                503 => "Worker unavailable",
                _ => "Operation failed",
            };
            entry["responses"][code.to_string()] = json!({"description":description});
        }
        if let Some((_, tail)) = path.split_once('{') {
            let name = tail.split('}').next().unwrap_or_default();
            let schema = if name == "id" {
                json!({"type":"integer","format":"int32"})
            } else {
                json!({"type":"string"})
            };
            entry["parameters"] =
                json!([{"name":name,"in":"path","required":true,"schema":schema}]);
        }
        if operation == "ScanShow" {
            entry["responses"]["400"]["content"] = json!({
                "application/json":{"schema":{"oneOf":[{"type":"string"},
                    {"type":"object","required":["error"],"properties":{"error":{"type":"string"}}}]}}
            });
            entry["requestBody"] = json!({"required":true,"content":{"application/json":{"schema":{"type":"object","required":["showTitle"],"properties":{"showTitle":{"type":"string","minLength":1},"deepScan":{"type":"boolean","default":false}}}}}});
        } else if operation == "ReleaseMemory" {
            entry["parameters"] =
                json!([{"name":"force","in":"query","schema":{"type":"boolean","default":false}}]);
        }
        document["paths"][path][method] = entry;
    }
    describe_responses(document);
}

fn describe_responses(document: &mut Value) {
    let id = json!({"type":"integer","format":"int64"});
    let string = json!({"type":"string"});
    let schemas = &mut document["components"]["schemas"];
    schemas["ChannelModel"] = json!({
        "type":"object","required":["id","number","name","ffmpegProfile","language","streamingMode"],
        "properties":{"id":id,"number":string,"name":string,"ffmpegProfile":string,
            "language":{"type":["string","null"]},"streamingMode":string}
    });
    schemas["ResolutionModel"] = json!({
        "type":"object","required":["id","name","width","height","isCustom"],
        "properties":{"id":id,"name":string,"width":{"type":"integer"},
            "height":{"type":"integer"},"isCustom":{"type":"boolean"}}
    });
    schemas["VersionModel"] = json!({
        "type":"object","required":["appVersion","apiVersion"],
        "properties":{"appVersion":string,"apiVersion":{"type":"integer"}}
    });
    schemas["SmartCollectionModel"] = json!({
        "type":"object","required":["id","name","query"],
        "properties":{"id":id,"name":string,"query":string}
    });
    schemas["FfmpegProfileModel"] = profile_response_schema();
    let profile_id = json!({"type":"object","required":["id","ffmpegProfileId"],
        "properties":{"id":id,"ffmpegProfileId":id}});
    let unit = json!({"type":"object","maxProperties":0});
    for (path, method, schema) in [
        (
            "/api/version",
            "get",
            json!({"$ref":"#/components/schemas/VersionModel"}),
        ),
        (
            "/api/channels",
            "get",
            json!({"type":"array","items":{"$ref":"#/components/schemas/ChannelModel"}}),
        ),
        (
            "/api/ffmpeg/resolution/by-name/{name}",
            "get",
            json!({"$ref":"#/components/schemas/ResolutionModel"}),
        ),
        (
            "/api/ffmpeg/profiles",
            "get",
            json!({"type":"array","items":{"$ref":"#/components/schemas/FfmpegProfileModel"}}),
        ),
        ("/api/ffmpeg/profiles/new", "post", profile_id.clone()),
        ("/api/ffmpeg/profiles/update", "put", profile_id),
        ("/api/ffmpeg/delete/{id}", "delete", unit.clone()),
        (
            "/api/collections/smart",
            "get",
            json!({"type":"array","items":{"$ref":"#/components/schemas/SmartCollectionModel"}}),
        ),
        (
            "/api/collections/smart/new",
            "post",
            json!({"type":"object","required":["id"],"properties":{"id":id}}),
        ),
        (
            "/api/collections/smart/update",
            "put",
            json!({"type":"object","required":["id","smartCollectionId"],
            "properties":{"id":id,"smartCollectionId":id}}),
        ),
        ("/api/collections/smart/delete/{id}", "delete", unit.clone()),
        ("/api/maintenance/empty_trash", "post", unit),
    ] {
        document["paths"][path][method]["responses"]["200"]["content"] =
            json!({"application/json":{"schema":schema}});
    }
}

// Read models use display names for resolution and enums, while mutations
// accept numeric enum values and a resolution ID.
fn profile_response_schema() -> Value {
    let mut properties = serde_json::Map::new();
    for (kind, names) in [
        (
            "integer",
            &[
                "id",
                "threadCount",
                "videoBitrate",
                "videoBufferSize",
                "audioBitrate",
                "audioBufferSize",
                "audioChannels",
                "audioSampleRate",
            ][..],
        ),
        (
            "string",
            &[
                "name",
                "hardwareAcceleration",
                "vaapiDriver",
                "resolution",
                "scalingBehavior",
                "videoFormat",
                "bitDepth",
                "tonemapAlgorithm",
                "audioFormat",
                "normalizeLoudnessMode",
            ][..],
        ),
        ("boolean", &["allowBFrames", "normalizeFramerate"][..]),
    ] {
        for name in names {
            properties.insert((*name).to_owned(), json!({"type":kind}));
        }
    }
    let required = properties.keys().cloned().collect::<Vec<_>>();
    for name in ["vaapiDisplay", "vaapiDevice", "videoProfile", "videoPreset"] {
        properties.insert(name.to_owned(), json!({"type":"string"}));
    }
    properties.insert(
        "qsvExtraHardwareFrames".to_owned(),
        json!({"type":"integer"}),
    );
    properties.insert("deinterlaceVideo".to_owned(), json!({"type":"boolean"}));
    json!({"type":"object","required":required,"properties":properties})
}
