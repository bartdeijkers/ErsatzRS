//! Exercise the documented publisher fixture through the standalone command.

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Output};

use zip::{write::SimpleFileOptions, ZipWriter};

const MANIFEST: &str = include_str!("../../../tests/fixtures/channel-package/channel.json");
const LOGO: &[u8] = include_bytes!("../../../tests/fixtures/channel-package/logo.png");
const FEED: &[u8] = include_bytes!("../../../tests/fixtures/channel-package/feed.ndjson");

fn package(dir: &Path, remote: bool) {
    let mut manifest: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    if remote {
        manifest["feed"] = serde_json::json!({"url":"https://feed.example.org/programming.ndjson"});
    }
    let mut zip = ZipWriter::new(std::fs::File::create(dir.join("test.zip")).unwrap());
    let options = SimpleFileOptions::default();
    zip.start_file("channel.json", options).unwrap();
    serde_json::to_writer(&mut zip, &manifest).unwrap();
    zip.start_file("logo.png", options).unwrap();
    zip.write_all(LOGO).unwrap();
    if !remote {
        zip.start_file("feed.ndjson", options).unwrap();
        zip.write_all(FEED).unwrap();
    }
    zip.finish().unwrap();
}

fn invoke(dir: &Path, args: &[&str]) -> Output {
    let profile = dir.join("unopened");
    #[expect(
        clippy::disallowed_methods,
        reason = "Nextest supplies the relocated test executable independently of app configuration"
    )]
    let binary = std::env::var_os("NEXTEST_BIN_EXE_ersatzrs-channel-validator")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ersatzrs-channel-validator").into());
    let result = Command::new(binary)
        .current_dir(dir)
        .env("ERSATZRS_APP_STATE_DIR", &profile)
        .env("ERSATZRS_APP_DATA_DIR", &profile)
        .env("DATABASE_URL", "invalid://no-startup")
        .args(args)
        .output()
        .unwrap();
    assert!(!profile.exists());
    result
}

#[test]
fn channel_package_cli_validates_the_bundled_example_and_refuses_a_second_feed() {
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), false);
    let result = invoke(dir.path(), &["test.zip"]);
    assert!(result.status.success(), "{result:?}");
    let out = String::from_utf8(result.stdout).unwrap();
    assert!(out.contains("demo.news"));
    assert!(out.contains("bundled feed: 2 items"));
    let extra = invoke(dir.path(), &["test.zip", "--feed", "missing"]);
    assert!(!extra.status.success());
    assert!(String::from_utf8(extra.stderr).unwrap().contains("HTTPS"));
}

#[test]
fn channel_package_cli_distinguishes_unchecked_remote_content_from_a_local_copy() {
    let dir = tempfile::tempdir().unwrap();
    package(dir.path(), true);
    let remote = invoke(dir.path(), &["test.zip"]);
    assert!(remote.status.success(), "{remote:?}");
    let out = String::from_utf8(remote.stdout).unwrap();
    assert!(out.contains("feed contents unchecked"));
    assert!(!out.contains("feed.example.org"));

    let args = ["test.zip", "--feed", "copy.ndjson"];
    let path = dir.path().join("copy.ndjson");
    std::fs::write(&path, FEED).unwrap();
    let checked = invoke(dir.path(), &args);
    assert!(checked.status.success(), "{checked:?}");
    assert!(String::from_utf8(checked.stdout)
        .unwrap()
        .contains("local feed copy: 2 items"));

    std::fs::write(
        path,
        b"{\"id\":\"one\",\"url\":\"https://user:private@example.org/\"}",
    )
    .unwrap();
    let invalid = invoke(dir.path(), &args);
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    let message = String::from_utf8(invalid.stderr).unwrap();
    assert!(message.contains("line 1"));
    assert!(!message.contains("private"));
    assert!(!message.contains("example.org"));
}

#[test]
fn channel_package_cli_bounds_file_reads_and_does_not_disclose_paths() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("private.zip");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(ersatzrs_infra::channel_package::MAX_PACKAGE_BYTES as u64 + 1)
        .unwrap();
    drop(file);
    let invalid = invoke(dir.path(), &["private.zip"]);
    assert!(!invalid.status.success());
    let message = String::from_utf8(invalid.stderr).unwrap();
    assert!(message.contains("exceeds"));
    assert!(!message.contains("private"));
}
