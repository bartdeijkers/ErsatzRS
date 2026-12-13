//! Reject cross-origin submissions on management forms.
use axum::{
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};

pub(super) async fn same_origin(request: axum::extract::Request, next: Next) -> Response {
    if !origin_matches(request.headers()) {
        return StatusCode::FORBIDDEN.into_response();
    }
    next.run(request).await
}

fn origin_matches(headers: &HeaderMap) -> bool {
    if headers
        .get("sec-fetch-site")
        .is_some_and(|v| v != "same-origin" && v != "none")
    {
        return false;
    }
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let Some(origin) = origin
        .to_str()
        .ok()
        .and_then(|v| v.parse::<axum::http::Uri>().ok())
    else {
        return false;
    };
    matches!(origin.scheme_str(), Some("https" | "http"))
        && origin.authority().is_some_and(|a| {
            headers
                .get(header::HOST)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|h| a.as_str().eq_ignore_ascii_case(h))
        })
}
