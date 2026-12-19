//! Version inspection must exit before profile selection, locking or migration.

#[test]
fn version_cli_leaves_the_profile_untouched() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("unopened");
    #[expect(
        clippy::disallowed_methods,
        reason = "Nextest supplies the relocated test executable independently of app configuration"
    )]
    let binary = std::env::var_os("NEXTEST_BIN_EXE_ersatzrs-web")
        .unwrap_or_else(|| env!("CARGO_BIN_EXE_ersatzrs-web").into());
    for flag in ["--version", "-V"] {
        let output = std::process::Command::new(&binary)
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
