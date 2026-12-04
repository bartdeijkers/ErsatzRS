//! Public, credential-free viewer surface. The host renders add-on text as data.
use super::{AppState, Path, Response, State, StatusCode};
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
use leptos::prelude::*;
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
fn failure(error: &ViewerError) -> Response {
    match error {
        ViewerError::Changed => (
            StatusCode::CONFLICT,
            "This collection has changed. Open the viewer page again for its current codes.",
        )
            .into_response(),
        ViewerError::Unavailable => StatusCode::NOT_FOUND.into_response(),
        ViewerError::Invalid(reason) => (StatusCode::BAD_REQUEST, *reason).into_response(),
        ViewerError::Repository(ersatzrs_core::repositories::RepositoryError::Conflict(_)) => {
            StatusCode::CONFLICT.into_response()
        }
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

#[derive(Deserialize, Default)]
struct PageQuery {
    request: Option<i64>,
}

async fn page(
    State(state): State<AppState>,
    Path(channel): Path<i64>,
    headers: HeaderMap,
    Query(query): Query<PageQuery>,
) -> Response {
    let edition = match viewer::published_catalog(&state.pool, channel).await {
        Ok(Some(edition)) => Some(edition),
        Ok(None) => match viewer::viewer_channel_enabled(&state.pool, channel).await {
            Ok(true) => None,
            Ok(false) => return StatusCode::NOT_FOUND.into_response(),
            Err(e) => return failure(&e),
        },
        Err(e) => return failure(&e),
    };
    let existing = session(&headers);
    let token = existing.unwrap_or_else(Uuid::new_v4);
    let receipt = if let Some(id) = query.request {
        let receipt = match viewer::receipt(&state.pool, channel, id, &requester(token)).await {
            Ok(Some(receipt)) => receipt,
            Ok(None) => return StatusCode::NOT_FOUND.into_response(),
            Err(e) => return failure(&e),
        };
        let row = receipt.request;
        Some(
            view! {<section aria-labelledby="receipt"><h2 id="receipt">"Your request"</h2>
            <p>{format!("Request {} · {:?}",row.id,row.state)}</p>
            <p><strong>{receipt.title}</strong></p>
            {receipt.scheduled_start.map(|start|view!{<p>"Scheduled for "<time datetime=start.to_rfc3339()>{start.with_timezone(&ersatzrs_time::Local).format("%Y-%m-%d %H:%M:%S %:z").to_string()}</time></p>})}
            {receipt.retrying.then(||view!{<p>"Scheduling was delayed. The channel will retry automatically."</p>})}
            {receipt.cooling.then(||view!{<p>"Waiting for the video or artist repeat interval."</p>})}
            {row.reason.map(|reason|view!{<p>{reason.replace('_'," ")}</p>})}
            <a href=format!("?request={id}")>"Refresh status"</a></section>},
        )
    } else {
        None
    };
    let path = format!("/jukebox/watch/{channel}");
    let Some(edition) = edition else {
        return Html(format!("<!doctype html>{}",view!{<html lang="en"><head><meta charset="utf-8"/><meta name="viewport" content="width=device-width, initial-scale=1"/><title>"Video jukebox"</title></head>
        <body><main><h1>"Video jukebox"</h1>{receipt}<p>"Requests are closed during this block."</p><a href=path>"Check the current collection"</a></main></body></html>}.to_html())).into_response();
    };
    let title = edition.title;
    let list=edition.entries.into_iter().map(|entry|view!{
        <li><strong>{entry.code}</strong>" "{entry.title}{(!entry.artist.is_empty()).then(||format!(" — {}",entry.artist))}</li>
    }).collect_view();
    let doc = view! {<html lang="en"><head><meta charset="utf-8"/><meta name="viewport" content="width=device-width, initial-scale=1"/>
    <title>{title.clone()}</title><style>"body{font:1.1rem/1.5 system-ui,sans-serif;max-width:44rem;margin:2rem auto;padding:0 1rem}input,button{font:inherit;padding:.45rem}ul{padding-inline-start:1.4rem}li{margin-block:.35rem}strong{font-variant-numeric:tabular-nums}"</style></head>
    <body><main><h1>{title}</h1>{receipt}<p>{edition.prompt}</p>
    <form action=path.clone() method="post">
    <input type="hidden" name="generation" value=edition.generation/>
    <input type="hidden" name="nonce" value=Uuid::new_v4().to_string()/>
    <label for="code">"Video code (001–999)"</label>" "
    <input id="code" name="code" type="text" inputmode="numeric" pattern="[0-9]{3}" maxlength="3" size="3" required/>
    " "<button type="submit">"Request video"</button></form>
    <h2>{if edition.collection_name.is_empty(){"Available videos".into()}else{edition.collection_name}}</h2><ul>{list}</ul></main></body></html>};
    let mut response = Html(format!("<!doctype html>{}", doc.to_html())).into_response();
    if existing.is_none() {
        let cookie =
            format!("ers_jukebox={token}; Path={path}; HttpOnly; SameSite=Strict; Max-Age=604800");
        if let Ok(value) = HeaderValue::from_str(&cookie) {
            response.headers_mut().insert(header::SET_COOKIE, value);
        }
    }
    response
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
    let Some(token) = session(&headers) else {
        return (
            StatusCode::BAD_REQUEST,
            "Open the viewer page and enable cookies to request a video.",
        )
            .into_response();
    };
    match viewer::submit_code(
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
            Redirect::to(&format!("/jukebox/watch/{channel}?request={}", request.id))
                .into_response()
        }
        Ok(SubmitOutcome::RateLimited) => (
            StatusCode::TOO_MANY_REQUESTS,
            [(header::RETRY_AFTER, "60")],
            "The request limit was reached. Try again in a minute.",
        )
            .into_response(),
        Err(ViewerError::Changed) => {
            let page = view! {<main><h1>"Collection changed"</h1><p>"The schedule or selection codes have changed."</p><a href=format!("/jukebox/watch/{channel}")>"Open current collection"</a></main>};
            (StatusCode::CONFLICT, Html(page.to_html())).into_response()
        }
        Err(e) => failure(&e),
    }
}
