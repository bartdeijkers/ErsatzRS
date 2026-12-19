//! Version inspection must exit before profile selection, locking or migration.

#[test]
fn version_cli_leaves_the_profile_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("unopened");
    for flag in ["--version", "-V"] {
        let output = std::process::Command::new(server_binary())
            .arg(flag)
            .current_dir(temp.path())
            .env("ERSATZRS_APP_STATE_DIR", &profile)
            .env("ERSATZRS_APP_DATA_DIR", &profile)
            .env("DATABASE_URL", "invalid://no-startup")
            .output()
            .unwrap();
        assert!(output.status.success());
        assert_eq!(
            String::from_utf8(output.stdout).unwrap().trim(),
            concat!("ersatzrs-web ", env!("CARGO_PKG_VERSION"))
        );
        assert!(!profile.exists());
    }
}

/// `CARGO_BIN_EXE_*` is the absolute build path baked in at compile time, which
/// does not exist when CI runs the nextest archive on another runner. Nextest
/// sets `NEXTEST_BIN_EXE_*` to the remapped location at run time.
#[allow(clippy::disallowed_methods)] // Test-runner location, not host configuration.
fn server_binary() -> std::path::PathBuf {
    std::env::var_os("NEXTEST_BIN_EXE_ersatzrs-web")
        .map_or_else(|| env!("CARGO_BIN_EXE_ersatzrs-web").into(), Into::into)
}
