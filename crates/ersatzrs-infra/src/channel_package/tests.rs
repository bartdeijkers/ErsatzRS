use super::*;
mod refresh;
use std::io::Write as _;
use zip::{write::SimpleFileOptions, CompressionMethod, ZipWriter};

const LOGO: &[u8] = include_bytes!("../../../../tests/fixtures/channel-package/logo.png");
const BUNDLED: &[u8] = br#"{"version":1,"id":"demo.news","name":"News","logo":"logo.png",
    "graphics":[{"id":"bug","image":"bug.png","position":"top-right","width_percent":12,"opacity_percent":80}],
    "feed":{"file":"feed.ndjson"}}"#;
const REMOTE: &[u8] = br#"{"version":1,"id":"demo.news","name":"News","logo":"logo.png",
    "feed":{"url":"https://example.org/programmes.ndjson"}}"#;
const ITEMS: &[u8] = br#"{"id":"two","url":"https://example.org/b"}
{"id":"one","url":"https://example.org/a"}"#;

fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for &(name, data) in files {
        writer.start_file(name, options).unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[test]
fn bundled_package_preserves_feed_order_and_only_returns_declared_images() {
    let bytes = archive(&[
        ("bug.png", LOGO),
        (FEED, ITEMS),
        (MANIFEST, BUNDLED),
        ("logo.png", LOGO),
    ]);
    let parsed = validate_package(&bytes).unwrap();
    assert_eq!(parsed.manifest.id, "demo.news");
    let items = parsed.items.unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, "two");
    assert_eq!(items[1].id, "one");
    assert_eq!(parsed.assets.len(), 2);
    assert_eq!(parsed.assets["logo.png"], LOGO);
    assert_eq!(parsed.assets["bug.png"], LOGO);
    assert_eq!(parsed.sha256.len(), 64);
    assert_eq!(parsed.sha256, validate_package(&bytes).unwrap().sha256);
}

#[test]
fn graphic_can_reuse_the_logo_without_permitting_surplus_assets() {
    let manifest = std::str::from_utf8(BUNDLED)
        .unwrap()
        .replace("bug.png", "logo.png");
    let files = [
        (MANIFEST, manifest.as_bytes()),
        (FEED, ITEMS),
        ("logo.png", LOGO),
        ("bug.png", LOGO),
    ];
    let parsed = validate_package(&archive(&files[..3])).unwrap();
    assert_eq!(parsed.assets.len(), 1);
    assert_eq!(parsed.manifest.graphics[0].image, parsed.manifest.logo);
    assert!(matches!(
        validate_package(&archive(&files)),
        Err(PackageError::Contents)
    ));
}

#[test]
fn remote_package_has_no_downloaded_items_and_rejects_an_extra_feed() {
    let files = [(MANIFEST, REMOTE), ("logo.png", LOGO), (FEED, ITEMS)];
    let parsed = validate_package(&archive(&files[..2])).unwrap();
    assert!(matches!(parsed.manifest.feed, ChannelFeed::Url(_)));
    assert!(parsed.items.is_none());
    assert!(matches!(
        validate_package(&archive(&files)),
        Err(PackageError::Contents)
    ));
}

#[test]
fn missing_malformed_or_surplus_members_fail_the_complete_package() {
    let files = [
        (MANIFEST, BUNDLED),
        (FEED, ITEMS),
        ("logo.png", LOGO),
        ("bug.png", LOGO),
    ];
    for skip in 0..files.len() {
        let mut partial = files.to_vec();
        partial.remove(skip);
        assert!(validate_package(&archive(&partial)).is_err());
    }
    for name in [
        "other.png",
        "path/extra.png",
        "../extra.png",
        "parent/../extra.png",
        "LOGO.PNG",
        "a\\b.png",
        "C:extra.png",
        "run.sh",
    ] {
        let mut surplus = files.to_vec();
        surplus.push((name, LOGO));
        assert!(validate_package(&archive(&surplus)).is_err());
    }
    let mut invalid = files;
    invalid[3].1 = b"not an image";
    assert!(matches!(
        validate_package(&archive(&invalid)),
        Err(PackageError::Image(_))
    ));
}

#[test]
fn contract_errors_report_a_location_without_echoing_input() {
    let invalid = br#"{"id":"one","url":"https://secret@example.org/media"}"#;
    let files = [
        (MANIFEST, BUNDLED),
        (FEED, invalid.as_slice()),
        ("logo.png", LOGO),
        ("bug.png", LOGO),
    ];
    let Err(PackageError::Contract(error)) = validate_package(&archive(&files)) else {
        panic!("expected redacted feed error");
    };
    assert!(error.to_string().contains("feed line 1"));
    assert!(!error.to_string().contains("secret"));
    let Err(PackageError::Contract(error)) = validate_package(&archive(&[(MANIFEST, invalid)]))
    else {
        panic!("expected redacted manifest error");
    };
    assert!(!error.to_string().contains("secret"));
}

#[test]
fn directories_links_and_executable_assets_are_rejected() {
    for kind in ["directory", "link", "executable"] {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        match kind {
            "directory" => writer.add_directory("unused/", options).unwrap(),
            "link" => writer
                .add_symlink("logo.png", "other.png", options)
                .unwrap(),
            _ => writer
                .start_file("logo.png", options.unix_permissions(0o755))
                .unwrap(),
        }
        let bytes = writer.finish().unwrap().into_inner();
        assert!(matches!(
            validate_package(&bytes),
            Err(PackageError::Entries)
        ));
    }
}

#[test]
fn duplicate_names_and_conflicting_local_headers_are_rejected() {
    let mut bytes = archive(&[("logo.png", LOGO), ("copy.png", LOGO)]);
    // Alter the local name first, then make both central names identical.
    for _ in 0..2 {
        let offset = bytes.windows(8).position(|w| w == b"copy.png").unwrap();
        bytes[offset..offset + 8].copy_from_slice(b"logo.png");
        assert!(matches!(
            validate_package(&bytes),
            Err(PackageError::Headers)
        ));
    }
}

#[test]
fn archive_and_entry_limits_apply_before_document_parsing() {
    let mut bytes = archive(&[(MANIFEST, REMOTE), ("logo.png", LOGO)]);
    bytes.resize(MAX_PACKAGE_BYTES + 1, 0);
    assert!(matches!(
        validate_package(&bytes),
        Err(PackageError::Archive)
    ));
    for (name, limit) in [
        (MANIFEST, MAX_MANIFEST_BYTES),
        (FEED, MAX_FEED_BYTES),
        ("logo.png", MAX_PNG_BYTES),
    ] {
        let bytes = archive(&[(name, &vec![0; limit + 1])]);
        assert!(matches!(
            validate_package(&bytes),
            Err(PackageError::FileSize)
        ));
    }
    let names = (0..=MAX_ENTRIES)
        .map(|id| format!("asset{id}.png"))
        .collect::<Vec<_>>();
    let files = names
        .iter()
        .map(|name| (name.as_str(), LOGO))
        .collect::<Vec<_>>();
    assert!(matches!(
        validate_package(&archive(&files)),
        Err(PackageError::Entries)
    ));
}

#[test]
fn expanded_budget_counts_all_images_and_detects_false_sizes() {
    let data = vec![0; MAX_PNG_BYTES];
    let files = [
        "a.png", "b.png", "c.png", "d.png", "e.png", "f.png", "g.png",
    ]
    .map(|name| (name, data.as_slice()));
    let bytes = archive(&files);
    assert!(bytes.len() < MAX_PACKAGE_BYTES);
    assert!(matches!(
        validate_package(&bytes),
        Err(PackageError::Expansion)
    ));
    let mut input = Cursor::new([1, 2, 3, 4]);
    assert!(matches!(
        read_entry(&mut input, 2),
        Err(PackageError::Corrupt)
    ));
    assert_eq!(input.position(), 3);
    assert!(matches!(
        read_entry(&[1][..], 2),
        Err(PackageError::Corrupt)
    ));
}
