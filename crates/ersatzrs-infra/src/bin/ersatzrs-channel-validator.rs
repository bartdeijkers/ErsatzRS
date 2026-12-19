//! Offline publisher tool. Never initializes the server, profile or database.

use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::Path;
use std::process::ExitCode;

use ersatzrs_addon_contract::channel_package::{parse_feed, MAX_FEED_BYTES};
use ersatzrs_infra::channel_package::{validate_package, MAX_PACKAGE_BYTES};

const USAGE: &str = "Usage: ersatzrs-channel-validator PACKAGE.zip [--feed COPY.ndjson]

Checks the package and bundled feed offline. For an HTTPS feed, supply a
local copy with --feed to check the records. No URL is fetched.";

fn main() -> ExitCode {
    match run(&std::env::args_os().skip(1).collect::<Vec<_>>()) {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[OsString]) -> Result<String, String> {
    let (path, copy) = match args {
        [arg] if arg == "--help" || arg == "-h" => return Ok(USAGE.to_owned()),
        [arg] if arg == "--version" || arg == "-V" => {
            return Ok(format!(
                "ersatzrs-channel-validator {}",
                env!("CARGO_PKG_VERSION")
            ));
        }
        [path] => (path, None),
        [path, flag, feed] if flag == "--feed" => (path, Some(feed)),
        _ => return Err(USAGE.to_owned()),
    };
    let bytes = read_bounded(path.as_ref(), MAX_PACKAGE_BYTES, "package")?;
    let package = validate_package(&bytes).map_err(|error| error.to_string())?;
    let result = match (package.items, copy) {
        (Some(_), Some(_)) => return Err("--feed requires a package with an HTTPS feed".to_owned()),
        (Some(items), None) => format!("bundled feed: {} items", items.len()),
        (None, Some(file)) => {
            let feed = read_bounded(file.as_ref(), MAX_FEED_BYTES, "feed copy")?;
            let items = parse_feed(&feed).map_err(|error| error.to_string())?;
            format!(
                "local feed copy: {} items (HTTPS URL not fetched)",
                items.len()
            )
        }
        (None, None) => {
            "HTTPS URL only: feed contents unchecked (supply --feed COPY.ndjson)".to_owned()
        }
    };
    Ok(format!(
        "Valid channel package v1: {}\nZIP SHA-256: {}\nPNG assets: {}\n{}",
        package.manifest.id,
        package.sha256,
        package.assets.len(),
        result
    ))
}

fn read_bounded(path: &Path, limit: usize, kind: &str) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|_| format!("cannot open {kind}"))?;
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| format!("cannot read {kind}"))?;
    if bytes.len() > limit {
        return Err(format!("{kind} exceeds {limit} bytes"));
    }
    Ok(bytes)
}
