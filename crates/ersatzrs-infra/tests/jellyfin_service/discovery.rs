use ersatzrs_core::repositories::{JellyfinConnectionConfig, JellyfinService as _};
use ersatzrs_infra::jellyfin::{fetch_server_information, JellyfinService};
use httpmock::prelude::*;
use serde_json::json;

fn config(server: &MockServer) -> JellyfinConnectionConfig {
    JellyfinConnectionConfig {
        address: server.url("/jellyfin/"),
        authorization_header: "MediaBrowser Token=\"test\"".to_owned(),
    }
}

#[tokio::test]
async fn jellyfin_discovery_authenticates_both_requests_and_filters_unsupported_libraries() {
    let server = MockServer::start_async().await;
    let config = config(&server);
    server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/jellyfin/System/Info")
                .header("Authorization", &config.authorization_header);
            then.status(200).json_body(json!({"ServerName":"TV"}));
        })
        .await;
    server
        .mock_async(|when, then| {
            when.method(GET)
                .path("/jellyfin/Library/VirtualFolders")
                .header("Authorization", &config.authorization_header);
            then.status(200).json_body(json!([
                {"itemId":"1", "name":"TV", "collectionType":"tvshows"},
                {"ItemId":"2", "Name":"Music", "CollectionType":"music"}
            ]));
        })
        .await;

    let info = fetch_server_information(&config.address, "test")
        .await
        .unwrap();
    assert_eq!(info.server_name, "TV");
    let libraries = JellyfinService::new()
        .list_libraries(&config)
        .await
        .unwrap();
    assert_eq!(libraries.len(), 1);
    assert_eq!(libraries[0].item_id, "1");
}

#[tokio::test]
async fn jellyfin_discovery_rejects_denied_partial_and_redirected_requests_without_leaks() {
    for status in [401, 403, 206, 302] {
        let server = MockServer::start_async().await;
        let config = config(&server);
        let destination = server
            .mock_async(|when, then| {
                when.method(GET).path("/redirect");
                then.status(200).json_body(json!([]));
            })
            .await;
        for path in ["/jellyfin/System/Info", "/jellyfin/Library/VirtualFolders"] {
            server
                .mock_async(|when, then| {
                    when.method(GET).path(path);
                    then.status(status)
                        .header("Location", "/redirect")
                        .body("private response");
                })
                .await;
        }
        let expected = format!("Jellyfin returned HTTP {status}");
        let info = fetch_server_information(&config.address, "test")
            .await
            .unwrap_err();
        assert_eq!(info, expected);
        let error = JellyfinService::new()
            .list_libraries(&config)
            .await
            .unwrap_err()
            .to_string();
        assert!(error.contains(&expected));
        assert!(!error.contains(&server.base_url()));
        assert!(!error.contains("private response"));
        assert!(!error.contains("test"));
        destination.assert_calls_async(0).await;
    }
}

#[tokio::test]
async fn jellyfin_discovery_rejects_invalid_identities_and_incomplete_inventories() {
    for (info, inventory) in [
        (
            json!({}),
            json!([{"Name":"TV", "CollectionType":"tvshows"}]),
        ),
        (
            json!({"ServerName":" "}),
            json!([{"ItemId":" ", "Name":"TV", "CollectionType":"tvshows"}]),
        ),
        (
            json!({"ServerName":false}),
            json!([
                {"ItemId":"1", "Name":"TV", "CollectionType":"tvshows"},
                {"ItemId":"1", "Name":"Movies", "CollectionType":"movies"}
            ]),
        ),
    ] {
        let server = MockServer::start_async().await;
        let config = config(&server);
        server
            .mock_async(|when, then| {
                when.method(GET).path("/jellyfin/System/Info");
                then.status(200).json_body(info);
            })
            .await;
        server
            .mock_async(|when, then| {
                when.method(GET).path("/jellyfin/Library/VirtualFolders");
                then.status(200).json_body(inventory);
            })
            .await;
        assert!(fetch_server_information(&config.address, "test")
            .await
            .is_err());
        assert!(JellyfinService::new()
            .list_libraries(&config)
            .await
            .is_err());
    }
}

#[tokio::test]
async fn jellyfin_discovery_limits_response_size_before_decoding() {
    let server = MockServer::start_async().await;
    let config = config(&server);
    server
        .mock_async(|when, then| {
            when.method(GET).path("/jellyfin/Library/VirtualFolders");
            then.status(200)
                .body(format!("[]{}", " ".repeat(4 * 1024 * 1024)));
        })
        .await;
    let error = JellyfinService::new()
        .list_libraries(&config)
        .await
        .unwrap_err();
    assert!(error.to_string().contains("too large"));
}
