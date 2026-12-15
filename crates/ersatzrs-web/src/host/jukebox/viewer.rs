//! Public, credential-free request page (ADR 0141, ADR 0146). The host renders
//! add-on text as data and add-on themes as presentation only.
mod display;
mod render;

use super::{AppState, Path, Response, State, StatusCode};
use crate::admin::i18n::{text, TextKey, UiLanguage};
use axum::{
    extract::{DefaultBodyLimit, Form, Query},
    http::{header, HeaderMap, HeaderValue},
    middleware,
    response::{Html, IntoResponse, Redirect},
    routing::get,
    Router,
};
use base64::Engine as _;
use ersatzrs_core::repositories::jukebox::SubmitOutcome;
use ersatzrs_infra::jukebox_viewer::{self as viewer, ViewerError};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub(in crate::host) fn routes() -> Router<AppState> {
    Router::new().route("/jukebox/watch/{channel}",get(page).post(submit))
        .layer(DefaultBodyLimit::max(1024))
        .layer(middleware::map_response(|mut response: Response| async move {
            let headers = response.headers_mut();
            headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
            headers.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
            headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"));
            response
        }))
}

/// How far back the page lists this browser's own requests.
const HISTORY_HOURS: i64 = 12;
const HISTORY_LIMIT: i64 = 8;

fn session(headers: &HeaderMap) -> Option<Uuid> {
    let mut matches = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|s| s.trim().strip_prefix("ers_jukebox="));
    let token = Uuid::parse_str(matches.next()?).ok()?;
    matches.next().is_none().then_some(token)
}
fn requester(token: Uuid) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(token.as_bytes()))
}
fn failure(error: &ViewerError, lang: UiLanguage) -> Response {
    match error {
        ViewerError::Changed => (
            StatusCode::CONFLICT,
            text(lang, TextKey::JukeboxPageChanged),
        )
            .into_response(),
        ViewerError::Unavailable => StatusCode::NOT_FOUND.into_response(),
        ViewerError::Invalid(_) => (
            StatusCode::BAD_REQUEST,
            text(lang, TextKey::JukeboxPageClosed),
        )
            .into_response(),
        ViewerError::Repository(ersatzrs_core::repositories::RepositoryError::Conflict(_)) => {
            StatusCode::CONFLICT.into_response()
        }
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[derive(Deserialize, Default)]
struct PageQuery {
    request: Option<i64>,
    code: Option<String>,
}

/// What a request for the page asks to show.
#[derive(Default)]
struct View {
    request: Option<i64>,
    code: Option<String>,
    error: Option<TextKey>,
    status: Option<StatusCode>,
}

fn is_code(code: &str) -> bool {
    code.len() == 3 && code.bytes().all(|b| b.is_ascii_digit())
}

async fn language(state: &AppState) -> UiLanguage {
    crate::admin::server_fns::settings::load_ui_language_for_api(
        state.application.ports().admin_settings(),
    )
    .await
    .unwrap_or_else(|error| {
        tracing::warn!(%error, "failed to load UI language for the jukebox request page");
        UiLanguage::English
    })
}

async fn respond(state: &AppState, channel: i64, headers: &HeaderMap, wanted: View) -> Response {
    let lang = language(state).await;
    let edition = match viewer::published_catalog(&state.pool, channel).await {
        Ok(Some(edition)) => Some(edition),
        Ok(None) => match viewer::viewer_channel_enabled(&state.pool, channel).await {
            Ok(true) => None,
            Ok(false) => return StatusCode::NOT_FOUND.into_response(),
            Err(e) => return failure(&e, lang),
        },
        Err(e) => return failure(&e, lang),
    };
    let existing = session(headers);
    let token = existing.unwrap_or_else(Uuid::new_v4);
    let receipt = match wanted.request {
        Some(id) => match viewer::receipt(&state.pool, channel, id, &requester(token)).await {
            Ok(Some(receipt)) => Some(receipt),
            Ok(None) => return StatusCode::NOT_FOUND.into_response(),
            Err(e) => return failure(&e, lang),
        },
        None => None,
    };
    let history = if existing.is_some() {
        let since = ersatzrs_time::Utc::now() - ersatzrs_time::TimeDelta::hours(HISTORY_HOURS);
        match viewer::viewer_history(
            &state.pool,
            channel,
            &requester(token),
            since,
            HISTORY_LIMIT,
        )
        .await
        {
            Ok(history) => history,
            Err(e) => return failure(&e, lang),
        }
    } else {
        Vec::new()
    };
    let theme = viewer::request_page_stylesheet(&state.pool, channel)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, channel, "request page theme unavailable; using the built-in design");
            None
        });
    let path = format!("/jukebox/watch/{channel}");
    let frame = render::Frame {
        lang,
        path: &path,
        theme,
    };
    let code = wanted.code.as_deref().map_or_default(str::trim);
    let entry = edition
        .as_ref()
        .and_then(|e| e.entries.iter().find(|entry| entry.code == code));
    let mut error = wanted
        .error
        .map(|key| text(lang, key).replace("{code}", code));
    let body = match (wanted.code.is_some(), entry) {
        (true, Some(entry)) if error.is_none() => render::Body::Confirm {
            entry,
            nonce: Uuid::new_v4().to_string(),
        },
        (true, _) => {
            if error.is_none() {
                let key = if is_code(code) {
                    TextKey::JukeboxPageUnknownCode
                } else {
                    TextKey::JukeboxPageInvalidCode
                };
                error = Some(text(lang, key).replace("{code}", code));
            }
            render::Body::Entry { code, error }
        }
        (false, _) => render::Body::Entry { code: "", error },
    };
    let body = if edition.is_none() {
        render::Body::Closed
    } else {
        body
    };
    let shown = receipt.as_ref().map(|receipt| render::Receipt {
        receipt,
        entry: edition.as_ref().and_then(|e| {
            e.entries
                .iter()
                .find(|entry| entry.media_item_id == receipt.request.media_item_id)
        }),
    });
    let html = render::document(&frame, edition.as_ref(), body, shown.as_ref(), &history);
    let mut response = (wanted.status.unwrap_or(StatusCode::OK), Html(html)).into_response();
    if existing.is_none() {
        let cookie =
            format!("ers_jukebox={token}; Path={path}; HttpOnly; SameSite=Strict; Max-Age=604800");
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().insert(header::SET_COOKIE, value);
        }
    }
    response
}

async fn page(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> Response {
    respond(
        &state,
        channel,
        &headers,
        View {
            request: query.request,
            code: query.code,
            ..View::default()
        },
    )
    .await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    generation: String,
    nonce: Uuid,
    code: String,
}

async fn submit(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    headers: HeaderMap,
    Form(input): Form<Input>,
) -> Response {
    let retry = |error: TextKey, status: StatusCode| View {
        code: Some(input.code.clone()),
        error: Some(error),
        status: Some(status),
        ..View::default()
    };
    let Some(token) = session(&headers) else {
        return respond(
            &state,
            channel,
            &headers,
            retry(TextKey::JukeboxPageCookies, StatusCode::BAD_REQUEST),
        )
        .await;
    };
    let wanted = match viewer::submit_code(
        &state.pool,
        channel,
        &input.generation,
        &input.code,
        &requester(token),
        input.nonce,
    )
    .await
    {
        Ok(SubmitOutcome::Recorded(request)) => {
            super::schedule_accepted(&state, &request).await;
            return Redirect::to(&format!("/jukebox/watch/{channel}?request={}", request.id))
                .into_response();
        }
        Ok(SubmitOutcome::RateLimited) => {
            let mut response = respond(
                &state,
                channel,
                &headers,
                retry(
                    TextKey::JukeboxPageRateLimited,
                    StatusCode::TOO_MANY_REQUESTS,
                ),
            )
            .await;
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
            return response;
        }
        Err(ViewerError::Changed) => retry(TextKey::JukeboxPageChanged, StatusCode::CONFLICT),
        Err(ViewerError::Invalid(_)) => {
            let key = if is_code(&input.code) {
                TextKey::JukeboxPageUnknownCode
            } else {
                TextKey::JukeboxPageInvalidCode
            };
            retry(key, StatusCode::BAD_REQUEST)
        }
        Err(e) => return failure(&e, language(&state).await),
    };
    respond(&state, channel, &headers, wanted).await
}
