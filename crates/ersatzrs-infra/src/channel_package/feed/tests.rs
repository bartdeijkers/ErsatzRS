use super::*;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

const ITEMS: &[u8] = include_bytes!("../../../../../tests/fixtures/channel-package/feed.ndjson");

fn bundled() -> ValidatedPackage {
    ValidatedPackage {
        manifest: super::super::parse_manifest(include_bytes!(
            "../../../../../tests/fixtures/channel-package/channel.json"
        ))
        .unwrap(),
        items: Some(parse_feed(ITEMS).unwrap()),
        assets: std::collections::BTreeMap::new(),
        sha256: String::new(),
    }
}

#[tokio::test]
async fn bundled_uses_checked_items_in_order_and_never_switches_sources() {
    let items = read(bundled()).await.unwrap();
    assert_eq!(items[0].id, "morning");
    assert_eq!(items[1].id, "evening");
    let mut conflicting = bundled();
    conflicting.manifest.feed = ChannelFeed::Url("https://example.org/".into());
    assert_eq!(read(conflicting).await, Err(FeedError::Invalid));
    let mut absent = bundled();
    absent.items = None;
    assert_eq!(read(absent).await, Err(FeedError::Invalid));
}

#[tokio::test]
async fn literal_checks_cannot_be_bypassed_by_skipping_dns() {
    for unsafe_url in [
        "http://example.org/private",
        "https://@example.org/private",
        "https://operator:password@example.org/private",
        "https://127.1/private",
        "https://169.254.169.254/private",
        "https://[::1]/private",
        "https://[::ffff:7f00:1]/private",
        "https://[fc00::1]/private",
        "https://[2002:7f00:1::1]/private",
    ] {
        let mut package = bundled();
        package.manifest.feed = ChannelFeed::Url(unsafe_url.into());
        package.items = None;
        let error = read(package).await.unwrap_err();
        assert_eq!(error, FeedError::UnsafeDestination);
        assert!(!format!("{error} {error:?}").contains("private"));
    }
}

#[tokio::test]
async fn resolver_pins_all_and_only_the_checked_public_endpoints() {
    let name = "example.org";
    let public = ["1.1.1.1:9443", "[2606:4700:4700::1111]:9443"].map(|s| s.parse().unwrap());
    assert!(matches!(
        PinnedDns::new(name, std::iter::empty()),
        Err(FeedError::Unavailable)
    ));
    for private in ["10.0.0.1:9443", "[fe80::1]:9443", "[::ffff:127.0.0.1]:9443"] {
        let mixed = public.into_iter().chain([private.parse().unwrap()]);
        assert!(matches!(
            PinnedDns::new(name, mixed),
            Err(FeedError::UnsafeDestination)
        ));
    }
    let resolver = PinnedDns::new(name, public.into_iter()).unwrap();
    for _ in 0..2 {
        let mapped = resolver.resolve(name.parse().unwrap()).await.unwrap();
        assert_eq!(mapped.collect::<Vec<_>>(), public);
    }
    assert!(resolver
        .resolve("other.example.org".parse().unwrap())
        .await
        .is_err());
}

// Inject only the response transport. No test exemption in destination checks.
async fn response(headers: &str, body: &[u8]) -> Result<Vec<u8>, FeedError> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = Url::parse(&format!(
        "http://{}/private",
        listener.local_addr().unwrap()
    ))
    .unwrap();
    let serve = async {
        let (mut socket, _) = listener.accept().await.unwrap();
        let mut buffer = [0; 1024];
        socket.read_exact(&mut buffer[..4]).await.unwrap();
        assert_eq!(&buffer[..4], b"GET ");
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") {
            let count = socket.read(&mut buffer).await.unwrap();
            assert!(count > 0);
            request.extend_from_slice(&buffer[..count]);
        }
        let start = format!("HTTP/1.1 {headers}\r\nConnection: close\r\n\r\n");
        socket.write_all(start.as_bytes()).await.unwrap();
        // An oversized or disallowed response may close early.
        let _ = socket.write_all(body).await;
    };
    let ((), result) = tokio::time::timeout(Duration::from_secs(10), async {
        tokio::join!(serve, download(client().https_only(false), url))
    })
    .await
    .unwrap();
    result
}

#[tokio::test]
async fn reads_full_snapshot_and_rejects_redirects_partial_or_interrupted_bodies() {
    assert_eq!(response("200 OK", ITEMS).await.unwrap(), ITEMS);
    let redirect = response("302 Found\r\nLocation: https://127.0.0.1/", ITEMS).await;
    assert_eq!(redirect, Err(FeedError::UnsafeDestination));
    for headers in [
        "206 Partial Content",
        "200 OK\r\nContent-Range: bytes 0-127/1024",
        "200 OK\r\nContent-Length: 1024",
        "503 Unavailable",
    ] {
        assert_eq!(response(headers, ITEMS).await, Err(FeedError::Unavailable));
    }
}

#[tokio::test]
async fn rejects_oversized_declared_and_streamed_bodies() {
    let headers = format!("200 OK\r\nContent-Length: {}", MAX_FEED_BYTES + 1);
    assert_eq!(response(&headers, ITEMS).await, Err(FeedError::Invalid));
    assert_eq!(
        response("200 OK", &vec![b'x'; MAX_FEED_BYTES + 1]).await,
        Err(FeedError::Invalid)
    );
}
