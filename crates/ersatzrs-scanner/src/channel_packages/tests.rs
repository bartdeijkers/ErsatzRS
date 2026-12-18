use super::*;

const PROVIDER: &str =
    include_str!("../../../../tests/fixtures/channel-package-provider/provider.json");

#[test]
fn channel_package_fixture_manifest_is_valid() {
    serde_json::from_str::<ersatzrs_addon_contract::AddonManifest>(PROVIDER)
        .unwrap()
        .validate()
        .unwrap();
}

#[test]
fn detail_fills_gaps_without_replacing_listing_fields() {
    let mut entry = PlaylistEntry {
        title: "Nieuws".into(),
        genres: vec!["Report".into()],
        availability: Availability::Unknown,
        year: Some(2018),
        ..Default::default()
    };
    fill_missing(
        &mut entry,
        PlaylistEntryMetadata {
            year: Some(2024),
            genres: vec!["News".into()],
            tags: vec!["Evening".into()],
            plot: Some("More information".into()),
            availability: Some(Availability::Unavailable),
            ..Default::default()
        },
    );
    assert_eq!(entry.year, Some(2018));
    assert_eq!(entry.genres, ["Report"]);
    assert_eq!(entry.tags, ["Evening"]);
    assert_eq!(entry.plot.as_deref(), Some("More information"));
    assert_eq!(entry.availability, Availability::Unavailable);
}

// The offline provider process uses POSIX shell. Wire and merge tests above
// apply on every supported platform.
#[cfg(unix)]
mod process {
    use super::*;
    use ersatzrs_infra::addons::calculate_addon_content_sha256;
    use ersatzrs_time::Utc;

    const ADDON: &str = "org.ersatzrs.addon.package-fixture";

    fn item(tail: &str) -> ChannelItem {
        ChannelItem {
            id: "morning".into(),
            url: format!("https://media.example.org/{tail}"),
            title: Some("Journaal".into()),
        }
    }

    async fn fixture() -> (tempfile::TempDir, DbPool) {
        let temp = tempfile::tempdir().unwrap();
        let db = temp.path().join("profile.db");
        let pool = ersatzrs_infra::db::init(&format!("sqlite:{}", db.display()))
            .await
            .unwrap();
        let dir = temp.path().join("provider");
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("provider.sh"),
            include_bytes!("../../../../tests/fixtures/channel-package-provider/provider.sh"),
        )
        .unwrap();
        let digest = calculate_addon_content_sha256(&dir).await.unwrap();
        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"INSERT INTO "AddonInstallation"
              ("AddonId", "Version", "Enabled", "PackageSha256", "ContentSha256",
               "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt")
              VALUES (?, '1.0.0', 1, ?, ?, ?, ?, ?, ?)"#,
        )
        .bind(ADDON)
        .bind(&digest)
        .bind(&digest)
        .bind(PROVIDER)
        .bind(dir.to_string_lossy().as_ref())
        .bind(&now)
        .bind(&now)
        .execute(&pool)
        .await
        .unwrap();
        (temp, pool)
    }

    #[tokio::test]
    async fn discovery_and_enrichment_use_separate_provider_admission_and_identity() {
        let (_temp, pool) = fixture().await;
        let runtime = AddonRuntimeContext::default();
        let source = item("1");
        let mut result = resolve(&pool, &runtime, &source).await.unwrap().unwrap();
        assert_eq!(result.entry.title, "Journaal");
        assert_eq!(result.entry.id, "listing-1");
        assert_eq!(result.entry.provider_id.as_deref(), Some("source-1"));
        assert_eq!(result.entry.duration_seconds, Some(30));
        assert!(result.entry.plot.is_none());
        assert_eq!(
            enrich(&pool, &runtime, &source, &mut result).await.unwrap(),
            Err(Issue::Busy)
        );
        sqlx::query(r#"UPDATE "AddonProviderHostCooldown" SET "NextEligibleAt" = '2000-01-01' WHERE "ProviderHost" = 'media.example.org'"#)
            .execute(&pool).await.unwrap();
        enrich(&pool, &runtime, &source, &mut result)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result.entry.plot.as_deref(), Some("Details 1"));
        assert_eq!(result.entry.year, Some(2024));
        assert_eq!(result.entry.title, "Journaal");
    }

    #[tokio::test]
    async fn missing_competing_and_incapable_handlers_never_receive_the_source() {
        let (_temp, pool) = fixture().await;
        let runtime = AddonRuntimeContext::default();
        let mut source = item("1");
        source.url = "https://other.example.org/1".into();
        assert_eq!(
            resolve(&pool, &runtime, &source).await.unwrap().err(),
            Some(Issue::NoProvider)
        );
        let source = item("1");
        sqlx::query(r#"INSERT INTO "AddonInstallation"
              ("AddonId", "Version", "Enabled", "PackageSha256", "ContentSha256",
               "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt")
              SELECT 'org.ersatzrs.addon.second', "Version", "Enabled", "PackageSha256", "ContentSha256",
               replace("ManifestJson", ?, 'org.ersatzrs.addon.second'), "InstallPath" || '-other',
               "InstalledAt", "UpdatedAt" FROM "AddonInstallation" WHERE "AddonId" = ?"#)
            .bind(ADDON).bind(ADDON).execute(&pool).await.unwrap();
        assert_eq!(
            resolve(&pool, &runtime, &source).await.unwrap().err(),
            Some(Issue::Ambiguous)
        );
        sqlx::query(r#"UPDATE "AddonInstallation" SET "Enabled" = 0 WHERE "AddonId" <> ?"#)
            .bind(ADDON)
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query(r#"UPDATE "AddonInstallation" SET "ManifestJson" =
            json_remove("ManifestJson", '$.media_list_storage', '$.capabilities[4]') WHERE "AddonId" = ?"#)
            .bind(ADDON).execute(&pool).await.unwrap();
        assert_eq!(
            resolve(&pool, &runtime, &source).await.unwrap().err(),
            Some(Issue::Unsupported)
        );
        let calls: i64 = sqlx::query_scalar(r#"SELECT COUNT(*) FROM "AddonProviderHostCooldown""#)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(calls, 0);
    }

    #[tokio::test]
    async fn multiple_programmes_for_one_source_are_never_guessed() {
        let (_temp, pool) = fixture().await;
        let runtime = AddonRuntimeContext::default();
        assert_eq!(
            resolve(&pool, &runtime, &item("multiple"))
                .await
                .unwrap()
                .err(),
            Some(Issue::NotSingle)
        );
    }
}
