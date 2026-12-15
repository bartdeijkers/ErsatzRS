//! Operator commands are mounted under the existing authenticated machine API.
use super::{app, failure, json, AppState, Path, Response, State, StatusCode};
use axum::{
    http::{header, HeaderValue},
    response::IntoResponse,
    routing::{get, post, put},
    Json, Router,
};
use ersatzrs_core::repositories::jukebox::{
    JukeboxAccess, JukeboxCatalog, JukeboxMonitoring, JukeboxRepository, RequestActor,
    RequestQuery, SourceRights, SystemJukeboxClock,
};
use ersatzrs_core::repositories::ChannelRepository;
use ersatzrs_domain::{jukebox::Review, StreamingEngine};
use ersatzrs_time::Utc;
use serde::Deserialize;

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/jukebox/v1/metrics", get(metrics))
        .route(
            "/api/jukebox/v1/sources/{source}",
            post(issue).delete(revoke),
        )
        .route(
            "/api/jukebox/v1/sources/{source}/channels/{channel}",
            put(grant).delete(ungrant),
        )
        .route(
            "/api/jukebox/v1/channels/{channel}/collection",
            put(collection).delete(disable),
        )
        .route("/api/jukebox/v1/channels/{channel}/requests", get(list))
        .route(
            "/api/jukebox/v1/channels/{channel}/requests/{id}/moderation",
            post(moderate),
        )
}

async fn metrics(State(state): State<AppState>) -> Response {
    json(state.repositories.jukebox.metrics(Utc::now()).await)
}

async fn issue(State(state): State<AppState>, Path(source): Path<String>) -> Response {
    match state.repositories.jukebox.issue(&source).await {
        Ok(bearer) => (
            [(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))],
            Json(serde_json::json!({"bearer":bearer})),
        )
            .into_response(),
        Err(error) => failure(&error),
    }
}
async fn revoke(State(state): State<AppState>, Path(source): Path<String>) -> Response {
    json(state.repositories.jukebox.revoke(&source).await)
}
async fn grant(
    State(state): State<AppState>,
    Path((source, channel)): Path<(String, i64)>,
    Json(rights): Json<SourceRights>,
) -> Response {
    json(
        state
            .repositories
            .jukebox
            .grant(&source, channel, Some(rights))
            .await,
    )
}
async fn ungrant(
    State(state): State<AppState>,
    Path((source, channel)): Path<(String, i64)>,
) -> Response {
    json(
        state
            .repositories
            .jukebox
            .grant(&source, channel, None)
            .await,
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Collection {
    collection_id: i64,
}
async fn collection(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    Json(input): Json<Collection>,
) -> Response {
    match state.repositories.channel.get_with_profile(channel).await {
        Ok(settings) if settings.streaming_engine == StreamingEngine::Next => {
            if ersatzrs_infra::next_engine::indexed_runtime::validate_jukebox_worker()
                .await
                .is_err()
            {
                return (
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({"reason":"next_jukebox_worker_required"})),
                )
                    .into_response();
            }
        }
        Ok(_) => {}
        Err(error) => return failure(&error),
    }
    json(
        state
            .repositories
            .jukebox
            .configure_collection(channel, Some(input.collection_id))
            .await,
    )
}
async fn disable(State(state): State<AppState>, Path(channel): Path<i64>) -> Response {
    json(
        state
            .repositories
            .jukebox
            .configure_collection(channel, None)
            .await,
    )
}
async fn list(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    super::Query(page): super::Query<super::Page>,
) -> Response {
    json(
        state
            .repositories
            .jukebox
            .requests(
                channel,
                RequestActor::Operator,
                RequestQuery::After(page.after),
                Utc::now(),
            )
            .await,
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Moderation {
    decision: String,
}
async fn moderate(
    State(state): State<AppState>,
    Path((channel, id)): Path<(i64, i64)>,
    Json(input): Json<Moderation>,
) -> Response {
    let review = match input.decision.as_str() {
        "approve" => Review::Approve,
        "reject" => Review::Reject,
        "cancel" => Review::Cancel,
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    let result = app::moderate(
        &state.repositories.jukebox,
        &SystemJukeboxClock,
        channel,
        id,
        review,
    )
    .await;
    if let Ok(request) = &result {
        super::schedule_accepted(&state, request).await;
    }
    json(result)
}

pub(crate) fn describe_operator_api(document: &mut serde_json::Value) {
    use serde_json::json;
    let rights = json!({"type":"object","additionalProperties":false,"properties":{
        "can_submit":{"type":"boolean"},"can_cancel":{"type":"boolean"},"automatic_approval":{"type":"boolean"}
    }});
    let collection = json!({"type":"object","required":["collection_id"],"properties":{"collection_id":{"type":"integer"}}});
    let moderation = json!({"type":"object","required":["decision"],"properties":{"decision":{"enum":["approve","reject","cancel"]}}});
    for (tail, method, summary, body) in [
        (
            "metrics",
            "get",
            "Read aggregate jukebox health and queue measurements",
            None,
        ),
        (
            "sources/{source}",
            "post",
            "Issue or rotate an adapter bearer",
            None,
        ),
        (
            "sources/{source}",
            "delete",
            "Revoke a source and its grants",
            None,
        ),
        (
            "sources/{source}/channels/{channel}",
            "put",
            "Set source channel rights",
            Some(rights),
        ),
        (
            "sources/{source}/channels/{channel}",
            "delete",
            "Remove a channel grant",
            None,
        ),
        (
            "channels/{channel}/collection",
            "put",
            "Select a jukebox collection",
            Some(collection),
        ),
        (
            "channels/{channel}/collection",
            "delete",
            "Disable the channel catalogue",
            None,
        ),
        (
            "channels/{channel}/requests",
            "get",
            "List channel requests in ID order",
            None,
        ),
        (
            "channels/{channel}/requests/{id}/moderation",
            "post",
            "Moderate a request",
            Some(moderation),
        ),
    ] {
        let path = format!("/api/jukebox/v1/{tail}");
        let mut op = json!({"summary":summary,"responses":{"200":{"description":"Successful operation"},"401":{"description":"Missing or invalid machine key"}}});
        let mut params = Vec::new();
        for name in tail
            .split('/')
            .filter_map(|s| s.strip_prefix('{')?.strip_suffix('}'))
        {
            params.push(json!({"name":name,"in":"path","required":true,"schema":{"type":if name=="source" {"string"} else {"integer"}}}));
        }
        if method == "get" && tail.ends_with("/requests") {
            params
                .push(json!({"name":"after","in":"query","schema":{"type":"integer","default":0}}));
        }
        if let Some(schema) = body {
            op["requestBody"] =
                json!({"required":true,"content":{"application/json":{"schema":schema}}});
        }
        op["parameters"] = json!(params);
        document["paths"][path][method] = op;
    }
}
