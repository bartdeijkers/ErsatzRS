use super::*;
use axum::body::Body;
use axum::http::request::Builder;
use ersatzrs_core::repositories::{ChannelRepository, FfmpegProfileRepository};
use ersatzrs_domain::{Channel, FFmpegProfile};
use futures_util::StreamExt as _;
use sqlx::Executor;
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
    let (app, streaming, machine, dir, _pool) = routers_with_pool().await;
    (app, streaming, machine, dir)
}

async fn routers_with_pool() -> (
    Router,
    Router,
    String,
    tempfile::TempDir,
    ersatzrs_infra::db::DbPool,
) {
    let dir = tempfile::tempdir().unwrap();
    let machine = uuid::Uuid::new_v4().simple().to_string();
    std::fs::write(
        dir.path().join("api-secrets.json"),
        serde_json::to_vec(&serde_json::json!({"ApiKey":machine})).unwrap(),
    )
    .unwrap();
    let pool = ersatzrs_infra::db::init("sqlite::memory:").await.unwrap();
    let (tx, _) = tokio::sync::mpsc::unbounded_channel();
    let mut state = AppState::new(
        pool.clone(),
        ersatzrs_infra::db::DatabaseBackend::Sqlite,
        crate::host::state::SystemStartup {
            database_ready: true,
            schema_status: ersatzrs_infra::db::DatabaseSchemaStatus::default(),
        },
        ersatzrs_ffmpeg::FfmpegRuntimeReport::for_tests(),
        uuid::Uuid::nil(),
        2,
        false,
        tx,
        ersatzrs_core::locking::EntityLocker::default(),
    );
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
    (app, streaming, machine, dir, pool)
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

async fn page_text(router: &Router, request: Builder) -> (StatusCode, HeaderMap, String) {
    let response = call(router, request, Body::empty()).await;
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, headers, String::from_utf8(body.to_vec()).unwrap())
}

const THEMED_ADDON: &str = "org.ersatzrs.fixture.themes";

async fn bind_viewer_fixture(pool: &ersatzrs_infra::db::DbPool) {
    let viewer = serde_json::json!({
        "manifest_version": 7, "id": "org.ersatzrs.fixture.viewer", "version": "1.0.0",
        "license": "Zlib", "name": {"en-US": "Viewer"}, "summary": {"en-US": "Fixture"},
        "host_version": "*", "source_url": "https://example.test/viewer",
        "capabilities": [{"id": "addon.check.v1"}, {"id": "jukebox.viewer.v1"}],
        "entrypoints": {"any": {"path": "addon.sh", "kind": "posix_shell"}}
    });
    let themes = serde_json::json!({
        "manifest_version": 8, "id": THEMED_ADDON, "version": "1.0.0",
        "license": "Zlib", "name": {"en-US": "Themes"}, "summary": {"en-US": "Fixture"},
        "host_version": "*", "source_url": "https://example.test/themes",
        "capabilities": [{"id": "addon.check.v1"}],
        "entrypoints": {"any": {"path": "addon.sh", "kind": "posix_shell"}},
        "jukebox_request_themes": {"night": {"name": "Night", "stylesheet": ":root{--jb-accent:#123456}"}}
    });
    let document = serde_json::json!({
        "generation": "g1", "collection_name": "The Box", "title": "Video jukebox",
        "prompt": "Enter a three-digit code to request a video.",
        "entries": [
            {"code": "001", "media_item_id": 41, "title": "What's Up (Official Music Video)", "artist": "4 Non Blondes"},
            {"code": "006", "media_item_id": 46, "title": "Again (Official Video)", "artist": "Alice in Chains"}
        ]
    });
    for (id, manifest) in [
        ("org.ersatzrs.fixture.viewer", &viewer),
        (THEMED_ADDON, &themes),
    ] {
        sqlx::query("INSERT INTO AddonInstallation(AddonId,Version,Enabled,PackageSha256,ContentSha256,ManifestJson,InstallPath,InstalledAt,UpdatedAt) VALUES(?,'1.0.0',1,'digest','digest',?,'fixture','2026-01-01','2026-01-01')")
            .bind(id).bind(manifest.to_string()).execute(pool).await.unwrap();
    }
    for statement in [
        "UPDATE FFmpegProfile SET TranscodeVideo=1, VideoFormat=1",
        "UPDATE Channel SET IsEnabled=1",
        "INSERT INTO Collection(Id,Name,UseCustomPlaybackOrder) VALUES(10,'The Box',0)",
        "INSERT INTO JukeboxChannel(ChannelId,CollectionId) VALUES(1,10)",
    ] {
        pool.execute(statement).await.unwrap();
    }
    sqlx::query("INSERT INTO JukeboxEdition(CollectionId,AddonId,ContentSha256,Generation,Document,VideoCooldownMinutes,ArtistCooldownMinutes) VALUES(10,'org.ersatzrs.fixture.viewer','digest','g1',?,0,0)")
        .bind(document.to_string()).execute(pool).await.unwrap();
    pool.execute(
        "INSERT INTO JukeboxViewerBinding(ChannelId,CollectionId,AutomaticApproval) VALUES(1,10,1)",
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn request_page_confirms_a_code_in_the_configured_ui_language() {
    let (_app, streaming, _machine, _dir, pool) = routers_with_pool().await;
    bind_viewer_fixture(&pool).await;
    let get = |path: &str| Request::get(path).header(header::ACCEPT_LANGUAGE, "nl-NL");
    let (_, _, default_page) = page_text(&streaming, get("/jukebox/watch/1")).await;
    assert!(default_page.contains("Which code do you see on TV?"));
    for definition in crate::admin::languages::LANGUAGES {
        sqlx::query("INSERT INTO ConfigElement(Key,Value) VALUES('pages.language',?) ON CONFLICT(Key) DO UPDATE SET Value=excluded.Value")
            .bind(definition.code)
            .execute(&pool)
            .await
            .unwrap();
        let (status, _, page) = page_text(&streaming, get("/jukebox/watch/1")).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains(&format!(r#"<html lang="{}""#, definition.code)));
        assert!(page.contains(
            definition
                .strings
                .text(crate::admin::i18n::TextKey::JukeboxPageCodeLabel)
        ));
    }
    pool.execute("INSERT INTO ConfigElement(Key,Value) VALUES('pages.language','nl') ON CONFLICT(Key) DO UPDATE SET Value=excluded.Value").await.unwrap();
    let get = |path: &str| Request::get(path).header(header::ACCEPT_LANGUAGE, "en-US");

    let (status, headers, body) = page_text(&streaming, get("/jukebox/watch/1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers[header::CONTENT_SECURITY_POLICY],
        "default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    );
    assert!(headers.contains_key(header::SET_COOKIE));
    assert!(body.contains(r#"<html lang="nl""#), "{body}");
    assert!(body.contains("Videojukebox"));
    assert!(body.contains("Welke code zie je op tv?"));
    assert!(body.contains("The Box"));
    assert!(
        body.contains(">What&#39;s Up<") || body.contains(">What's Up<"),
        "{body}"
    );
    assert!(!body.contains("Official Music Video"));
    assert!(!body.contains("<script"));
    assert!(
        !body.contains(r#"name="nonce""#),
        "entry must not post directly"
    );

    let (status, _, confirm) = page_text(&streaming, get("/jukebox/watch/1?code=006")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(confirm.contains("Klopt dit?"));
    assert!(confirm.contains(">Again<"), "{confirm}");
    assert!(confirm.contains(r#"name="generation" value="g1""#));
    assert!(confirm.contains(r#"name="nonce""#));
    assert!(confirm.contains(r#"name="code" value="006""#));

    let (_, _, unknown) = page_text(&streaming, get("/jukebox/watch/1?code=452")).await;
    assert!(
        unknown.contains("Code 452 staat niet in de lijst."),
        "{unknown}"
    );
    assert!(unknown.contains(r#"aria-invalid="true""#));
    let (_, _, malformed) = page_text(&streaming, get("/jukebox/watch/1?code=4a")).await;
    assert!(malformed.contains("Vul drie cijfers in"));

    let no_cookie = call(
        &streaming,
        Request::post("/jukebox/watch/1")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ACCEPT_LANGUAGE, "en"),
        Body::from(format!(
            "generation=g1&nonce={}&code=006",
            uuid::Uuid::new_v4()
        )),
    )
    .await;
    assert_eq!(no_cookie.status(), StatusCode::BAD_REQUEST);
    let body = axum::body::to_bytes(no_cookie.into_body(), 1 << 20)
        .await
        .unwrap();
    assert!(String::from_utf8_lossy(&body).contains("Sta cookies toe"));
}

#[tokio::test]
async fn request_page_appends_a_selected_addon_theme_and_falls_back_without_it() {
    let (_app, streaming, _machine, _dir, pool) = routers_with_pool().await;
    bind_viewer_fixture(&pool).await;
    let themes = ersatzrs_infra::jukebox_viewer::request_themes(&pool)
        .await
        .unwrap();
    assert_eq!(themes.len(), 1);
    assert_eq!(
        (themes[0].key.as_str(), themes[0].name.as_str()),
        ("night", "Night")
    );

    sqlx::query("UPDATE JukeboxViewerBinding SET RequestThemeAddonId=?, RequestThemeKey='night'")
        .bind(THEMED_ADDON)
        .execute(&pool)
        .await
        .unwrap();
    let (_, _, styled) = page_text(&streaming, Request::get("/jukebox/watch/1")).await;
    let builtin = styled.find("--jb-accent:#007a00").expect("built-in design");
    let theme = styled.find("--jb-accent:#123456").expect("add-on theme");
    assert!(
        builtin < theme,
        "the theme must follow the built-in stylesheet"
    );

    pool.execute(
        "UPDATE AddonInstallation SET Enabled=0 WHERE AddonId='org.ersatzrs.fixture.themes'",
    )
    .await
    .unwrap();
    let (status, _, fallback) = page_text(&streaming, Request::get("/jukebox/watch/1")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!fallback.contains("#123456"));
    assert!(fallback.contains("--jb-accent:#007a00"));
}
