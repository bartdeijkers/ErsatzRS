use super::*;
use serde_json::{json, Value};
use std::fmt::Write as _;

fn manifest() -> Value {
    json!({
        "version":1,"id":"demo.news","name":"Nieuws – 日本語","logo":"logo.png",
        "graphics":[{"id":"bug","image":"bug.png","position":"top-right","width_percent":12,"opacity_percent":80}],
        "feed":{"file":"feed.ndjson"}
    })
}

fn parse(value: &Value) -> Result<ChannelManifest, ChannelPackageError> {
    parse_manifest(&serde_json::to_vec(value).unwrap())
}

#[test]
fn accepts_manifest_with_one_feed_and_four_corners() {
    let mut value = manifest();
    let result = parse(&value).unwrap();
    assert_eq!(result.id, "demo.news");
    assert_eq!(result.feed, ChannelFeed::File("feed.ndjson".into()));
    assert_eq!(result.graphics[0].position, GraphicPosition::TopRight);
    for corner in ["top-left", "bottom-right", "bottom-left"] {
        value["graphics"][0]["position"] = json!(corner);
        assert!(parse(&value).is_ok());
    }
    value.as_object_mut().unwrap().remove("graphics");
    value["feed"] = json!({"url":"https://EXAMPLE.test:443/a/../feed"});
    let result = parse(&value).unwrap();
    assert_eq!(
        result.feed,
        ChannelFeed::Url("https://example.test/feed".into())
    );
    assert!(result.graphics.is_empty());
    value["name"] = json!("映".repeat(50));
    assert!(parse(&value).is_ok());
}

#[test]
fn rejects_malformed_documents_and_unsafe_assets() {
    for feed in [
        json!({"file":"renamed.ndjson"}),
        json!({"url":"http://example.test/feed"}),
        json!({"file":"feed.ndjson","url":"https://example.test"}),
        json!({}),
        json!(null),
    ] {
        let mut value = manifest();
        value["feed"] = feed;
        assert!(parse(&value).is_err());
    }
    for (field, invalid) in [
        ("id", json!("Very.bad")),
        ("id", json!("x".repeat(129))),
        ("name", json!(" \t")),
        ("name", json!("a\u{202e}b")),
        ("name", json!("映".repeat(51))),
        ("extra", json!(true)),
        ("version", json!(2)),
        ("version", json!("1")),
        ("graphics", json!(null)),
        ("graphics", json!([["one", "one.png", "top-left", 10, 10]])),
    ] {
        let mut value = manifest();
        value[field] = invalid;
        assert!(parse(&value).is_err(), "{field}");
    }
    for file in [
        "Logo.png",
        "CON.png",
        "nul.cover.png",
        "lpt9.png",
        "com1.png",
        "../bad.png",
        "bad/logo.png",
        "a\\b.png",
        ".png",
        "foo..bar.png",
        "a.jpg",
        "a:stream.png",
    ] {
        let mut value = manifest();
        value["logo"] = json!(file);
        assert!(parse(&value).is_err(), "{file}");
    }
    let text = manifest().to_string();
    let duplicate = text.replacen('{', r#"{"version":1,"#, 1);
    assert!(parse_manifest(duplicate.as_bytes()).is_err());
    assert!(parse_manifest(format!("{text}[]").as_bytes()).is_err());
    assert!(
        parse_manifest(b"[1,\"demo\",\"name\",\"logo.png\",[],{\"file\":\"feed.ndjson\"}]")
            .is_err()
    );
}

#[test]
fn graphics_can_share_images_but_require_unique_ids_and_bounded_placement() {
    for (field, invalid) in [
        ("id", json!("bad id")),
        ("image", json!("../bad.png")),
        ("position", json!("left")),
        ("position", json!({"top-left":null})),
        ("width_percent", json!(101)),
        ("opacity_percent", json!(0)),
        ("width_percent", json!(1.5)),
        ("script", json!("no")),
    ] {
        let mut value = manifest();
        value["graphics"][0][field] = invalid;
        assert!(parse(&value).is_err());
    }
    let mut value = manifest();
    let mut graphics = Vec::new();
    for index in 0..MAX_GRAPHICS {
        graphics.push(json!({"id":format!("g{index}"),"image":"logo.png",
            "position":"bottom-left","width_percent":1,"opacity_percent":100}));
    }
    value["graphics"] = json!(graphics);
    assert!(parse(&value).is_ok());
    let mut duplicate = value.clone();
    duplicate["graphics"][1]["id"] = duplicate["graphics"][0]["id"].clone();
    assert!(parse(&duplicate).is_err());
    graphics.push(manifest()["graphics"][0].clone());
    value["graphics"] = json!(graphics);
    assert!(parse(&value).is_err());
}

#[test]
fn rejects_unsafe_hosts_without_echoing_input() {
    for invalid in [
        "https://127.1",
        "https://0x7f000001",
        "https://0.0.0.0",
        "https://10.1.1.1",
        "https://192.168.10.1",
        "https://169.254.169.254",
        "https://100.64.0.1",
        "https://172.31.0.1",
        "https://224.0.0.1",
        "https://[::1]",
        "https://[::ffff:7f00:1]",
        "https://[fc00::1]",
        "https://[fe80::a]",
        "https://[2001:db8::1]",
        "https://LOCALHOST.",
        "https://a.localhost",
        "https://a.local",
        "https://router",
        "https://user:pass@example.test",
        "https://@example.test",
        "https:///example.test",
        "file://example.test",
        "https://exa\nmple.test",
        "https://example.test/%0D",
        "https://example.test/%zz",
        "https://bad_.test",
        "https://example.test:0",
    ] {
        let url = format!("{invalid}/sensitive");
        let mut value = manifest();
        value["feed"] = json!({"url":url});
        let err = parse(&value).unwrap_err();
        assert!(!err.to_string().contains("sensitive"), "{invalid}");
        let record = json!({"id":"item","url":url});
        let err = parse_feed(record.to_string().as_bytes()).unwrap_err();
        assert!(err.to_string().starts_with("feed line 1"));
        assert!(!err.to_string().contains("sensitive"));
    }
    for host in ["8.8.8.8", "[2606:4700:4700::1111]", "example.test"] {
        assert!(urls::canonical(&format!("https://{host}/video"), true).is_some());
    }
}

const FIRST: &str = r#"{"id":"b-1","url":"http://EXAMPLE.test:80","title":"Música"}"#;

#[test]
fn preserves_order_and_rejects_bad_snapshot_as_a_unit() {
    let items = parse_feed(
        format!("{FIRST}\r\n{{\"id\":\"a\",\"url\":\"https://example.test/two\"}}\r\n").as_bytes(),
    )
    .unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].title.as_deref(), Some("Música"));
    assert_eq!(items[0].url, "http://example.test/");
    assert_eq!(items[1].id, "a");
    assert_eq!(items[1].title, None);
    assert!(parse_feed(&[]).is_err());
    for bad in [
        FIRST,
        " ",
        "\r",
        "\n",
        "{}",
        "[]",
        "false",
        "secret",
        r#"["id","https://example.test","secret"]"#,
        r#"{"id":"a","id":"b","url":"https://example.test"}"#,
        r#"{"id":"a","url":"https://example.test","title":null}"#,
        r#"{"id":"a","url":"https://example.test","secret":true}"#,
        r#"{"id":"a","url":"https://example.test","title":"a\u0000b"}"#,
        r#"{"id":"a","url":"https://example.test"}{}"#,
    ] {
        let err = parse_feed(format!("{FIRST}\n{bad}").as_bytes()).unwrap_err();
        assert!(err.to_string().starts_with("feed line 2"));
        assert!(!err.to_string().contains("secret"));
    }
}

#[test]
fn enforces_byte_and_row_limits_including_line_endings() {
    let mut bytes = manifest().to_string().into_bytes();
    bytes.resize(MAX_MANIFEST_BYTES, b' ');
    assert!(parse_manifest(&bytes).is_ok());
    bytes.push(b' ');
    assert!(parse_manifest(&bytes).is_err());
    let mut row = FIRST.as_bytes().to_vec();
    row.resize(MAX_ROW_BYTES, b' ');
    row.extend_from_slice(b"\r\n");
    assert!(parse_feed(&row).is_ok());
    row.insert(0, b' ');
    assert!(parse_feed(&row).is_err());
    let mut feed = String::new();
    for id in 0..MAX_FEED_ITEMS {
        writeln!(
            feed,
            "{{\"id\":\"{id}\",\"url\":\"https://example.test/{id}\"}}"
        )
        .unwrap();
    }
    assert_eq!(parse_feed(feed.as_bytes()).unwrap().len(), MAX_FEED_ITEMS);
    feed.push_str(FIRST);
    assert!(parse_feed(feed.as_bytes()).is_err());
    assert!(matches!(
        parse_feed(&vec![b' '; MAX_FEED_BYTES + 1]),
        Err(ChannelPackageError::Feed(_))
    ));
}
