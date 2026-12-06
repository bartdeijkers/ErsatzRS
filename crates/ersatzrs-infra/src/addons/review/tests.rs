use std::io::Cursor;

use super::*;

struct Profile {
    _temp: tempfile::TempDir,
    db: String,
    pool: DbPool,
    root: PathBuf,
    bundles: PathBuf,
}

impl Profile {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let db = format!("sqlite:{}", temp.path().join("profile.db").display());
        let pool = crate::db::init(&db).await.unwrap();
        Self {
            root: temp.path().join("reviews"),
            bundles: temp.path().join("bundles"),
            _temp: temp,
            db,
            pool,
        }
    }

    async fn allow(&self, enabled: bool) {
        crate::addons::set_unverified_sources_enabled(&self.pool, enabled)
            .await
            .unwrap();
    }

    async fn prepare(&self, bytes: Vec<u8>) -> Result<Review, AddonError> {
        prepare_in(&self.pool, bytes, &self.root).await
    }

    async fn confirm(&self, review: &Review) -> Result<Review, AddonError> {
        confirm_in(
            &self.pool,
            &review.token,
            &AddonRuntimeContext::default(),
            &self.root,
            &self.bundles,
        )
        .await
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.pool).await.unwrap()
    }
}

fn addon_zip(extra: &[(&str, &str)]) -> Vec<u8> {
    let manifest = super::super::tests::fixture_manifest("org.example.addon.file-review");
    let raw = toml::to_string(&manifest).unwrap();
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in [
        ("addon.toml", raw.as_str()),
        ("addon.sh", "# not executed during review"),
    ]
    .into_iter()
    .chain(extra.iter().copied())
    {
        writer
            .start_file(name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(content.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn repository_zip() -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/official-addons/ErsatzRS-addons.zip"),
    )
    .unwrap()
}

fn manifest_count(bytes: &[u8]) -> usize {
    let archive = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let count = archive
        .file_names()
        .map(Result::unwrap)
        .filter(|name| name.starts_with("addons/") && name.ends_with("/addon.toml"))
        .count();
    assert!(count > 0);
    count
}

#[tokio::test]
async fn preview_reads_real_permissions_and_cancel_removes_bytes_without_installation() {
    let f = Profile::new().await;
    assert!(matches!(
        f.prepare(addon_zip(&[])).await,
        Err(AddonError::UnknownSourcesDisabled)
    ));
    f.allow(true).await;
    let review = f.prepare(addon_zip(&[])).await.unwrap();
    let AddonFileKind::Addon { manifest } = &review.package else {
        panic!("expected individual add-on")
    };
    assert_eq!(manifest.id, "org.example.addon.file-review");
    assert_eq!(
        manifest.capabilities[0].id,
        ersatzrs_addon_contract::CAPABILITY_ADDON_CHECK_V1
    );
    assert_eq!(get(&f.pool, &review.token).await.unwrap(), review);
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonInstallation""#).await,
        0
    );
    assert_eq!(
        std::fs::read_dir(f.root.join(&review.token))
            .unwrap()
            .count(),
        1
    );
    f.allow(false).await;
    assert!(matches!(
        f.confirm(&review).await,
        Err(AddonError::UnknownSourcesDisabled)
    ));
    cancel_in(&f.pool, &review.token, &f.root).await.unwrap();
    assert!(!f.root.join(&review.token).exists());
    assert!(matches!(
        get(&f.pool, &review.token).await,
        Err(AddonError::FileReviewExpired)
    ));
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonFileReview""#).await,
        0
    );
}

#[tokio::test]
async fn invalid_ambiguous_and_unsafe_files_release_their_slots_and_cannot_be_confirmed() {
    let f = Profile::new().await;
    f.allow(true).await;
    for bytes in [
        vec![1, 2],
        addon_zip(&[("repository.toml", "id='also-a-repository'")]),
        addon_zip(&[("../outside", "bad")]),
    ] {
        assert!(matches!(
            f.prepare(bytes).await,
            Err(AddonError::InvalidFileReview)
        ));
    }
    assert!(matches!(
        get(&f.pool, "../profile.db").await,
        Err(AddonError::FileReviewExpired)
    ));
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonFileReview""#).await,
        0
    );
    assert_eq!(std::fs::read_dir(&f.root).unwrap().count(), 0);
}

#[tokio::test]
async fn repository_confirmation_imports_exact_offers_once_and_keeps_upload_untrusted() {
    let mut f = Profile::new().await;
    f.allow(true).await;
    let bytes = repository_zip();
    let offers_in_archive = manifest_count(&bytes);
    let review = f.prepare(bytes).await.unwrap();
    assert!(
        matches!(&review.package, AddonFileKind::Repository { id, offers, .. }
            if id == crate::addons::official::BUNDLED_REPOSITORY_ID && *offers == offers_in_archive)
    );
    assert_eq!(f.count(r#"SELECT COUNT(*) FROM "AddonSource""#).await, 0);
    f.pool.close().await;
    f.pool = crate::db::init(&f.db).await.unwrap();
    let (a, b) = tokio::join!(f.confirm(&review), f.confirm(&review));
    assert_ne!(a.is_ok(), b.is_ok());
    let committed = a.or(b).unwrap();
    assert_eq!(committed, review);
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonSource" WHERE "Kind" = 'bundle'"#)
            .await,
        1
    );
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonSourceOffer""#).await,
        i64::try_from(offers_in_archive).unwrap()
    );
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonInstallation""#).await,
        0
    );
    assert!(!f.root.join(&review.token).exists());
    assert!(matches!(
        f.confirm(&review).await,
        Err(AddonError::FileReviewExpired)
    ));
}

#[tokio::test]
async fn changed_upload_or_repository_after_review_cannot_replace_the_reviewed_file() {
    let f = Profile::new().await;
    f.allow(true).await;
    let bytes = repository_zip();
    let offers_in_archive = manifest_count(&bytes);
    let first = f.prepare(bytes).await.unwrap();
    let stale = f.prepare(repository_zip()).await.unwrap();
    f.confirm(&first).await.unwrap();
    assert!(matches!(
        f.confirm(&stale).await,
        Err(AddonError::OfferChanged)
    ));
    let damaged = f.prepare(repository_zip()).await.unwrap();
    std::fs::write(
        f.root.join(&damaged.token).join("archive.zip"),
        addon_zip(&[]),
    )
    .unwrap();
    assert!(matches!(
        f.confirm(&damaged).await,
        Err(AddonError::InvalidFileReview)
    ));
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonSourceOffer""#).await,
        i64::try_from(offers_in_archive).unwrap()
    );
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonInstallation""#).await,
        0
    );
}

#[tokio::test]
async fn profile_quota_expiry_and_crash_cleanup_release_capacity_without_another_upload() {
    let f = Profile::new().await;
    f.allow(true).await;
    let mut reviews = vec![];
    for _ in 0..MAX_SLOTS {
        reviews.push(f.prepare(addon_zip(&[])).await.unwrap());
    }
    assert!(matches!(
        f.prepare(addon_zip(&[])).await,
        Err(AddonError::FileReviewBusy)
    ));
    let token = &reviews[0].token;
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Expires" = 0 WHERE "Token" = ?"#)
        .bind(token)
        .execute(&f.pool)
        .await
        .unwrap();
    let locked = File::open(f.root.join(token).join("archive.zip")).unwrap();
    locked.try_lock().unwrap();
    cleanup_in(&f.pool, &f.root).await.unwrap();
    assert!(f.root.join(token).exists());
    assert!(matches!(
        get(&f.pool, token).await,
        Err(AddonError::FileReviewExpired)
    ));
    drop(locked);
    cleanup_in(&f.pool, &f.root).await.unwrap();
    assert!(!f.root.join(token).exists());
    cancel_in(&f.pool, &reviews[1].token, &f.root)
        .await
        .unwrap();
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Size" = ? WHERE "Token" = ?"#)
        .bind(MAX_STAGED_BYTES)
        .bind(&reviews[2].token)
        .execute(&f.pool)
        .await
        .unwrap();
    assert!(matches!(
        f.prepare(addon_zip(&[])).await,
        Err(AddonError::FileReviewBusy)
    ));
}

#[tokio::test]
async fn publication_rechecks_the_current_trust_and_the_exact_claim_under_the_writer() {
    let f = Profile::new().await;
    f.allow(true).await;
    let review = f.prepare(addon_zip(&[])).await.unwrap();
    let publication = Publication {
        token: review.token.clone(),
        claim: Uuid::new_v4().to_string(),
    };
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Claim" = ?, "ClaimExpires" = unixepoch()+180 WHERE "Token" = ?"#)
        .bind(&publication.claim).bind(&publication.token).execute(&f.pool).await.unwrap();
    assert!(matches!(
        cancel_in(&f.pool, &review.token, &f.root).await,
        Err(AddonError::FileReviewBusy)
    ));
    f.allow(false).await;
    let (id, addon) = identity(&review.package);
    let mut tx = crate::db::begin_write(&f.pool).await.unwrap();
    assert!(matches!(
        publication.consume(&mut tx, id, addon).await,
        Err(AddonError::UnknownSourcesDisabled)
    ));
    tx.rollback().await.unwrap();
    f.allow(true).await;
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Claim" = 'recovered' WHERE "Token" = ?"#)
        .bind(&publication.token)
        .execute(&f.pool)
        .await
        .unwrap();
    let mut tx = crate::db::begin_write(&f.pool).await.unwrap();
    assert!(matches!(
        publication.consume(&mut tx, id, addon).await,
        Err(AddonError::OfferChanged)
    ));
    tx.rollback().await.unwrap();
    assert_eq!(get(&f.pool, &review.token).await.unwrap(), review);
}

fn named_repository(name: &str) -> Vec<u8> {
    let package = super::super::tests::fixture_manifest("org.example.addon.file-review");
    let manifest = toml::to_string(&package).unwrap();
    let repository = format!(
        "schema_version = 1\nid = \"org.example.repository.file-review\"\nname = \"{name}\"\n"
    );
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (path, contents) in [
        ("repository.toml", repository.as_str()),
        (
            "addons/org.example.addon.file-review/addon.toml",
            manifest.as_str(),
        ),
        (
            "addons/org.example.addon.file-review/addon.sh",
            "# package content",
        ),
    ] {
        writer
            .start_file(path, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(contents.as_bytes()).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

#[tokio::test]
async fn direct_import_during_reviewed_import_keeps_the_winning_directory_and_offers() {
    let f = Profile::new().await;
    f.allow(true).await;
    let reviewed = named_repository("Reviewed");
    let review = f.prepare(reviewed.clone()).await.unwrap();
    let publication = Publication {
        token: review.token,
        claim: Uuid::new_v4().to_string(),
    };
    // Pause confirmation after its admission. A direct upload wins the filesystem
    // and database publication before the reviewed request performs its rename.
    sqlx::query(r#"UPDATE "AddonFileReview" SET "Claim" = ?, "ClaimExpires" = unixepoch()+180 WHERE "Token" = ?"#)
        .bind(&publication.claim).bind(&publication.token).execute(&f.pool).await.unwrap();
    let winner = super::super::install_local_repository_bundle_in(
        &f.pool,
        named_repository("Direct"),
        &f.bundles,
    )
    .await
    .unwrap();
    let loser = import_bundle(&f.pool, reviewed, &f.bundles, Some(&publication)).await;
    assert!(matches!(loser, Err(AddonError::OfferChanged)));
    let (active, name): (String, String) =
        sqlx::query_as(r#"SELECT "RootPath", "Name" FROM "AddonSource" WHERE "Id" = ?"#)
            .bind(&winner.id)
            .fetch_one(&f.pool)
            .await
            .unwrap();
    let active = PathBuf::from(active);
    assert_eq!(name, "Direct");
    assert_eq!(
        SourceSnapshot::read(&active).await.unwrap().manifest.name,
        "Direct"
    );
    assert_eq!(
        f.count(r#"SELECT COUNT(*) FROM "AddonSourceOffer""#).await,
        1
    );
    let managed: Vec<_> = std::fs::read_dir(f.bundles.join(winner.id))
        .unwrap()
        .map(|e| dunce::canonicalize(e.unwrap().path()).unwrap())
        .collect();
    assert_eq!(managed, [active]);
}

#[tokio::test]
async fn stale_review_cannot_overwrite_a_recreated_bundle_with_the_same_id_path_and_revision() {
    let f = Profile::new().await;
    f.allow(true).await;
    let owner = named_repository("First owner");
    let direct =
        super::super::install_local_repository_bundle_in(&f.pool, owner.clone(), &f.bundles)
            .await
            .unwrap();
    let review = f
        .prepare(named_repository("Older pending review"))
        .await
        .unwrap();
    let read_identity = || {
        sqlx::query_as::<_,(String,i64,String)>(
        r#"SELECT "RootPath", "StateRevision", "ContentSha256" FROM "AddonSource" WHERE "Id" = ?"#)
        .bind(&direct.id).fetch_one(&f.pool)
    };
    let before = read_identity().await.unwrap();
    super::super::remove_local_repository_bundle_from(&f.pool, &direct.id, &f.bundles)
        .await
        .unwrap();
    super::super::install_local_repository_bundle_in(&f.pool, owner, &f.bundles)
        .await
        .unwrap();
    assert_eq!(read_identity().await.unwrap(), before);
    assert!(matches!(
        f.confirm(&review).await,
        Err(AddonError::OfferChanged)
    ));
    assert_eq!(
        SourceSnapshot::read(Path::new(&before.0))
            .await
            .unwrap()
            .manifest
            .name,
        "First owner"
    );
}
