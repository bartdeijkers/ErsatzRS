use super::*;
use httpmock::MockServer;
use serde_json::{json, Value};

fn metadata(version: &str) -> Value {
    json!({
        "tag_name": format!("v{version}"),
        "draft": false,
        "prerelease": false,
        "published_at": "2026-12-01T10:00:00Z",
        "assets": [{
            "name": ASSET,
            "state": "uploaded",
            "digest": format!("sha256:{}", sha256_hex(b"zip")),
            "size": 3,
            "browser_download_url": format!("{DOWNLOAD_BASE}/v{version}/{ASSET}")
        }]
    })
}

#[test]
fn discovery_keeps_stable_published_archives_at_or_above_installed_in_version_order() {
    let installed = Version::new(0, 13, 0);
    let mut draft = metadata("3.0.0");
    draft["draft"] = true.into();
    let mut prerelease = metadata("2.0.0");
    prerelease["prerelease"] = true.into();
    let mut unpublished = metadata("1.0.0");
    unpublished["published_at"] = Value::Null;
    let mut assetless = metadata("0.13.1");
    assetless["assets"] = json!([]);
    let page = json!([
        metadata("0.14.0"),
        metadata("0.13.0"),
        draft,
        prerelease,
        unpublished,
        assetless,
        metadata("0.13.3-rc.1"),
        metadata("0.13.3+custom"),
        metadata("0.13.2"),
        metadata("0.9.0")
    ]);
    let mut found = BTreeMap::new();
    assert!(collect_page(&serde_json::to_vec(&page).unwrap(), &installed, &mut found).unwrap());
    assert_eq!(
        found
            .into_values()
            .rev()
            .map(|r| r.version)
            .collect::<Vec<_>>(),
        [Version::new(0, 14, 0), Version::new(0, 13, 2), installed]
    );
}

#[test]
fn rejects_ambiguous_or_unverifiable_assets_and_conflicting_reissued_metadata() {
    let installed = Version::new(0, 13, 2);
    let original = metadata("0.13.2");
    let mut found = BTreeMap::new();
    let mut collect = |value: Value| {
        collect_page(
            &serde_json::to_vec(&[value]).unwrap(),
            &installed,
            &mut found,
        )
    };
    collect(original.clone()).unwrap();
    let mut changed = original.clone();
    changed["assets"][0]["digest"] = format!("sha256:{}", sha256_hex(b"BAD")).into();
    assert_eq!(collect(changed).unwrap_err().code, "integrity");
    let mut duplicate = original.clone();
    duplicate["assets"]
        .as_array_mut()
        .unwrap()
        .push(original["assets"][0].clone());
    assert_eq!(collect(duplicate).unwrap_err().code, "metadata");
    for (key, value, code) in [
        ("digest", Value::Null, "integrity"),
        ("digest", "sha256:1234".into(), "integrity"),
        ("size", 0.into(), "integrity"),
        ("size", (MAX_PACKAGE_BYTES + 1).into(), "integrity"),
        ("state", "open".into(), "metadata"),
        (
            "browser_download_url",
            format!("{DOWNLOAD_BASE}/v0.13.3/{ASSET}").into(),
            "origin",
        ),
    ] {
        let mut changed = original.clone();
        changed["assets"][0][key] = value;
        assert_eq!(collect(changed).unwrap_err().code, code);
    }
}

#[test]
fn full_metadata_pages_continue_with_bounded_cardinality() {
    let installed = Version::new(1, 0, 1);
    let mut page: Vec<Value> = (1..=PER_PAGE)
        .map(|v| metadata(&format!("1.0.{v}")))
        .collect();
    let mut found = BTreeMap::new();
    assert!(!collect_page(&serde_json::to_vec(&page).unwrap(), &installed, &mut found).unwrap());
    page.push(metadata("2.0.0"));
    assert_eq!(
        collect_page(&serde_json::to_vec(&page).unwrap(), &installed, &mut found)
            .unwrap_err()
            .code,
        "metadata"
    );
}

#[test]
fn redirect_destinations_only_allow_https_github_release_assets() {
    let path = "/github-production-release-asset-2e65be/42/archive";
    let host = "release-assets.githubusercontent.com";
    for candidate in [
        format!("http://{host}{path}"),
        format!("https://{host}.example.org{path}"),
        format!("https://user@{host}{path}"),
        format!("https://{host}:8443{path}"),
        format!("https://{host}/unrelated/archive"),
        format!("https://{host}/github-production-release-asset-unrelated/archive"),
        format!("https://{host}{path}#fragment"),
    ] {
        assert!(!is_asset_cdn(&Url::parse(&candidate).unwrap()));
    }
    assert!(is_asset_cdn(
        &Url::parse(&format!(
            "https://{host}/github-production-release-asset/42/archive"
        ))
        .unwrap()
    ));
    for host in [host, "objects.githubusercontent.com"] {
        assert!(is_asset_cdn(
            &Url::parse(&format!("https://{host}{path}?download=1")).unwrap()
        ));
    }
}

#[test]
fn retry_after_handles_http_dates_and_github_rate_reset_without_retrying_early() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_millis(100_500);
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::RETRY_AFTER,
        "Thu, 01 Jan 1970 00:02:00 GMT".parse().unwrap(),
    );
    let unavailable = response_error(StatusCode::SERVICE_UNAVAILABLE, &headers, now);
    assert_eq!(
        (unavailable.code, unavailable.retry_after_seconds),
        ("http", Some(20))
    );
    headers.insert("x-ratelimit-remaining", "0".parse().unwrap());
    headers.insert("x-ratelimit-reset", "131".parse().unwrap());
    let forbidden = response_error(StatusCode::FORBIDDEN, &headers, now);
    assert_eq!(
        (forbidden.code, forbidden.retry_after_seconds),
        ("rate-limit", Some(31))
    );
    headers.insert(header::RETRY_AFTER, "45".parse().unwrap());
    let limited = response_error(StatusCode::TOO_MANY_REQUESTS, &headers, now);
    assert_eq!(
        (limited.code, limited.retry_after_seconds),
        ("rate-limit", Some(45))
    );
    headers.clear();
    assert_eq!(
        response_error(StatusCode::FORBIDDEN, &headers, now).code,
        "http"
    );
    assert_eq!(
        response_error(StatusCode::TEMPORARY_REDIRECT, &headers, now).code,
        "origin"
    );
}

#[tokio::test]
async fn verifies_archive_size_and_hash_before_returning_any_bytes() {
    let server = MockServer::start_async().await;
    let release = Release {
        version: Version::new(1, 0, 0),
        size: 3,
        sha256: sha256_hex(b"zip"),
    };
    for (path, status, body, error) in [
        ("/exact", 200, "zip", None),
        ("/truncated", 200, "zi", Some("integrity")),
        ("/oversize", 200, "zip!", Some("integrity")),
        ("/altered", 200, "bad", Some("integrity")),
        ("/partial", 206, "zip", Some("http")),
    ] {
        let _mock = server
            .mock_async(|when, then| {
                when.path(path);
                then.status(status).body(body);
            })
            .await;
        let response = reqwest::get(server.url(path)).await.unwrap();
        let result = verified_archive(response, &release).await;
        match error {
            Some(expected) => assert_eq!(result.unwrap_err().code, expected),
            None => assert_eq!(result.unwrap(), b"zip"),
        }
    }
}
