use crate::host::state::AppState;
use axum::{http::StatusCode, routing::get, Json, Router};
use ersatzrs_core::repositories::{RemoteConnectionAdmin, RemoteMediaSourceKind};
use serde_json::json;

async fn save(
    state: &AppState,
    kind: RemoteMediaSourceKind,
    source_id: i64,
    address: String,
    key: &str,
) -> ersatzrs_app::Result<i64> {
    let connection = RemoteConnectionAdmin { source_id, address };
    match kind {
        RemoteMediaSourceKind::Jellyfin => {
            state
                .application
                .save_jellyfin_connection(connection, key)
                .await
        }
        RemoteMediaSourceKind::Emby => {
            state
                .application
                .save_emby_connection(connection, key)
                .await
        }
        RemoteMediaSourceKind::Plex => unreachable!(),
    }
}

async fn mock_servers() -> (String, tokio::task::JoinHandle<()>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new()
        .route(
            "/System/Info",
            get(|| async { Json(json!({"ServerName":"First"})) }),
        )
        .route(
            "/Library/VirtualFolders",
            get(|| async {
                Json(json!([
                    {"Name":"Movies","ItemId":"1","CollectionType":"movies"}
                ]))
            }),
        )
        .route(
            "/new/System/Info",
            get(|| async { Json(json!({"ServerName":"Second","OperatingSystem":"Linux"})) }),
        )
        .route(
            "/new/Library/VirtualFolders",
            get(|| async {
                Json(json!([
                    {"Name":"Cinema","ItemId":"1","CollectionType":"movies"}
                ]))
            }),
        )
        .route(
            "/denied/System/Info",
            get(|| async { Json(json!({"ServerName":"Restricted"})) }),
        )
        .route(
            "/denied/Library/VirtualFolders",
            get(|| async { StatusCode::FORBIDDEN }),
        );
    let handle = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    (base, handle)
}

#[tokio::test]
async fn jellyfin_and_emby_save_only_complete_discovery_and_roll_back_on_storage_failure() {
    let (base, handle) = mock_servers().await;
    for (kind, setting) in [
        (
            RemoteMediaSourceKind::Jellyfin,
            "jellyfin.current_server_api_key",
        ),
        (RemoteMediaSourceKind::Emby, "emby.current_server_api_key"),
    ] {
        let state = AppState::for_tests(false);
        sqlx::migrate!("../../migrations")
            .run(&state.pool)
            .await
            .unwrap();
        let app = &state.application;
        let id = save(&state, kind, 0, format!(" {base}/ "), "initial")
            .await
            .unwrap();
        let before = app.list_library_preferences(kind, id).await.unwrap();
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].name, "Movies");
        assert!(!before[0].should_sync);
        let error = save(&state, kind, id, format!("{base}/denied"), "rejected")
            .await
            .unwrap_err();
        assert!(error.to_string().contains("library access"));
        assert!(!error.to_string().contains("rejected"));
        assert!(!error.to_string().contains(&base));
        assert!(save(&state, kind, 0, base.clone(), "stale").await.is_err());
        sqlx::query(
            r#"CREATE TRIGGER reject_key BEFORE UPDATE ON "ConfigElement"
                       WHEN NEW."Value" = 'blocked' BEGIN SELECT RAISE(ABORT, 'fixture'); END"#,
        )
        .execute(&state.pool)
        .await
        .unwrap();
        assert!(save(&state, kind, id, format!("{base}/new"), "blocked")
            .await
            .is_err());
        let sources = app.list_remote_sources(kind).await.unwrap();
        assert_eq!(sources.len(), 1);
        assert_eq!(sources[0].name, "First");
        assert_eq!(sources[0].address, base);
        assert_eq!(
            app.get_string_setting(setting, "").await.unwrap(),
            "initial"
        );
        assert_eq!(
            app.list_library_preferences(kind, id).await.unwrap(),
            before
        );
        assert_eq!(
            save(&state, kind, id, format!("{base}/new"), "updated")
                .await
                .unwrap(),
            id
        );
        let after = app.list_library_preferences(kind, id).await.unwrap();
        assert_eq!(after[0].id, before[0].id);
        assert_eq!(after[0].name, "Cinema");
        assert_eq!(
            app.get_string_setting(setting, "").await.unwrap(),
            "updated"
        );
        assert_eq!(
            app.list_remote_sources(kind).await.unwrap()[0].name,
            "Second"
        );
    }
    handle.abort();
}

#[tokio::test]
async fn emby_and_jellyfin_editors_keep_the_credential_with_its_server() {
    let (base, handle) = mock_servers().await;
    for (kind, provider, os_query, source, connection) in [
        (
            RemoteMediaSourceKind::Jellyfin,
            "jellyfin",
            r#"SELECT "OperatingSystem" FROM "JellyfinMediaSource" WHERE "Id" = ?"#,
            r#"INSERT INTO "JellyfinMediaSource" ("Id", "ServerName") VALUES (999, 'Other')"#,
            r#"INSERT INTO "JellyfinConnection" ("Address", "JellyfinMediaSourceId") VALUES ('https://other.invalid', 999)"#,
        ),
        (
            RemoteMediaSourceKind::Emby,
            "emby",
            r#"SELECT "OperatingSystem" FROM "EmbyMediaSource" WHERE "Id" = ?"#,
            r#"INSERT INTO "EmbyMediaSource" ("Id", "ServerName") VALUES (999, 'Other')"#,
            r#"INSERT INTO "EmbyConnection" ("Address", "EmbyMediaSourceId") VALUES ('https://other.invalid', 999)"#,
        ),
    ] {
        let state = AppState::for_tests(false);
        sqlx::migrate!("../../migrations")
            .run(&state.pool)
            .await
            .unwrap();
        let app = &state.application;
        let address = format!("{base}/new");
        let id = save(&state, kind, 0, address.clone(), "initial")
            .await
            .unwrap();
        let os: String = sqlx::query_scalar(os_query)
            .bind(id)
            .fetch_one(&state.pool)
            .await
            .unwrap();
        assert_eq!(os, "Linux");
        for sql in [
            r#"INSERT INTO "MediaSource" ("Id") VALUES (999)"#,
            source,
            connection,
        ] {
            sqlx::query(sql).execute(&state.pool).await.unwrap();
        }
        let (_, key) = app.get_remote_connection(kind).await.unwrap().unwrap();
        assert!(key.is_empty());
        save(&state, kind, id, address, "rotated").await.unwrap();
        let (_, key) = app.get_remote_connection(kind).await.unwrap().unwrap();
        assert_eq!(key, "rotated");
        app.delete_remote_source(id).await.unwrap();
        let (other, key) = app.get_remote_connection(kind).await.unwrap().unwrap();
        assert_eq!(other.source_id, 999);
        assert!(key.is_empty());
        sqlx::query(r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES (?, 'other')"#)
            .bind(format!("{provider}.api_key.{}", other.address))
            .execute(&state.pool)
            .await
            .unwrap();
        let (_, key) = app.get_remote_connection(kind).await.unwrap().unwrap();
        assert_eq!(key, "other");
    }
    handle.abort();
}
