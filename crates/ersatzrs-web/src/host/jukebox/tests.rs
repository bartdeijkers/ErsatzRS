use super::*;
use axum::body::Body;
use axum::http::request::Builder;
use ersatzrs_core::repositories::{ChannelRepository, FfmpegProfileRepository};
use ersatzrs_domain::{Channel, FFmpegProfile};
use futures_util::StreamExt as _;
use sqlx::Executor;
use std::sync::Arc;
use tower::ServiceExt as _;

async fn call(router: &Router, request: Builder, body: Body) -> Response {
    router
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap()
}

const SOURCE: &str = "/api/jukebox/v1/sources/viewer";

async fn routers() -> (Router, Router, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let machine = uuid::Uuid::new_v4().simple().to_string();
    std::fs::write(
        dir.path().join("api-secrets.json"),
        serde_json::to_vec(&serde_json::json!({"ApiKey":machine})).unwrap(),
    )
    .unwrap();
    let pool = ersatzrs_infra::db::init("sqlite::memory:").await.unwrap();
    let mut state = AppState::for_tests(false);
    state.repositories = Arc::new(ersatzrs_infra::repositories::make_repositories(
        pool.clone(),
    ));
    state.pool = pool.clone();
    state.api_key = Some(ersatzrs_infra::api_security::load_or_create(dir.path()).unwrap());
    pool.execute(
        r#"INSERT INTO "Resolution" ("Id","Name","Width","Height") VALUES(1,'fixture',640,480)"#,
    )
    .await
    .unwrap();
    state
        .repositories
        .ffmpeg_profile
        .upsert(&FFmpegProfile {
            id: 1,
            name: "test".into(),
            resolution_id: 1,
            ..Default::default()
        })
        .await
        .unwrap();
    state
        .repositories
        .channel
        .upsert(&Channel {
            id: 1,
            number: "1".into(),
            name: "fixture".into(),
            ffmpeg_profile_id: 1,
            ..Default::default()
        })
        .await
        .unwrap();
    let streaming = crate::host::router::build_streaming_app(state.clone());
    let app = crate::host::router::build_app(state);
    (app, streaming, machine, dir)
}

async fn issue_bearer(app: &Router, machine: &str) -> String {
    assert_eq!(
        call(app, Request::post(SOURCE), Body::empty())
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    let issued = call(
        app,
        Request::post(SOURCE).header("x-ers-api-key", machine),
        Body::empty(),
    )
    .await;
    assert_eq!(issued.status(), StatusCode::OK);
    let receipt: serde_json::Value = serde_json::from_slice(
        &axum::body::to_bytes(issued.into_body(), 1024)
            .await
            .unwrap(),
    )
    .unwrap();
    format!("Bearer {}", receipt["bearer"].as_str().unwrap())
}

#[tokio::test]
async fn jukebox_router_enforces_source_rights_and_revokes_open_event_streams() {
    let (app, streaming, machine, _dir) = routers().await;
    let bearer = issue_bearer(&app, &machine).await;
    let requests = "/jukebox/v1/channels/1/requests";
    let grant = "/api/jukebox/v1/sources/viewer/channels/1";
    let set_rights = || {
        Request::put(grant)
            .header("x-ers-api-key", &machine)
            .header(header::CONTENT_TYPE, "application/json")
    };
    let authorized = |path: &str| Request::get(path).header(header::AUTHORIZATION, &bearer);
    let submit = || {
        Request::post(requests)
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
    };
    assert_eq!(
        call(&app, authorized(requests), Body::empty())
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&app, set_rights(), Body::from("{}")).await.status(),
        StatusCode::OK
    );
    assert_eq!(
        call(&app, submit(), Body::empty()).await.status(),
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        call(
            &app,
            authorized("/jukebox/v1/channels/2/requests"),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        call(&streaming, authorized(requests), Body::empty())
            .await
            .status(),
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&app, set_rights(), Body::from(r#"{"can_submit":true}"#))
            .await
            .status(),
        StatusCode::OK
    );
    let input = r#"{"media_item_id":123,"requester_id":"viewer","idempotency_key":"one"}"#;
    let first = call(&app, submit(), Body::from(input)).await;
    assert_eq!(first.status(), StatusCode::OK);
    let other = call(&app, submit(), Body::from(input)).await;
    assert_eq!(
        axum::body::to_bytes(first.into_body(), 2048).await.unwrap(),
        axum::body::to_bytes(other.into_body(), 2048).await.unwrap()
    );
    let feed = call(
        &app,
        authorized("/jukebox/v1/channels/1/events"),
        Body::empty(),
    )
    .await;
    assert_eq!(feed.status(), StatusCode::OK);
    let mut events = feed.into_body().into_data_stream();
    let event = events.next().await.unwrap().unwrap();
    let event = std::str::from_utf8(&event).unwrap();
    assert!(event.contains("event: request") || event.contains("event:request"));
    assert!(!event.contains("requester_id"));
    assert_eq!(
        call(
            &app,
            Request::delete(SOURCE).header("x-ers-api-key", &machine),
            Body::empty()
        )
        .await
        .status(),
        StatusCode::OK
    );
    assert!(tokio::time::timeout(Duration::from_secs(3), events.next())
        .await
        .unwrap()
        .is_none());
    assert_eq!(
        call(&app, authorized(requests), Body::empty())
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}
