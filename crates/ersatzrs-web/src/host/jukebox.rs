//! Management-listener HTTP adapter for ADR 0141.
mod admin;
pub(crate) mod admin_data;
mod operator;
pub(super) mod viewer;
pub(super) use operator::describe_operator_api;

use super::state::AppState;
use axum::{
    extract::{DefaultBodyLimit, Path, Query, Request, State},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{
        sse::{Event, KeepAlive, Sse},
        IntoResponse, Response,
    },
    routing::{get, post},
    Extension, Json, Router,
};
use ersatzrs_app::jukebox::{self as app, SourceGrant, ViewerRequest};
use ersatzrs_core::repositories::{
    jukebox::{JukeboxAccess, RequestQuery, SubmitOutcome, SystemJukeboxClock},
    RepositoryError,
};
use ersatzrs_infra::repositories::SqliteJukeboxRepository;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::time::Duration;

#[derive(Clone)]
struct Session {
    grant: SourceGrant,
    digest: [u8; 32],
}

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route("/jukebox/v1/channels/{channel}/catalog", get(catalog))
        .route(
            "/jukebox/v1/channels/{channel}/requests",
            get(list).post(submit),
        )
        .route("/jukebox/v1/channels/{channel}/requests/{id}", get(status))
        .route(
            "/jukebox/v1/channels/{channel}/requests/{id}/cancel",
            post(cancel),
        )
        .route("/jukebox/v1/channels/{channel}/events", get(events))
        .merge(operator::routes())
        .merge(admin::routes())
        .layer(DefaultBodyLimit::max(16 * 1024))
}

pub(super) async fn authenticate(
    State(store): State<SqliteJukeboxRepository>,
    mut request: Request,
    next: Next,
) -> Response {
    let path = request.uri().path();
    if path != "/jukebox" && !path.starts_with("/jukebox/") {
        return next.run(request).await;
    }
    if path
        .strip_prefix("/jukebox/watch/")
        .is_some_and(|id| id.parse::<i64>().is_ok())
    {
        return next.run(request).await;
    }
    let Some((channel, route)) = path
        .strip_prefix("/jukebox/v1/channels/")
        .and_then(|tail| tail.split_once('/'))
    else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let Ok(channel_id) = channel.parse::<i64>() else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let mut values = request.headers().get_all(header::AUTHORIZATION).iter();
    let bearer = values
        .next()
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "));
    let Some(bearer) = bearer.filter(|s| s.len() == 43 && values.next().is_none()) else {
        return StatusCode::UNAUTHORIZED.into_response();
    };
    let digest: [u8; 32] = Sha256::digest(bearer.as_bytes()).into();
    let (source_id, rights) = match store.resolve(&digest, channel_id).await {
        Ok(Some(authorized)) => authorized,
        Ok(None) => return StatusCode::UNAUTHORIZED.into_response(),
        Err(_) => return StatusCode::SERVICE_UNAVAILABLE.into_response(),
    };
    if request.method() == axum::http::Method::POST
        && ((route == "requests" && !rights.can_submit)
            || (route.ends_with("/cancel") && !rights.can_cancel))
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    request.headers_mut().remove(header::AUTHORIZATION);
    request.extensions_mut().insert(Session {
        digest,
        grant: SourceGrant {
            channel_id,
            source_id,
            rights,
        },
    });
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    response
}

fn failure(error: &RepositoryError) -> Response {
    let (status, reason) = match error {
        RepositoryError::NotFound { .. } => (StatusCode::NOT_FOUND, "not_found"),
        RepositoryError::Validation { .. } => (StatusCode::BAD_REQUEST, "invalid_input"),
        RepositoryError::Conflict(reason) if reason == "source_action_denied" => {
            (StatusCode::FORBIDDEN, "source_action_denied")
        }
        RepositoryError::Conflict(reason) if reason == "idempotency_key_reused" => {
            (StatusCode::CONFLICT, "idempotency_key_reused")
        }
        RepositoryError::Conflict(_) => (StatusCode::CONFLICT, "request_state_changed"),
        _ => (StatusCode::SERVICE_UNAVAILABLE, "storage_unavailable"),
    };
    (status, Json(serde_json::json!({"reason":reason}))).into_response()
}

fn json<T: serde::Serialize>(result: Result<T, RepositoryError>) -> Response {
    match result {
        Ok(value) => Json(value).into_response(),
        Err(error) => failure(&error),
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Page {
    after: i64,
    q: String,
}

async fn catalog(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    Query(page): Query<Page>,
) -> Response {
    json(
        app::search(
            &state.repositories.jukebox,
            &session.grant,
            &page.q,
            page.after,
        )
        .await,
    )
}
async fn list(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    Query(page): Query<Page>,
) -> Response {
    json(
        app::requests(
            &state.repositories.jukebox,
            &SystemJukeboxClock,
            &session.grant,
            RequestQuery::After(page.after),
        )
        .await,
    )
}
async fn status(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    Path((_, id)): Path<(i64, i64)>,
) -> Response {
    match app::requests(
        &state.repositories.jukebox,
        &SystemJukeboxClock,
        &session.grant,
        RequestQuery::ById(id),
    )
    .await
    {
        Ok(mut rows) => rows.pop().map_or_else(
            || StatusCode::NOT_FOUND.into_response(),
            |row| Json(row).into_response(),
        ),
        Err(error) => failure(&error),
    }
}
// The ledger committed its refresh intent before returning Accepted. Admit
// pending work now, retaining the periodic retry if the queue is busy.
async fn schedule_accepted(state: &AppState, request: &ersatzrs_domain::jukebox::VideoRequest) {
    use ersatzrs_app::commands::{RequestPlayoutBuild, RequestPlayoutBuildOutcome as Outcome};
    use ersatzrs_core::scheduling::PlayoutBuildMode;
    if request.state != ersatzrs_domain::jukebox::RequestState::Accepted {
        return;
    }
    let channel_id = request.channel_id;
    let ids = match ersatzrs_infra::scan_refresh::pending_channel_refreshes(&state.pool, channel_id)
        .await
    {
        Ok(ids) => ids,
        Err(error) => {
            tracing::warn!(%error, channel_id, "jukebox refresh remains pending");
            return;
        }
    };
    for id in ids {
        let outcome = state
            .application
            .request_playout_build(RequestPlayoutBuild::new(id, PlayoutBuildMode::Refresh));
        if matches!(outcome, Outcome::Unavailable { .. } | Outcome::Rejected(_)) {
            tracing::warn!(
                channel_id,
                playout_id = id,
                "jukebox refresh deferred to retry sweep"
            );
        }
    }
}

async fn submit(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    Json(input): Json<ViewerRequest>,
) -> Response {
    match app::submit(
        &state.repositories.jukebox,
        &SystemJukeboxClock,
        &session.grant,
        input,
    )
    .await
    {
        Ok(SubmitOutcome::Recorded(request)) => {
            schedule_accepted(&state, &request).await;
            Json(request).into_response()
        }
        Ok(SubmitOutcome::RateLimited) => (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "60")],
            Json(serde_json::json!({"reason":"rate_limited"})),
        )
            .into_response(),
        Err(error) => failure(&error),
    }
}
async fn cancel(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    Path((_, id)): Path<(i64, i64)>,
) -> Response {
    json(
        app::cancel(
            &state.repositories.jukebox,
            &SystemJukeboxClock,
            &session.grant,
            id,
        )
        .await,
    )
}

async fn events(
    State(state): State<AppState>,
    Extension(session): Extension<Session>,
    headers: HeaderMap,
    Query(page): Query<Page>,
) -> Response {
    let after = match headers.get("last-event-id") {
        None => page.after,
        Some(value) => match value.to_str().ok().and_then(|s| s.parse::<i64>().ok()) {
            Some(id) => id,
            None => return StatusCode::BAD_REQUEST.into_response(),
        },
    };
    if after < 0 {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let initial = (
        state.repositories.jukebox.clone(),
        session,
        after,
        VecDeque::new(),
    );
    let stream = futures_util::stream::unfold(
        initial,
        |(store, session, mut after, mut buffered)| async move {
            loop {
                let (source, _) = store
                    .resolve(&session.digest, session.grant.channel_id)
                    .await
                    .ok()??;
                if source != session.grant.source_id {
                    return None;
                }
                if buffered.is_empty() {
                    buffered = app::events(&store, &session.grant, after)
                        .await
                        .ok()?
                        .into();
                }
                if let Some(event) = buffered.pop_front() {
                    after = event.cursor;
                    let message = Event::default()
                        .event("request")
                        .id(after.to_string())
                        .json_data(&event)
                        .ok()?;
                    return Some((
                        Ok::<_, std::convert::Infallible>(message),
                        (store, session, after, buffered),
                    ));
                }
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        },
    );
    Sse::new(stream)
        .keep_alive(KeepAlive::default())
        .into_response()
}

#[cfg(test)]
mod tests;
