use super::*;
use httpmock::prelude::*;
use serde_json::json;

#[tokio::test]
async fn explicit_sign_out_invalidates_in_flight_authorization() {
    use ersatzrs_core::repositories::MediaSourceRepository;
    let pool = pool().await;
    let pending = flow();
    let encoded = write_flow(&pool, &pending).await;
    crate::repositories::make_repositories(pool.clone())
        .media_source
        .delete_all_plex_sources_admin()
        .await
        .unwrap();
    assert!(
        commit_credentials(&pool, &encoded, &pending, "synthetic-late-token")
            .await
            .is_err()
    );
    assert!(setting(&pool, PLEX_USER_AUTH_TOKEN_KEY).await.is_none());
    assert!(setting(&pool, PENDING_FLOW_KEY).await.is_none());
}

#[tokio::test]
async fn successful_account_refresh_marks_absence_and_restores_returning_server() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let absent = server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/resources");
            then.status(200).json_body(json!([]));
        })
        .await;
    assert!(service(&server)
        .refresh_account_servers(&pool)
        .await
        .unwrap());
    let missing: Option<String> =
        sqlx::query_scalar(r#"SELECT "MissingSince" FROM "PlexMediaSource" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(missing.is_some());
    absent.delete_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/resources");
            then.status(200).json_body(json!([{
                "name": "Returned server",
                "clientIdentifier": "synthetic-server",
                "accessToken": "synthetic-server-token",
                "provides": "server", "owned": true,
                "connections": [{"uri": "http://plex.example.test:32400"}]
            }]));
        })
        .await;
    assert!(service(&server)
        .refresh_account_servers(&pool)
        .await
        .unwrap());
    let row: (String, Option<String>) = sqlx::query_as(
        r#"SELECT "ServerName", "MissingSince" FROM "PlexMediaSource" WHERE "Id" = 1"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row, ("Returned server".to_owned(), None));
    assert_old_credentials(&pool).await;
}

fn mixed_inventory(remote: &str) -> serde_json::Value {
    json!([
        {
            "name": "Owned",
            "clientIdentifier": "synthetic-server",
            "accessToken": "synthetic-owned-token",
            "provides": "server", "owned": true,
            "connections": [{"uri": "https://owned.example.test"}]
        },
        {
            "name": "Shared",
            "clientIdentifier": "synthetic-shared",
            "accessToken": "synthetic-shared-token",
            "provides": "player,server", "owned": false,
            "connections": [
                {"uri": "https://lan.example.test", "local": true},
                {"uri": "https://relay.example.test", "local": false, "relay": true},
                {"uri": remote, "local": false, "relay": false}
            ]
        },
        {
            "name": "Player",
            "clientIdentifier": "synthetic-player",
            "accessToken": "synthetic-player-token",
            "provides": "player", "owned": false
        }
    ])
}

#[tokio::test]
async fn shared_servers_require_opt_in_and_keep_their_own_credentials_and_libraries() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let inventory = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/api/v2/resources")
                .header("X-Plex-Token", "synthetic-old-token")
                .header("X-Plex-Client-Identifier", "synthetic-old-client");
            then.status(200)
                .json_body(mixed_inventory(&server.base_url()));
        })
        .await;
    let libraries = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/library/sections")
                .header("X-Plex-Token", "synthetic-shared-token");
            then.status(200)
                .json_body(json!({"MediaContainer":{"Directory":[{
                    "key":"8", "title":"Shared library", "type":"movie",
                    "Location":[{"id": 1, "path": "/media/shared"}]
                }]}}));
        })
        .await;

    let mut plex = service(&server);
    assert!(plex.refresh_account_servers(&pool).await.unwrap());
    let count = || {
        sqlx::query_scalar::<_, i64>(r#"SELECT COUNT(*) FROM "PlexMediaSource""#).fetch_one(&pool)
    };
    assert_eq!(count().await.unwrap(), 1);
    assert!(setting(&pool, "plex.server_auth_token.synthetic-shared")
        .await
        .is_none());

    plex.allow_shared_servers = true;
    assert!(plex.refresh_account_servers(&pool).await.unwrap());
    assert_eq!(count().await.unwrap(), 2);
    assert_eq!(
        load_plex_token(&pool, "synthetic-server").await.unwrap(),
        "synthetic-owned-token"
    );
    let shared_id: i64 = sqlx::query_scalar(
        r#"SELECT "Id" FROM "PlexMediaSource" WHERE "ClientIdentifier" = 'synthetic-shared'"#,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let addresses: Vec<String> = sqlx::query_scalar(
        r#"SELECT "Uri" FROM "PlexConnection" WHERE "PlexMediaSourceId" = ? ORDER BY "Id""#,
    )
    .bind(shared_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(
        addresses,
        [server.base_url(), "https://relay.example.test".to_owned()]
    );
    refresh_plex_libraries(&pool, shared_id).await.unwrap();
    libraries.assert_async().await;

    plex.allow_shared_servers = false;
    assert!(plex.refresh_account_servers(&pool).await.unwrap());
    assert!(plex_source_is_missing(&pool, shared_id).await.unwrap());
    assert!(!plex_source_is_missing(&pool, 1).await.unwrap());
    assert!(refresh_plex_libraries(&pool, shared_id).await.is_err());
    libraries.assert_async().await;

    plex.allow_shared_servers = true;
    assert!(plex.refresh_account_servers(&pool).await.unwrap());
    assert_eq!(count().await.unwrap(), 2);
    assert!(!plex_source_is_missing(&pool, shared_id).await.unwrap());
    let retained: String =
        sqlx::query_scalar(r#"SELECT "Name" FROM "Library" WHERE "MediaSourceId" = ?"#)
            .bind(shared_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(retained, "Shared library");
    inventory.assert_calls_async(4).await;
}

#[tokio::test]
async fn discovery_never_forwards_account_or_server_tokens_to_redirects() {
    let server = MockServer::start_async().await;
    let target = MockServer::start_async().await;
    let redirected = target
        .mock_async(|when, then| {
            when.method(GET);
            then.status(200);
        })
        .await;
    let resources = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/api/v2/resources")
                .header("X-Plex-Token", "synthetic-account");
            then.status(302)
                .header("Location", target.url("/resources"))
                .json_body(json!([]));
        })
        .await;
    let sections = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/library/sections")
                .header("X-Plex-Token", "synthetic-server");
            then.status(307)
                .header("Location", target.url("/sections"))
                .json_body(json!({"MediaContainer": {"size": 0}}));
        })
        .await;
    let plex = service(&server);
    assert!(plex
        .get_servers("synthetic-account", "client")
        .await
        .is_err());
    let config = PlexConnectionConfig {
        uri: server.base_url(),
        token: "synthetic-server".into(),
    };
    assert!(plex.list_libraries(&config).await.is_err());
    resources.assert_async().await;
    sections.assert_async().await;
    redirected.assert_calls_async(0).await;
}

#[tokio::test]
async fn incomplete_plex_sections_cannot_erase_a_saved_library() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let resource = PlexServerResource {
        name: "Synthetic".into(),
        client_identifier: "synthetic-server".into(),
        server_auth_token: "synthetic-token".into(),
        uris: vec![server.base_url()],
    };
    PlexService::upsert_sources(&pool, &[resource])
        .await
        .unwrap();
    let section = json!({"key": "8", "title": "Shared library", "type": "movie"});
    let valid = server
        .mock_async(|when, then| {
            when.method(GET).path("/library/sections");
            then.json_body(json!({"MediaContainer": {"size": 3, "Directory": [
                section,
                {"key":"10", "title":"Music", "type":"artist"},
                {"key":"11", "title":"Photos", "type":"photo"}
            ]}}));
        })
        .await;
    refresh_plex_libraries(&pool, 1).await.unwrap();
    valid.delete_async().await;

    let other = json!({"key":"9", "title":"Other", "type":"movie"});
    for (status, container) in [
        (206, json!({"size": 1, "Directory": [other]})),
        (200, json!({})),
        (200, json!({"size": 1})),
        (200, json!({"size": 2, "Directory": [other]})),
        (
            200,
            json!({"size": 1, "totalSize": 2, "Directory": [other]}),
        ),
        (200, json!({"offset": 1, "Directory": [other]})),
        (200, json!({"Directory": [other, other]})),
        (
            200,
            json!({"Directory": [{"key":" ", "title":"Other", "type":"movie"}]}),
        ),
        (
            200,
            json!({"Directory": [{"key":"9", "title":" ", "type":"movie"}]}),
        ),
        (
            200,
            json!({"Directory": [{"key":"9", "title":"Other", "type":"invalid"}]}),
        ),
    ] {
        let partial = server
            .mock_async(|when, then| {
                when.method(GET).path("/library/sections");
                then.status(status)
                    .json_body(json!({"MediaContainer": container}));
            })
            .await;
        assert!(refresh_plex_libraries(&pool, 1).await.is_err());
        partial.delete_async().await;
        let titles: Vec<String> =
            sqlx::query_scalar(r#"SELECT "Name" FROM "Library" WHERE "MediaSourceId" = 1"#)
                .fetch_all(&pool)
                .await
                .unwrap();
        assert_eq!(titles, ["Shared library"]);
    }

    server
        .mock_async(|when, then| {
            when.method(GET).path("/library/sections");
            then.json_body(json!({"MediaContainer": {"size": 0}}));
        })
        .await;
    refresh_plex_libraries(&pool, 1).await.unwrap();
    let count: i64 =
        sqlx::query_scalar(r#"SELECT COUNT(*) FROM "Library" WHERE "MediaSourceId" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(count, 0);
}

#[tokio::test]
async fn discovery_preserves_owned_and_unlabelled_connection_order() {
    let server = MockServer::start_async().await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/resources");
            then.status(200).json_body(json!([
                {
                    "name": "Owned",
                    "clientIdentifier": "synthetic-owned",
                    "accessToken": "synthetic-owned-token",
                    "provides": "server", "owned": true,
                    "connections": [
                        {"uri": "https://lan.example.test", "local": true},
                        {"uri": "https://remote.example.test", "local": false}
                    ]
                },
                {
                    "name": "Shared",
                    "clientIdentifier": "synthetic-shared",
                    "accessToken": "synthetic-shared-token",
                    "provides": "server", "owned": false,
                    "connections": [
                        {"uri": "https://z.example.test"},
                        {"uri": "https://a.example.test"}
                    ]
                },
                {
                    "name": "LAN only",
                    "clientIdentifier": "synthetic-lan",
                    "accessToken": "synthetic-lan-token",
                    "provides": "server", "owned": false,
                    "connections": [{"uri": "https://lan.example.test", "local": true}]
                }
            ]));
        })
        .await;
    let mut plex = service(&server);
    plex.allow_shared_servers = true;
    let servers = plex
        .get_servers("synthetic-token", "synthetic-client")
        .await
        .unwrap();
    assert_eq!(servers.len(), 3);
    assert_eq!(servers[2].uris, ["https://lan.example.test"]);
    assert_eq!(
        servers[0].uris,
        ["https://lan.example.test", "https://remote.example.test"]
    );
    assert_eq!(
        servers[1].uris,
        ["https://z.example.test", "https://a.example.test"]
    );
}

#[tokio::test]
async fn discovery_without_account_credentials_does_not_mark_servers_missing() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let probe = server
        .mock_async(|when, then| {
            when.method(GET);
            then.status(500);
        })
        .await;
    sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = 'plex.user_auth_token'"#)
        .execute(&pool)
        .await
        .unwrap();
    assert!(!service(&server)
        .refresh_account_servers(&pool)
        .await
        .unwrap());
    let missing: Option<String> =
        sqlx::query_scalar(r#"SELECT "MissingSince" FROM "PlexMediaSource" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(missing.is_none());
    probe.assert_calls_async(0).await;
}

#[tokio::test]
async fn unauthorized_discovery_clears_credentials_but_preserves_sources_and_pending_sign_in() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let encoded = write_flow(&pool, &flow()).await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/resources");
            then.status(401);
        })
        .await;
    assert!(service(&server)
        .refresh_account_servers(&pool)
        .await
        .is_err());
    assert!(setting(&pool, PLEX_USER_AUTH_TOKEN_KEY).await.is_none());
    assert!(setting(&pool, PLEX_CLIENT_IDENTIFIER_KEY).await.is_none());
    assert_eq!(setting(&pool, PENDING_FLOW_KEY).await, Some(encoded));
    let missing: Option<String> =
        sqlx::query_scalar(r#"SELECT "MissingSince" FROM "PlexMediaSource" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(missing.is_none());
}

#[tokio::test]
async fn unavailable_discovery_preserves_credentials_and_inventory() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    for status in [503, 206] {
        let response = server
            .mock_async(|when, then| {
                when.method(GET).path("/api/v2/resources");
                then.status(status).json_body(json!([]));
            })
            .await;
        assert!(service(&server)
            .refresh_account_servers(&pool)
            .await
            .is_err());
        response.delete_async().await;
    }
    assert_old_credentials(&pool).await;
    let missing: Option<String> =
        sqlx::query_scalar(r#"SELECT "MissingSince" FROM "PlexMediaSource" WHERE "Id" = 1"#)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(missing.is_none());
}

#[tokio::test]
async fn late_unauthorized_response_cannot_clear_replacement_credentials() {
    let pool = pool().await;
    clear_rejected_credentials(
        &pool,
        &(
            Some("earlier-client".to_owned()),
            Some("earlier-token".to_owned()),
        ),
    )
    .await
    .unwrap();
    assert_old_credentials(&pool).await;
}

async fn pool() -> DbPool {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .unwrap();
    sqlx::migrate!("../../migrations").run(&pool).await.unwrap();
    sqlx::raw_sql(
        r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES
        ('plex.client_identifier', 'synthetic-old-client'),
        ('plex.user_auth_token', 'synthetic-old-token');
        INSERT INTO "MediaSource" ("Id") VALUES (1);
        INSERT INTO "PlexMediaSource" ("Id", "ClientIdentifier") VALUES (1, 'synthetic-server');"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    pool
}

fn service(server: &MockServer) -> PlexService {
    PlexService {
        plex_tv_base: server.base_url(),
        allow_shared_servers: false,
        ..PlexService::new()
    }
}

async fn setting(pool: &DbPool, key: &str) -> Option<String> {
    sqlx::query_scalar(r#"SELECT "Value" FROM "ConfigElement" WHERE "Key" = ?"#)
        .bind(key)
        .fetch_optional(pool)
        .await
        .unwrap()
}

async fn write_flow(pool: &DbPool, flow: &PendingFlow) -> String {
    let encoded = serde_json::to_string(flow).unwrap();
    sqlx::query(r#"REPLACE INTO "ConfigElement" ("Key", "Value") VALUES (?, ?)"#)
        .bind(PENDING_FLOW_KEY)
        .bind(&encoded)
        .execute(pool)
        .await
        .unwrap();
    encoded
}

fn flow() -> PendingFlow {
    PendingFlow {
        id: "42".to_owned(),
        code: "synthetic-pin".to_owned(),
        client_identifier: "synthetic-new-client".to_owned(),
        expires_at: Utc::now().timestamp() + PIN_LIFETIME_SECONDS,
    }
}

async fn assert_old_credentials(pool: &DbPool) {
    assert_eq!(
        setting(pool, PLEX_CLIENT_IDENTIFIER_KEY).await.as_deref(),
        Some("synthetic-old-client")
    );
    assert_eq!(
        setting(pool, PLEX_USER_AUTH_TOKEN_KEY).await.as_deref(),
        Some("synthetic-old-token")
    );
    let count: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "PlexMediaSource""#)
        .fetch_one(pool)
        .await
        .unwrap();
    assert_eq!(count, 1);
}

#[tokio::test]
async fn forced_sign_in_keeps_old_credentials_until_validated_completion_after_restart() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let start = server
        .mock_async(|when, then| {
            when.method(POST)
                .path("/api/v2/pins")
                .query_param("strong", "true")
                .header("X-Plex-Product", "ErsatzRS")
                .header("X-Plex-Version", env!("CARGO_PKG_VERSION"));
            then.status(200)
                .json_body(json!({"id":42,"code":"synthetic-pin"}));
        })
        .await;
    let pin = service(&server)
        .start_account_authentication(&pool, true)
        .await
        .unwrap();
    assert_old_credentials(&pool).await;
    let encoded = setting(&pool, PENDING_FLOW_KEY).await.unwrap();
    let pending: PendingFlow = serde_json::from_str(&encoded).unwrap();
    assert_ne!(pending.client_identifier, "synthetic-old-client");
    assert!(pin.auth_url.contains(&pending.client_identifier));
    let pin_request = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/api/v2/pins/42")
                .query_param("code", "synthetic-pin")
                .header("X-Plex-Client-Identifier", &pending.client_identifier);
            then.status(200)
                .json_body(json!({"authToken":"synthetic-pin-token"}));
        })
        .await;
    let user = server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/api/v2/user")
                .header("X-Plex-Token", "synthetic-pin-token")
                .header("X-Plex-Client-Identifier", &pending.client_identifier)
                .header("X-Plex-Product", "ErsatzRS")
                .header("X-Plex-Version", env!("CARGO_PKG_VERSION"));
            then.status(200)
                .json_body(json!({"authToken":"synthetic-account-token"}));
        })
        .await;
    // A new adapter has no in-memory PIN state: the persisted flow binds identity.
    assert!(service(&server)
        .complete_account_authentication(&pool, &pin.id)
        .await
        .unwrap());
    assert_eq!(
        setting(&pool, PLEX_CLIENT_IDENTIFIER_KEY).await,
        Some(pending.client_identifier)
    );
    assert_eq!(
        setting(&pool, PLEX_USER_AUTH_TOKEN_KEY).await.as_deref(),
        Some("synthetic-account-token")
    );
    assert!(setting(&pool, PENDING_FLOW_KEY).await.is_none());
    start.assert_async().await;
    pin_request.assert_async().await;
    user.assert_async().await;
}

#[tokio::test]
async fn pending_null_token_does_not_change_credentials_or_consume_flow() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let encoded = write_flow(&pool, &flow()).await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/pins/42");
            then.status(200).json_body(json!({"authToken":null}));
        })
        .await;
    assert!(!service(&server)
        .complete_account_authentication(&pool, "42")
        .await
        .unwrap());
    assert_eq!(setting(&pool, PENDING_FLOW_KEY).await, Some(encoded));
    assert_old_credentials(&pool).await;
}

#[tokio::test]
async fn expired_pin_and_wrong_pin_never_contact_provider_or_replace_credentials() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    let probe = server
        .mock_async(|when, then| {
            when.method(GET);
            then.status(500);
        })
        .await;
    let mut pending = flow();
    let encoded = write_flow(&pool, &pending).await;
    assert!(service(&server)
        .complete_account_authentication(&pool, "wrong")
        .await
        .is_err());
    assert_eq!(setting(&pool, PENDING_FLOW_KEY).await, Some(encoded));
    pending.expires_at = Utc::now().timestamp() - 1;
    write_flow(&pool, &pending).await;
    assert!(service(&server)
        .complete_account_authentication(&pool, "42")
        .await
        .is_err());
    assert!(setting(&pool, PENDING_FLOW_KEY).await.is_none());
    assert_old_credentials(&pool).await;
    probe.assert_calls_async(0).await;
}

#[tokio::test]
async fn rejected_account_clears_only_pending_flow_and_retains_working_credentials() {
    let pool = pool().await;
    let server = MockServer::start_async().await;
    write_flow(&pool, &flow()).await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/pins/42");
            then.status(200)
                .json_body(json!({"authToken":"synthetic-rejected-token"}));
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(GET).path("/api/v2/user");
            then.status(401)
                .body("synthetic-rejected-token must not appear in an error");
        })
        .await;
    let error = service(&server)
        .complete_account_authentication(&pool, "42")
        .await
        .unwrap_err();
    assert!(!error.to_string().contains("synthetic-rejected-token"));
    assert!(setting(&pool, PENDING_FLOW_KEY).await.is_none());
    assert_old_credentials(&pool).await;
}

#[tokio::test]
async fn superseded_completion_cannot_consume_or_overwrite_newer_flow() {
    let pool = pool().await;
    let old = flow();
    let encoded = write_flow(&pool, &old).await;
    let mut newer = flow();
    newer.id = "43".to_owned();
    let newer_encoded = write_flow(&pool, &newer).await;
    assert!(
        commit_credentials(&pool, &encoded, &old, "synthetic-stale-token")
            .await
            .is_err()
    );
    clear_pending(&pool, &encoded).await.unwrap();
    assert_eq!(setting(&pool, PENDING_FLOW_KEY).await, Some(newer_encoded));
    assert_old_credentials(&pool).await;
}

#[tokio::test]
async fn failed_credential_write_rolls_back_identity_and_pending_claim() {
    let pool = pool().await;
    let pending = flow();
    let encoded = write_flow(&pool, &pending).await;
    sqlx::raw_sql(
        r#"CREATE TRIGGER "RejectSyntheticCredential" BEFORE INSERT ON "ConfigElement"
        WHEN NEW."Key" = 'plex.user_auth_token'
        BEGIN SELECT RAISE(ABORT, 'synthetic write failure'); END;"#,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        commit_credentials(&pool, &encoded, &pending, "synthetic-new-token")
            .await
            .is_err()
    );
    assert_eq!(setting(&pool, PENDING_FLOW_KEY).await, Some(encoded));
    assert_old_credentials(&pool).await;
}
