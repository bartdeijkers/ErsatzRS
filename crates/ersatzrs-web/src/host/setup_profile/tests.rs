use super::*;

fn host(bin: &Path) -> Host {
    Host {
        bin: bin.to_owned(),
        root: bin.join("profile"),
        location: "profile".to_owned(),
        existing: false,
        selection: None,
    }
}

#[test]
fn relative_profile_moves_with_its_program_and_rejects_ambiguous_paths() {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("first");
    let second = dir.path().join("second");
    for bin in [&first, &second] {
        assert_eq!(resolve(bin, "my profile").unwrap(), bin.join("my profile"));
        assert_eq!(
            resolve(bin, first.join("fixed").to_str().unwrap()).unwrap(),
            first.join("fixed")
        );
        for invalid in [
            "",
            ".",
            "site/profiles",
            "../other",
            "x/../y",
            "//share/path",
            r"\\share\path",
            "db?mode=ro",
            "x%2fy",
            "a\nb",
        ] {
            assert!(resolve(bin, invalid).is_err(), "{invalid:?}");
        }
    }
    let current = host(&first);
    assert!(current.target("profile/addons").is_err());
    assert_eq!(current.target("").unwrap(), current.root);
}

#[tokio::test]
async fn existing_profile_identity_survives_reuse_and_replacement_retains_a_recoverable_copy() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let guard = Guard::acquire(&host.root).unwrap();
    let db = host.root.join(DEFAULT_SQLITE_FILE_NAME);
    let pool = ersatzrs_infra::db::init(&format!("sqlite:{}", db.display()))
        .await
        .unwrap();
    let id = Uuid::new_v4().to_string();
    sqlx::query(r#"INSERT INTO "ConfigElement" ("Key", "Value") VALUES ('hdhr.uuid', ?)"#)
        .bind(&id)
        .execute(&pool)
        .await
        .unwrap();
    pool.close().await;
    fs::create_dir(host.root.join("addons")).unwrap();
    fs::write(host.root.join("addons/example"), b"keep").unwrap();
    let mut selection = Selection {
        location: host.location.clone(),
        mode: ProfileMode::Create,
        expected: None,
        language: "nl".into(),
    };
    let pending = host.bin.join(PENDING);
    fs::write(&pending, serde_json::to_vec(&selection).unwrap()).unwrap();
    assert!(activate_selection(&host, &selection, &guard).await.is_err());
    selection.mode = ProfileMode::Replace;
    selection.expected = Some(Uuid::new_v4().to_string());
    fs::write(&pending, serde_json::to_vec(&selection).unwrap()).unwrap();
    assert!(activate_selection(&host, &selection, &guard).await.is_err());
    selection.mode = ProfileMode::Use;
    selection.expected = Some(id.clone());
    fs::write(&pending, serde_json::to_vec(&selection).unwrap()).unwrap();
    activate_selection(&host, &selection, &guard).await.unwrap();
    assert_eq!(profile::identity(&host.root).await.unwrap().to_string(), id);
    selection.mode = ProfileMode::Replace;
    fs::write(&pending, serde_json::to_vec(&selection).unwrap()).unwrap();
    activate_selection(&host, &selection, &guard).await.unwrap();
    assert!(!db.exists());
    assert!(!pending.exists());
    assert!(host.root.join(LOCK_FILE_NAME).is_file());
    assert!(Guard::acquire(&host.root).is_err());
    let backup = fs::read_dir(&host.root)
        .unwrap()
        .flatten()
        .find(|e| e.file_name().to_string_lossy().starts_with("previous-"))
        .unwrap()
        .path();
    assert_eq!(profile::identity(&backup).await.unwrap().to_string(), id);
    assert_eq!(fs::read(backup.join("addons/example")).unwrap(), b"keep");
    assert_eq!(
        read_selection(&host.bin.join(ACTIVE))
            .unwrap()
            .unwrap()
            .location,
        "profile"
    );
}

#[test]
fn unclean_shutdown_or_unrelated_content_blocks_a_fresh_start() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path();
    let _guard = Guard::acquire(profile).unwrap();
    assert!(empty(profile).unwrap());
    fs::write(profile.join(DEFAULT_SQLITE_FILE_NAME), b"keep").unwrap();
    fs::write(
        profile.join(format!("{DEFAULT_SQLITE_FILE_NAME}-wal")),
        b"pending",
    )
    .unwrap();
    assert!(!empty(profile).unwrap());
    assert!(archive(profile, false).is_err());
    assert_eq!(
        fs::read(profile.join(DEFAULT_SQLITE_FILE_NAME)).unwrap(),
        b"keep"
    );
}

#[cfg(unix)] // Exercise symlink substitution without requiring Windows developer mode.
#[test]
fn directory_alias_cannot_redirect_a_confirmed_location() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("media");
    fs::create_dir(&path).unwrap();
    std::os::unix::fs::symlink(path, dir.path().join("alias")).unwrap();
    assert!(resolve(dir.path(), "alias/new").is_err());
}

#[tokio::test]
async fn pending_selection_cannot_be_overwritten_or_substituted_before_activation() {
    let dir = tempfile::tempdir().unwrap();
    let host = host(dir.path());
    let guard = Guard::acquire(&host.root).unwrap();
    let mut selection = Selection {
        location: host.location.clone(),
        mode: ProfileMode::Create,
        expected: None,
        language: "nl".into(),
    };
    stage(&host.bin, &selection).unwrap();
    selection.location = "another".into();
    assert!(stage(&host.bin, &selection).is_err());
    assert!(activate_selection(&host, &selection, &guard).await.is_err());
    assert!(!host.bin.join(ACTIVE).exists());
    let pending = host.bin.join(PENDING);
    assert_eq!(
        read_selection(&pending).unwrap().unwrap().location,
        host.location
    );
    fs::write(&pending, b"{").unwrap();
    assert!(activate_selection(&host, &selection, &guard).await.is_err());
    assert!(!host.bin.join(ACTIVE).exists());
}

#[cfg(unix)] // POSIX directory modes are not portable to Windows ACLs.
#[test]
fn read_only_program_folder_leaves_no_pending_selection() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path();
    let original = fs::metadata(bin).unwrap().permissions();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o555)).unwrap();
    // Privileged CI hosts can write despite the mode bits.
    if tempfile::NamedTempFile::new_in(bin).is_err() {
        let selection = Selection {
            location: "profile".into(),
            mode: ProfileMode::Create,
            expected: None,
            language: "nl".into(),
        };
        assert!(stage(bin, &selection).is_err());
        assert!(!bin.join(PENDING).exists());
    }
    fs::set_permissions(bin, original).unwrap();
}
