use std::sync::{atomic::AtomicUsize, Condvar, Mutex};

use super::*;

fn request_bytes() -> Vec<u8> {
    br#"{"schema_version":1,"generation":"fixture","locale":"nl-NL","timezone":"Europe/Amsterdam","captured_at":"2026-10-25T00:30:00Z","window":{"start":"2026-10-24T22:00:00Z","finish":"2026-10-27T23:00:00Z"},"channels":[]}"#.to_vec()
}

#[cfg(unix)]
fn request_for_contract(contract: TeletextPageContract) -> Vec<u8> {
    let mut request = TeletextPagesRequest::from_json(&request_bytes()).unwrap();
    request.schema_version = contract.schema_version();
    serde_json::to_vec(&request).unwrap()
}

struct Blocker {
    stage: &'static str,
    occurrence: usize,
    count: AtomicUsize,
    entered: AtomicBool,
    finished: AtomicBool,
    ready: tokio::sync::Notify,
    released: Mutex<bool>,
    wake: Condvar,
    stages: Mutex<Vec<&'static str>>,
}

impl Blocker {
    fn new(stage: &'static str, occurrence: usize) -> Arc<Self> {
        Arc::new(Self {
            stage,
            occurrence,
            count: AtomicUsize::new(0),
            entered: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            ready: tokio::sync::Notify::new(),
            released: Mutex::new(false),
            wake: Condvar::new(),
            stages: Mutex::new(Vec::new()),
        })
    }

    fn hook(self: &Arc<Self>) -> Arc<dyn Fn(&'static str) + Send + Sync> {
        let blocker = Arc::clone(self);
        Arc::new(move |stage| {
            blocker.stages.lock().unwrap().push(stage);
            if stage == blocker.stage
                && blocker.count.fetch_add(1, Ordering::AcqRel) + 1 == blocker.occurrence
            {
                blocker.entered.store(true, Ordering::Release);
                blocker.ready.notify_one();
                let mut released = blocker.released.lock().unwrap();
                while !*released {
                    released = blocker.wake.wait(released).unwrap();
                }
                blocker.finished.store(true, Ordering::Release);
            }
        })
    }

    #[cfg(unix)]
    async fn wait_entered(&self) {
        tokio::time::timeout(Duration::from_secs(3), async {
            while !self.entered.load(Ordering::Acquire) {
                self.ready.notified().await;
            }
        })
        .await
        .expect("filesystem job entered its controlled native-call stand-in");
    }

    fn release(&self) {
        *self.released.lock().unwrap() = true;
        self.wake.notify_all();
    }
}

// Always release a deliberately blocked job if an assertion fails, so the
// Tokio runtime can settle its blocking pool instead of hanging test teardown.
struct ReleaseOnDrop(Arc<Blocker>);
impl Drop for ReleaseOnDrop {
    fn drop(&mut self) {
        self.0.release();
    }
}

#[cfg(unix)]
async fn wait_true(flag: &AtomicBool) {
    tokio::time::timeout(Duration::from_secs(3), async {
        while !flag.load(Ordering::Acquire) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("owned worker settled");
}

#[test]
fn fence_and_static_error_mapping_preserve_cleanup_uncertainty() {
    let fence = ResolutionFence::new(Instant::now() + Duration::from_secs(30));
    assert!(fence.check().is_ok());
    fence.stop();
    assert!(fence.check().is_err());
    assert!(ResolutionFence::new(Instant::now()).check().is_err());
    assert_eq!(
        admission_error(&AddonError::ToolCleanupRequired),
        TeletextInvocationError::CleanupUnconfirmed
    );
    assert_eq!(
        command_error(TeletextCommandError::CleanupUnconfirmed),
        TeletextInvocationError::CleanupUnconfirmed
    );
    let error = admission_error(&AddonError::Validation("private package path".to_owned()));
    assert_eq!(error, TeletextInvocationError::AdmissionRejected);
    assert!(!error.to_string().contains("private package path"));
}

#[test]
fn only_genuine_resolution_cleanup_uncertainty_quarantines_capacity() {
    use ersatzrs_core::locking::{EntityLocker, TeletextWorkGuard};

    for (error, uncertain) in [
        (AddonError::ToolCleanupRequired, true),
        (AddonError::TerminationUnconfirmed, true),
        (
            AddonError::Process("package resolution stopped".to_owned()),
            false,
        ),
        (
            AddonError::Validation("ordinary admission rejection".to_owned()),
            false,
        ),
    ] {
        let locker = EntityLocker::new();
        let guard = TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        let hold = guard.hold_work();
        let result = Err(error);
        assert_eq!(retain_resolution_cleanup(Some(&hold), &result), uncertain);
        assert_eq!(retain_resolution_cleanup(Some(&hold), &result), uncertain);
        drop(guard);
        drop(hold);
        assert_eq!(locker.active_teletext_work(), usize::from(uncertain));
        assert_eq!(
            TeletextWorkGuard::try_acquire(&locker, 1).is_none(),
            uncertain
        );
    }
}

#[tokio::test]
async fn request_preflight_precedes_even_an_unavailable_database_or_filesystem() {
    let pool = DbPool::connect_lazy("sqlite::memory:").unwrap();
    let blocker = Blocker::new("canonicalize", 1);
    let _release = ReleaseOnDrop(Arc::clone(&blocker));
    for input in [
        b"{}".to_vec(),
        vec![0xff],
        vec![b' '; MAX_TELETEXT_PAGES_INPUT_BYTES + 1],
    ] {
        let mut fence = ResolutionFence::new(Instant::now() + Duration::from_secs(30));
        fence.hook = Some(blocker.hook());
        let invocation = Invocation {
            draft: None,
            pool: pool.clone(),
            addon_id: "org.example.teletext-fixture".to_owned(),
            runtime: AddonRuntimeContext::default(),
            input,
            cancellation: None,
            selection: None,
            effective_selection: None,
            effective_host_membership: EffectiveHostMembership::Current,
            hold: None,
        };
        assert_eq!(
            invoke_with_fence(invocation, fence, Duration::from_secs(1)).await,
            Err(TeletextInvocationError::InvalidRequest)
        );
    }
    assert!(!blocker.entered.load(Ordering::Acquire));
    assert!(blocker.stages.lock().unwrap().is_empty());
}

// Installed synthetic shell fixtures intentionally run on Unix only. The
// production resolver/owner has Windows counterparts; native Windows package
// and JobObject acceptance is a separate gate, not inferred from these fixtures.
#[cfg(unix)]
mod unix {
    use std::{collections::BTreeMap, path::PathBuf};

    use ersatzrs_addon_contract::{
        AddonCapability, AddonDependency, AddonEntrypoint, AddonEntrypointKind, AddonManifest,
        AddonPermissions, AddonSettingDefinition, AddonSettingKind, ADDON_MANIFEST_VERSION,
    };
    use ersatzrs_core::repositories::{
        ChannelRepository as _, ChannelTeletextBindingSave, FfmpegProfileRepository as _,
        TeletextProfileSave,
    };
    use ersatzrs_domain::{Channel, FFmpegProfile, TeletextProfileSetting, TeletextProfileValue};
    use semver::{Version, VersionReq};

    use super::*;

    struct Fixture {
        temp: tempfile::TempDir,
        pool: DbPool,
        package: PathBuf,
        marker: PathBuf,
        manifest: AddonManifest,
    }

    impl Fixture {
        async fn new(script: &str) -> Self {
            Self::with_contracts(script, &["teletext.pages.v1"]).await
        }

        async fn with_contracts(script: &str, contracts: &[&str]) -> Self {
            let temp = tempfile::tempdir().unwrap();
            let pool = crate::db::init(&format!(
                "sqlite:{}",
                temp.path().join("fixture.db").display()
            ))
            .await
            .unwrap();
            let package = temp.path().join("package");
            std::fs::create_dir(&package).unwrap();
            let manifest = AddonManifest {
                manifest_version: ADDON_MANIFEST_VERSION,
                id: "org.example.teletext-fixture".to_owned(),
                version: Version::new(1, 0, 0),
                name: BTreeMap::from([("en-US".to_owned(), "Engine fixture".to_owned())]),
                summary: BTreeMap::from([(
                    "en-US".to_owned(),
                    "Synthetic teletext fixture".to_owned(),
                )]),
                icon: None,
                license: "GPL-3.0-or-later".to_owned(),
                source_url: "https://example.test/source".to_owned(),
                host_version: VersionReq::STAR,
                capabilities: std::iter::once("addon.check.v1")
                    .chain(contracts.iter().copied())
                    .map(|id| AddonCapability {
                        id: id.to_owned(),
                        options: Vec::new(),
                    })
                    .collect(),
                dependencies: Vec::new(),
                entrypoints: BTreeMap::from([(
                    "any".to_owned(),
                    AddonEntrypoint {
                        path: "addon.sh".to_owned(),
                        kind: AddonEntrypointKind::PosixShell,
                    },
                )]),
                permissions: AddonPermissions::default(),
                settings: Vec::new(),
                media_list_storage: None,
                jukebox_graphics: std::collections::BTreeMap::new(),
                jukebox_request_themes: std::collections::BTreeMap::new(),
                default_source_hosts: Vec::new(),
                panels: Vec::new(),
            };
            manifest.validate().unwrap();
            std::fs::write(
                package.join("addon.toml"),
                toml::to_string(&manifest).unwrap(),
            )
            .unwrap();
            let capability = if contracts.contains(&"teletext.pages.v2") {
                "teletext.pages.v2"
            } else {
                "teletext.pages.v1"
            };
            std::fs::write(package.join("addon.sh"), format!("test \"$1\" = pages || exit 9\ntest \"$ERSATZRS_ADDON_CAPABILITY\" = {capability} || exit 8\nprintf started > ../started\n{script}\n")).unwrap();
            let digest = super::super::super::calculate_addon_content_sha256(&package)
                .await
                .unwrap();
            sqlx::query(r#"INSERT INTO "AddonInstallation" ("AddonId", "Version", "Enabled", "PackageSha256", "ContentSha256", "ManifestJson", "InstallPath", "InstalledAt", "UpdatedAt", "StateRevision") VALUES (?, '1.0.0', 1, 'fixture-package', ?, ?, ?, 'now', 'now', 'fixture-revision')"#)
                .bind(&manifest.id).bind(digest).bind(serde_json::to_string(&manifest).unwrap()).bind(package.to_string_lossy().into_owned()).execute(&pool).await.unwrap();
            let marker = temp.path().join("started");
            Self {
                temp,
                pool,
                package,
                marker,
                manifest,
            }
        }

        fn invocation(&self, cancellation: Option<oneshot::Receiver<()>>) -> Invocation {
            Invocation {
                draft: None,
                pool: self.pool.clone(),
                addon_id: self.manifest.id.clone(),
                runtime: AddonRuntimeContext::default(),
                input: request_bytes(),
                cancellation,
                selection: None,
                effective_selection: None,
                effective_host_membership: EffectiveHostMembership::Current,
                hold: None,
            }
        }

        async fn store_manifest(&self, manifest: &AddonManifest) {
            sqlx::query(r#"UPDATE "AddonInstallation" SET "ManifestJson" = ? WHERE "AddonId" = ?"#)
                .bind(serde_json::to_string(manifest).unwrap())
                .bind(&manifest.id)
                .execute(&self.pool)
                .await
                .unwrap();
        }
    }

    impl Fixture {
        async fn configure_profile_settings(
            &self,
            with_tools: bool,
        ) -> [Vec<TeletextProfileSetting>; 2] {
            let mut manifest = self.manifest.clone();
            manifest.settings = vec![setting(AddonSettingKind::String, Some("global".to_owned()))];
            let mut inherited = setting(AddonSettingKind::String, Some("inherited".to_owned()));
            inherited.key = "OTHER".to_owned();
            inherited.required = false;
            manifest.settings.push(inherited);
            let mut settings = [
                vec![profile_literal("VALUE", "left")],
                vec![profile_literal("VALUE", "right")],
            ];
            if with_tools {
                let mut definition = setting(AddonSettingKind::Executable, None);
                definition.key = "TOOL".to_owned();
                manifest.settings.push(definition);
                for (index, settings) in settings.iter_mut().enumerate() {
                    let path = self.temp.path().join(format!("tool-{index}"));
                    std::fs::write(&path, b"synthetic tool").unwrap();
                    settings.push(profile_literal("TOOL", &path.to_string_lossy()));
                }
            }
            std::fs::write(
                self.package.join("addon.toml"),
                toml::to_string(&manifest).unwrap(),
            )
            .unwrap();
            self.store_manifest(&manifest).await;
            let digest = super::super::super::calculate_addon_content_sha256(&self.package)
                .await
                .unwrap();
            sqlx::query(
                r#"UPDATE "AddonInstallation" SET "ContentSha256" = ? WHERE "AddonId" = ?"#,
            )
            .bind(digest)
            .bind(&manifest.id)
            .execute(&self.pool)
            .await
            .unwrap();
            settings
        }

        async fn profile_selections(&self, with_tools: bool) -> [TeletextSelectionSnapshot; 2] {
            let settings = self.configure_profile_settings(with_tools).await;
            sqlx::query(r#"INSERT INTO "Resolution" ("Id", "Name", "Width", "Height") VALUES (1, 'fixture', 1920, 1080)"#).execute(&self.pool).await.unwrap();
            let repos = crate::repositories::make_repositories(self.pool.clone());
            repos
                .ffmpeg_profile
                .upsert(&FFmpegProfile {
                    id: 1,
                    name: "Fixture".to_owned(),
                    resolution_id: 1,
                    ..FFmpegProfile::default()
                })
                .await
                .unwrap();
            let repo = crate::repositories::SqliteTeletextProfileRepository(self.pool.clone());
            let installation = repo
                .installation_snapshot(&self.manifest.id)
                .await
                .unwrap()
                .snapshot
                .unwrap();
            let mut selections = Vec::new();
            for (index, settings) in settings.into_iter().enumerate() {
                let channel_id = i64::try_from(index + 1).unwrap();
                repos
                    .channel
                    .upsert(&Channel {
                        id: channel_id,
                        unique_id: uuid::Uuid::new_v4(),
                        number: channel_id.to_string(),
                        name: format!("Channel {channel_id}"),
                        ffmpeg_profile_id: 1,
                        ..Channel::default()
                    })
                    .await
                    .unwrap();
                let profile = saved(
                    repo.save_profile(&TeletextProfileSave {
                        addon_id: self.manifest.id.clone(),
                        name: format!("Profile {channel_id}"),
                        settings,
                        expected_installation: installation.clone(),
                        existing: None,
                    })
                    .await
                    .unwrap(),
                )
                .profile;
                let binding = saved(
                    repo.save_binding(&ChannelTeletextBindingSave {
                        channel_id,
                        addon_id: self.manifest.id.clone(),
                        profile_id: profile.id,
                        enabled: true,
                        expected_installation: installation.clone(),
                        expected_profile_revision: profile.revision,
                        expected_binding_revision: None,
                    })
                    .await
                    .unwrap(),
                );
                selections.push(saved(
                    repo.invocation_snapshot(channel_id, &self.manifest.id, binding.revision)
                        .await
                        .unwrap(),
                ));
            }
            selections.try_into().unwrap()
        }
    }

    fn profile_literal(key: &str, value: &str) -> TeletextProfileSetting {
        TeletextProfileSetting {
            key: key.to_owned(),
            value: TeletextProfileValue::Literal(value.to_owned()),
        }
    }

    fn saved<T: std::fmt::Debug>(mutation: TeletextProfileMutation<T>) -> T {
        match mutation {
            TeletextProfileMutation::Saved(value) => value,
            TeletextProfileMutation::Rejected(reason) => panic!("unexpected rejection {reason:?}"),
        }
    }

    fn setting(kind: AddonSettingKind, default: Option<String>) -> AddonSettingDefinition {
        AddonSettingDefinition {
            key: "VALUE".to_owned(),
            label: BTreeMap::from([("en-US".to_owned(), "Fixture value".to_owned())]),
            kind,
            required: true,
            default,
            options: Vec::new(),
            suggested_reference: None,
        }
    }

    fn fenced(blocker: &Arc<Blocker>, deadline: Instant) -> ResolutionFence {
        let mut fence = ResolutionFence::new(deadline);
        fence.hook = Some(blocker.hook());
        fence
    }

    // Exact private-v1 interval framing is fixture-only. Production timeline
    // publication and codec correctness have separate repository/Lua coverage.
    fn effective_candidate_json(
        candidate: &ersatzrs_domain::TeletextProfileCandidateSnapshot,
    ) -> String {
        let token = &candidate.installation;
        let settings = candidate
            .effective_settings
            .iter()
            .map(|setting| {
                let TeletextProfileValue::Literal(value) = &setting.value else {
                    panic!("literal fixture")
                };
                serde_json::json!({"key":setting.key,"kind":0,"value":value})
            })
            .collect::<Vec<_>>();
        serde_json::json!({"version":1,"channel":candidate.channel_id,"addon":candidate.addon_id,
            "profile":candidate.profile_id,"revision":candidate.profile_revision,
            "contract":candidate.contract.schema_version(),"settings":settings,
            "installation":{"addon":token.addon_id,"revision":token.state_revision,
                "version":token.version,"package":token.package_sha256,
                "content":token.content_sha256,"manifest":token.manifest_sha256}})
        .to_string()
    }

    async fn install_effective_interval(
        fixture: &Fixture,
        channel_id: i64,
        candidate: Option<&ersatzrs_domain::TeletextProfileCandidateSnapshot>,
    ) {
        sqlx::query(r#"INSERT INTO "Playout" ("Id", "ChannelId", "ScheduleKind", "Seed") VALUES (?, ?, 30, 1)"#)
            .bind(channel_id).bind(channel_id).execute(&fixture.pool).await.unwrap();
        let now = ersatzrs_time::Utc::now();
        sqlx::query(r#"INSERT INTO "PlayoutTeletextInterval" ("PlayoutId", "AddonId", "Start", "Finish", "State", "CandidateSnapshot") VALUES (?, ?, ?, ?, ?, ?)"#)
            .bind(channel_id).bind(&fixture.manifest.id)
            .bind(crate::repositories::common::encode_datetime(now - ersatzrs_time::Duration::minutes(1)))
            .bind(crate::repositories::common::encode_datetime(now + ersatzrs_time::Duration::minutes(10)))
            .bind(i32::from(candidate.is_some())).bind(candidate.map(effective_candidate_json))
            .execute(&fixture.pool).await.unwrap();
    }

    async fn effective_snapshot(
        fixture: &Fixture,
        channel: i64,
    ) -> Arc<TeletextEffectiveChannelSelectionSnapshot> {
        Arc::new(saved(
            crate::repositories::SqliteTeletextProfileRepository(fixture.pool.clone())
                .effective_channel_snapshot(channel, ersatzrs_time::Utc::now())
                .await
                .unwrap(),
        ))
    }

    async fn invoke_effective_fixture(
        fixture: &Fixture,
        selection: Arc<TeletextEffectiveChannelSelectionSnapshot>,
    ) -> Result<TeletextEffectiveProfileInvocationReceipt, TeletextInvocationError> {
        let binding = effective_binding(&selection, &fixture.manifest.id).unwrap();
        let contract = binding_contract(binding).unwrap();
        let locker = ersatzrs_core::locking::EntityLocker::new();
        let guard = ersatzrs_core::locking::TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        invoke_effective_profile_with_deadline_and_hold(
            fixture.pool.clone(),
            selection,
            fixture.manifest.id.clone(),
            AddonRuntimeContext::default(),
            request_for_contract(contract),
            std::time::Instant::now() + Duration::from_secs(10),
            guard.hold_work(),
        )
        .await
    }

    async fn link_effective_host(fixture: &Fixture) {
        let element: i64 = sqlx::query_scalar(r#"INSERT INTO "TeletextElement"
            ("Name","SourceFormat","SourceFileName","Document","PageNumber","SubpageCount","CycleSeconds","Bindings","Revision","UpdatedAt")
            VALUES ('Scoped host fixture',1,'fixture.tti',X'41',336,1,10,'[]',1,'2026-11-15T00:00:00Z') RETURNING "Id""#)
            .fetch_one(&fixture.pool).await.unwrap();
        sqlx::query(r#"INSERT INTO "ChannelTeletextElement" ("ChannelId","TeletextElementId","IsEnabled") VALUES (1,?,1)"#)
            .bind(element).execute(&fixture.pool).await.unwrap();
    }

    async fn scripted_fixture() -> Fixture {
        let fixture = Fixture::with_contracts(
            "cat >/dev/null; printf '%s' \"$ERSATZRS_ADDON_SETTING_VALUE\"",
            &["teletext.pages.v2"],
        )
        .await;
        let [_, other] = fixture.profile_selections(false).await;
        let repo = crate::repositories::SqliteTeletextProfileRepository(fixture.pool.clone());
        let candidate = saved(
            repo.candidate_snapshot(1, &fixture.manifest.id, other.profile_id)
                .await
                .unwrap(),
        );
        install_effective_interval(&fixture, 1, Some(&candidate)).await;
        fixture
    }

    #[tokio::test]
    async fn published_effective_invocation_retains_host_membership_without_relaxing_fresh_check() {
        for published_host in [false, true] {
            let fixture = scripted_fixture().await;
            if published_host {
                link_effective_host(&fixture).await;
            }
            let original = effective_snapshot(&fixture, 1).await;
            if published_host {
                sqlx::query(r#"DELETE FROM "ChannelTeletextElement" WHERE "ChannelId"=1"#)
                    .execute(&fixture.pool)
                    .await
                    .unwrap();
            } else {
                link_effective_host(&fixture).await;
            }
            assert!(matches!(
                invoke_effective_fixture(&fixture, Arc::clone(&original)).await,
                Err(TeletextInvocationError::AdmissionRejected)
            ));
            assert!(!fixture.marker.exists());
            let locker = ersatzrs_core::locking::EntityLocker::new();
            let guard = ersatzrs_core::locking::TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
            let receipt = invoke_published_effective_profile_with_deadline_and_hold(
                fixture.pool.clone(),
                Arc::clone(&original),
                fixture.manifest.id.clone(),
                AddonRuntimeContext::default(),
                request_for_contract(TeletextPageContract::V2),
                std::time::Instant::now() + Duration::from_secs(10),
                guard.hold_work(),
            )
            .await
            .unwrap();
            assert_eq!(receipt.stdout, b"right");
            assert!(Arc::ptr_eq(&receipt.selection, &original));
            assert!(fixture.marker.exists());
            assert_eq!(receipt.generation, "fixture");
            assert!(guard.is_settled());
        }
    }

    #[tokio::test]
    async fn published_effective_prelaunch_allows_only_host_link_edits() {
        for change in ["add-host", "delete-host", "profile", "owner", "boundary"] {
            let fixture = scripted_fixture().await;
            if change == "delete-host" {
                link_effective_host(&fixture).await;
            }
            let original = effective_snapshot(&fixture, 1).await;
            let blocker = Blocker::new("canonicalize", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let mut invocation = fixture.invocation(None);
            invocation.input = request_for_contract(TeletextPageContract::V2);
            invocation.effective_selection = Some(original);
            invocation.effective_host_membership = EffectiveHostMembership::Published;
            let mut fence = ResolutionFence::new(Instant::now() + Duration::from_secs(5));
            fence.hook = Some(blocker.hook());
            let task = tokio::spawn(invoke_with_fence(invocation, fence, Duration::from_secs(1)));
            blocker.wait_entered().await;
            match change {
                "add-host" => link_effective_host(&fixture).await,
                "delete-host" => {
                    sqlx::query(r#"DELETE FROM "ChannelTeletextElement" WHERE "ChannelId"=1"#)
                        .execute(&fixture.pool)
                        .await
                        .unwrap();
                }
                "profile" => {
                    sqlx::query(r#"UPDATE "TeletextProfileSetting" SET "Value"='changed' WHERE "Key"='VALUE'"#)
                        .execute(&fixture.pool).await.unwrap();
                }
                "owner" => {
                    sqlx::query(r#"DELETE FROM "PlayoutTeletextInterval" WHERE "PlayoutId"=1"#)
                        .execute(&fixture.pool)
                        .await
                        .unwrap();
                }
                "boundary" => {
                    sqlx::query(
                        r#"UPDATE "PlayoutTeletextInterval" SET "Finish"=? WHERE "PlayoutId"=1"#,
                    )
                    .bind(crate::repositories::common::encode_datetime(
                        ersatzrs_time::Utc::now() + ersatzrs_time::Duration::minutes(1),
                    ))
                    .execute(&fixture.pool)
                    .await
                    .unwrap();
                }
                _ => unreachable!(),
            }
            blocker.release();
            let result = task.await.unwrap();
            if change.ends_with("host") {
                assert_eq!(result.unwrap().stdout, b"right");
                assert!(fixture.marker.exists());
            } else {
                assert_eq!(
                    result,
                    Err(TeletextInvocationError::AdmissionRejected),
                    "{change}"
                );
                assert!(!fixture.marker.exists());
            }
        }
    }

    #[tokio::test]
    async fn effective_scripted_on_invokes_nonbase_profiles_with_exact_whole_channel_receipts() {
        let fixture = Fixture::with_contracts(
            "cat >/dev/null; printf '%s:%s' \"$ERSATZRS_ADDON_SETTING_VALUE\" \"$ERSATZRS_ADDON_SETTING_OTHER\"",
            &["teletext.pages.v2"],
        )
        .await;
        let bases = fixture.profile_selections(false).await;
        let repo = crate::repositories::SqliteTeletextProfileRepository(fixture.pool.clone());
        for (index, base) in bases.iter().enumerate() {
            let candidate = saved(
                repo.candidate_snapshot(
                    base.channel_id,
                    &base.addon_id,
                    bases[1 - index].profile_id,
                )
                .await
                .unwrap(),
            );
            install_effective_interval(&fixture, base.channel_id, Some(&candidate)).await;
            sqlx::query(r#"UPDATE "ChannelTeletextBinding" SET "Enabled" = 0, "Revision" = "Revision" + 1 WHERE "ChannelId" = ?"#)
                .bind(base.channel_id).execute(&fixture.pool).await.unwrap();
        }
        for (channel, expected) in [
            (1, b"right:inherited".as_slice()),
            (2, b"left:inherited".as_slice()),
        ] {
            let selection = effective_snapshot(&fixture, channel).await;
            let receipt = invoke_effective_fixture(&fixture, Arc::clone(&selection))
                .await
                .unwrap();
            assert_eq!(receipt.stdout, expected);
            assert!(Arc::ptr_eq(&receipt.selection, &selection));
            assert_eq!(receipt.addon_id, fixture.manifest.id);
            assert_eq!(receipt.generation, "fixture");
            let TeletextEffectiveBindingSnapshot::Scripted(published) =
                &receipt.selection.bindings[0]
            else {
                panic!("base substituted")
            };
            assert_eq!(published.playout_id, channel);
            assert_eq!(published.interval.state.channel_id(), channel);
            let debug = format!("{receipt:?}");
            assert!(!debug.contains("right:inherited"));
            assert!(!debug.contains(&fixture.manifest.id));
            std::fs::remove_file(&fixture.marker).unwrap();
        }
        // Changes to the shadowed operator binding do not invalidate active On.
        let before = effective_snapshot(&fixture, 1).await;
        sqlx::query(r#"UPDATE "ChannelTeletextBinding" SET "ProfileId" = ?, "Enabled" = 1, "Revision" = "Revision" + 1 WHERE "ChannelId" = 1"#)
            .bind(bases[0].profile_id).execute(&fixture.pool).await.unwrap();
        invoke_effective_fixture(&fixture, before).await.unwrap();
    }

    #[tokio::test]
    async fn effective_off_unknown_and_forged_scope_reject_before_native_resolution() {
        let fixture = Fixture::new("exec cat").await;
        let _ = fixture.profile_selections(false).await;
        install_effective_interval(&fixture, 1, None).await;
        let selection = effective_snapshot(&fixture, 1).await;
        let enabled = effective_snapshot(&fixture, 2).await;
        let blocker = Blocker::new("canonicalize", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        for mode in 0..4 {
            let mut captured = if mode == 0 {
                (*selection).clone()
            } else {
                (*enabled).clone()
            };
            let mut invocation = fixture.invocation(None);
            if mode == 1 {
                invocation.addon_id = "org.example.unknown".to_owned();
            }
            if mode == 2 {
                captured.channel_id = 1;
            }
            if mode == 3 {
                captured.bindings.extend(enabled.bindings.clone());
            }
            invocation.effective_selection = Some(Arc::new(captured));
            let mut fence = ResolutionFence::new(Instant::now() + Duration::from_secs(3));
            fence.hook = Some(blocker.hook());
            assert_eq!(
                invoke_with_fence(invocation, fence, Duration::from_millis(10)).await,
                Err(TeletextInvocationError::AdmissionRejected)
            );
        }
        assert!(blocker.stages.lock().unwrap().is_empty());
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn effective_prelaunch_rechecks_future_boundary_and_captured_profile_without_spawn() {
        for change in ["profile", "boundary", "whole-member"] {
            let fixture = Fixture::new("exec cat").await;
            let [base, _] = fixture.profile_selections(false).await;
            let repo = crate::repositories::SqliteTeletextProfileRepository(fixture.pool.clone());
            let candidate = saved(
                repo.candidate_snapshot(1, &fixture.manifest.id, base.profile_id)
                    .await
                    .unwrap(),
            );
            if change != "boundary" {
                install_effective_interval(&fixture, 1, Some(&candidate)).await;
            }
            if change == "whole-member" {
                install_off_member(&fixture).await;
            }
            let selection = effective_snapshot(&fixture, 1).await;
            let blocker = Blocker::new("canonicalize", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let mut invocation = fixture.invocation(None);
            invocation.effective_selection = Some(selection);
            let mut fence = ResolutionFence::new(Instant::now() + Duration::from_secs(5));
            fence.hook = Some(blocker.hook());
            let task = tokio::spawn(invoke_with_fence(invocation, fence, Duration::from_secs(1)));
            blocker.wait_entered().await;
            match change {
                "profile" => {
                    sqlx::query(r#"UPDATE "TeletextProfileSetting" SET "Value" = 'changed' WHERE "ProfileId" = ? AND "Key" = 'VALUE'"#)
                    .bind(candidate.profile_id).execute(&fixture.pool).await.unwrap();
                }
                "whole-member" => {
                    sqlx::query(r#"DELETE FROM "PlayoutTeletextInterval" WHERE "AddonId" = 'org.example.other-off'"#)
                    .execute(&fixture.pool).await.unwrap();
                }
                _ => {
                    install_effective_interval(&fixture, 1, None).await;
                    sqlx::query(r#"UPDATE "PlayoutTeletextInterval" SET "Start" = ?"#)
                        .bind(crate::repositories::common::encode_datetime(
                            ersatzrs_time::Utc::now() + ersatzrs_time::Duration::minutes(1),
                        ))
                        .execute(&fixture.pool)
                        .await
                        .unwrap();
                }
            }
            blocker.release();
            assert_eq!(
                task.await.unwrap(),
                Err(TeletextInvocationError::AdmissionRejected)
            );
            assert!(!fixture.marker.exists());
        }
    }

    async fn install_off_member(fixture: &Fixture) {
        let profile = sqlx::query(r#"INSERT INTO "TeletextProfile" ("AddonId", "Name", "InstallationStateRevision", "InstallationVersion", "InstallationPackageSha256", "InstallationContentSha256", "InstallationManifestSha256") VALUES ('org.example.other-off', 'Off', 'unused', 'unused', 'unused', 'unused', 'unused')"#)
            .execute(&fixture.pool).await.unwrap().last_insert_rowid();
        sqlx::query(r#"INSERT INTO "ChannelTeletextBinding" ("ChannelId", "AddonId", "ProfileId", "Enabled", "Revision") VALUES (1, 'org.example.other-off', ?, 0, 1)"#)
            .bind(profile).execute(&fixture.pool).await.unwrap();
        let now = ersatzrs_time::Utc::now();
        sqlx::query(r#"INSERT INTO "PlayoutTeletextInterval" ("PlayoutId", "AddonId", "Start", "Finish", "State") VALUES (1, 'org.example.other-off', ?, ?, 0)"#)
            .bind(crate::repositories::common::encode_datetime(now - ersatzrs_time::Duration::minutes(1)))
            .bind(crate::repositories::common::encode_datetime(now + ersatzrs_time::Duration::minutes(20)))
            .execute(&fixture.pool).await.unwrap();
    }

    #[tokio::test]
    async fn effective_deadline_and_abandoned_request_retain_actual_worker_admission() {
        let fixture = Fixture::new("exec cat").await;
        let _ = fixture.profile_selections(false).await;
        let selection = effective_snapshot(&fixture, 1).await;
        let mut expired = (*selection).clone();
        expired.valid_until = Some(ersatzrs_time::Utc::now());
        assert!(matches!(
            effective_fence(
                &expired,
                std::time::Instant::now() + Duration::from_secs(30)
            ),
            Err(TeletextInvocationError::TimedOut)
        ));
        let mut short = (*selection).clone();
        short.valid_until =
            Some(ersatzrs_time::Utc::now() + ersatzrs_time::Duration::milliseconds(100));
        let original = std::time::Instant::now() + Duration::from_millis(20);
        assert!(effective_fence(&short, original).unwrap().deadline <= Instant::from_std(original));
        let horizon =
            effective_fence(&short, std::time::Instant::now() + Duration::from_secs(30)).unwrap();
        assert!(horizon.deadline <= Instant::now() + Duration::from_millis(100));
        let blocker = Blocker::new("canonicalize", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let locker = ersatzrs_core::locking::EntityLocker::new();
        let guard = ersatzrs_core::locking::TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        let mut invocation = fixture.invocation(None);
        invocation.effective_selection = Some(selection);
        invocation.hold = Some(guard.hold_work());
        drop(guard);
        let mut fence = ResolutionFence::new(Instant::now() + Duration::from_secs(5));
        fence.hook = Some(blocker.hook());
        let completed = Arc::clone(&fence.worker_completed);
        let task = tokio::spawn(invoke_with_fence(
            invocation,
            fence,
            Duration::from_millis(5),
        ));
        blocker.wait_entered().await;
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        assert_eq!(locker.active_teletext_work(), 1);
        blocker.release();
        wait_true(&completed).await;
        assert_eq!(locker.active_teletext_work(), 0);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn enabled_installed_package_returns_raw_bytes_and_exact_revision() {
        let fixture = Fixture::new("exec cat").await;
        let receipt = invoke(
            fixture.pool.clone(),
            fixture.manifest.id.clone(),
            AddonRuntimeContext::default(),
            request_bytes(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(receipt.stdout, request_bytes());
        assert_eq!(receipt.state_revision, "fixture-revision");
        assert!(fixture.marker.exists());
    }

    #[tokio::test]
    async fn generic_dispatch_remains_rejected_even_for_enabled_declared_package() {
        let capabilities = [
            "teletext.pages.v1",
            "teletext.pages.v2",
            "teletext.pages.v3",
        ];
        let fixture = Fixture::with_contracts("exec cat", &capabilities).await;
        for capability in capabilities {
            let result = super::super::super::resolve_enabled_addon_command(
                &fixture.pool,
                &fixture.manifest.id,
                capability,
                "pages",
                &AddonRuntimeContext::default(),
            )
            .await;
            assert!(matches!(result, Err(AddonError::Validation(_))));
        }
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn v2_only_and_mixed_profiles_pin_schema_capability_and_receipt() {
        for capabilities in [
            vec!["teletext.pages.v2"],
            vec!["teletext.pages.v1", "teletext.pages.v2"],
        ] {
            let fixture = Fixture::with_contracts("exec cat", &capabilities).await;
            let [selection, _] = fixture.profile_selections(false).await;
            assert_eq!(selection.contract, TeletextPageContract::V2);
            let input = request_for_contract(selection.contract);
            let receipt = invoke_profile(
                fixture.pool.clone(),
                selection.clone(),
                AddonRuntimeContext::default(),
                input.clone(),
                None,
            )
            .await
            .unwrap();
            assert_eq!(receipt.stdout, input);
            assert_eq!(receipt.selection, selection);
            assert_eq!(receipt.generation, "fixture");
            assert!(fixture.marker.exists());
        }
    }

    #[tokio::test]
    async fn profile_schema_mismatch_precedes_resolution_without_spawn_or_retry() {
        for (capability, wrong_contract) in [
            ("teletext.pages.v1", TeletextPageContract::V2),
            ("teletext.pages.v2", TeletextPageContract::V1),
        ] {
            let fixture = Fixture::with_contracts("exec cat", &[capability]).await;
            let [selection, _] = fixture.profile_selections(false).await;
            let blocker = Blocker::new("hash", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let mut invocation = fixture.invocation(None);
            invocation.input = request_for_contract(wrong_contract);
            invocation.selection = Some(selection);
            assert_eq!(
                invoke_with_fence(
                    invocation,
                    fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT),
                    Duration::from_secs(1),
                )
                .await,
                Err(TeletextInvocationError::InvalidRequest)
            );
            assert!(blocker.stages.lock().unwrap().is_empty());
            assert!(!fixture.marker.exists());
        }
    }

    #[tokio::test]
    async fn global_invocation_stays_v1_with_mixed_or_v2_only_manifest() {
        let mixed =
            Fixture::with_contracts("exec cat", &["teletext.pages.v1", "teletext.pages.v2"]).await;
        // The installed synthetic producer checks the legacy capability itself.
        // Rehash its actual bytes before admission rather than bypassing the fence.
        let script_path = mixed.package.join("addon.sh");
        let script = std::fs::read_to_string(&script_path)
            .unwrap()
            .replace("= teletext.pages.v2", "= teletext.pages.v1");
        std::fs::write(&script_path, script).unwrap();
        let digest = super::super::super::calculate_addon_content_sha256(&mixed.package)
            .await
            .unwrap();
        sqlx::query(r#"UPDATE "AddonInstallation" SET "ContentSha256" = ? WHERE "AddonId" = ?"#)
            .bind(digest)
            .bind(&mixed.manifest.id)
            .execute(&mixed.pool)
            .await
            .unwrap();
        let receipt = invoke(
            mixed.pool.clone(),
            mixed.manifest.id.clone(),
            AddonRuntimeContext::default(),
            request_bytes(),
            None,
        )
        .await
        .unwrap();
        assert_eq!(receipt.stdout, request_bytes());
        assert!(mixed.marker.exists());

        let v2_only = Fixture::with_contracts("exec cat", &["teletext.pages.v2"]).await;
        for (input, expected) in [
            (request_bytes(), TeletextInvocationError::AdmissionRejected),
            (
                request_for_contract(TeletextPageContract::V2),
                TeletextInvocationError::InvalidRequest,
            ),
        ] {
            assert_eq!(
                invoke(
                    v2_only.pool.clone(),
                    v2_only.manifest.id.clone(),
                    AddonRuntimeContext::default(),
                    input,
                    None,
                )
                .await,
                Err(expected)
            );
            assert!(!v2_only.marker.exists());
        }
    }

    #[tokio::test]
    async fn rejected_packages_never_spawn() {
        let fixture = Fixture::new("exec cat").await;
        for rejection in [
            "disabled",
            "capability",
            "host-version",
            "dependency",
            "setting",
            "entrypoint",
            "content-hash",
            "missing",
        ] {
            let mut manifest = fixture.manifest.clone();
            sqlx::query(r#"UPDATE "AddonInstallation" SET "Enabled" = 1 WHERE "AddonId" = ?"#)
                .bind(&manifest.id)
                .execute(&fixture.pool)
                .await
                .unwrap();
            match rejection {
                "disabled" => {
                    sqlx::query(
                        r#"UPDATE "AddonInstallation" SET "Enabled" = 0 WHERE "AddonId" = ?"#,
                    )
                    .bind(&manifest.id)
                    .execute(&fixture.pool)
                    .await
                    .unwrap();
                }
                "capability" => manifest
                    .capabilities
                    .retain(|capability| capability.id != "teletext.pages.v1"),
                "host-version" => manifest.host_version = VersionReq::parse("<0.0.1").unwrap(),
                "dependency" => manifest.dependencies.push(AddonDependency {
                    id: "org.example.missing".to_owned(),
                    version: VersionReq::STAR,
                    optional: false,
                }),
                "setting" => manifest
                    .settings
                    .push(setting(AddonSettingKind::String, None)),
                "entrypoint" => {
                    let entrypoint = manifest.entrypoints.remove("any").unwrap();
                    manifest
                        .entrypoints
                        .insert("win-x64".to_owned(), entrypoint);
                }
                "content-hash" => {
                    std::fs::write(fixture.package.join("tampered"), b"tampered").unwrap();
                }
                "missing" => {
                    sqlx::query(r#"DELETE FROM "AddonInstallation" WHERE "AddonId" = ?"#)
                        .bind(&manifest.id)
                        .execute(&fixture.pool)
                        .await
                        .unwrap();
                }
                _ => unreachable!(),
            }
            fixture.store_manifest(&manifest).await;
            assert_eq!(
                invoke(
                    fixture.pool.clone(),
                    manifest.id,
                    AddonRuntimeContext::default(),
                    request_bytes(),
                    None
                )
                .await,
                Err(TeletextInvocationError::AdmissionRejected),
                "{rejection}"
            );
            assert!(!fixture.marker.exists(), "{rejection}");
        }
    }

    #[tokio::test]
    async fn cancelled_resolution_joins_started_filesystem_job_before_returning() {
        let fixture = Fixture::new("exec cat").await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + Duration::from_secs(30));
        let stopped = Arc::clone(&fence.stopped);
        let completed = Arc::clone(&fence.worker_completed);
        let (cancel, cancelled) = oneshot::channel();
        let invocation = tokio::spawn(invoke_with_fence(
            fixture.invocation(Some(cancelled)),
            fence,
            Duration::from_secs(5),
        ));
        blocker.wait_entered().await;
        cancel.send(()).unwrap();
        wait_true(&stopped).await;
        assert!(!invocation.is_finished());
        assert!(!completed.load(Ordering::Acquire));
        let stages = blocker.stages.lock().unwrap().len();
        blocker.release();
        assert_eq!(
            invocation.await.unwrap(),
            Err(TeletextInvocationError::Cancelled)
        );
        assert!(blocker.finished.load(Ordering::Acquire));
        assert!(completed.load(Ordering::Acquire));
        assert_eq!(blocker.stages.lock().unwrap().len(), stages);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn abandoned_caller_retains_resolution_until_join_without_later_stages() {
        let fixture = Fixture::new("exec cat").await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + Duration::from_secs(30));
        let stopped = Arc::clone(&fence.stopped);
        let completed = Arc::clone(&fence.worker_completed);
        let invocation = tokio::spawn(invoke_with_fence(
            fixture.invocation(None),
            fence,
            Duration::from_secs(5),
        ));
        blocker.wait_entered().await;
        invocation.abort();
        assert!(invocation.await.unwrap_err().is_cancelled());
        wait_true(&stopped).await;
        assert!(!completed.load(Ordering::Acquire));
        let stages = blocker.stages.lock().unwrap().len();
        blocker.release();
        wait_true(&completed).await;
        assert!(blocker.finished.load(Ordering::Acquire));
        assert_eq!(blocker.stages.lock().unwrap().len(), stages);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn settlement_uncertainty_returns_but_keeps_pending_job_owned_until_join() {
        let fixture = Fixture::new("exec cat").await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + Duration::from_secs(30));
        let completed = Arc::clone(&fence.worker_completed);
        let (cancel, cancelled) = oneshot::channel();
        let invocation = tokio::spawn(invoke_with_fence(
            fixture.invocation(Some(cancelled)),
            fence,
            Duration::from_millis(20),
        ));
        blocker.wait_entered().await;
        cancel.send(()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(1), invocation)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, Err(TeletextInvocationError::CleanupUnconfirmed));
        assert!(!blocker.finished.load(Ordering::Acquire));
        assert!(!completed.load(Ordering::Acquire));
        let stages = blocker.stages.lock().unwrap().len();
        blocker.release();
        wait_true(&completed).await;
        assert!(blocker.finished.load(Ordering::Acquire));
        assert_eq!(blocker.stages.lock().unwrap().len(), stages);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn revision_or_enabled_change_during_resolution_rejects_prelaunch() {
        let fixture = Fixture::new("exec cat").await;
        for change in ["revision", "disabled"] {
            sqlx::query(r#"UPDATE "AddonInstallation" SET "Enabled" = 1, "StateRevision" = 'fixture-revision' WHERE "AddonId" = ?"#).bind(&fixture.manifest.id).execute(&fixture.pool).await.unwrap();
            let blocker = Blocker::new("hash", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let fence = fenced(&blocker, Instant::now() + Duration::from_secs(30));
            let invocation = tokio::spawn(invoke_with_fence(
                fixture.invocation(None),
                fence,
                Duration::from_secs(5),
            ));
            blocker.wait_entered().await;
            let sql = if change == "revision" {
                r#"UPDATE "AddonInstallation" SET "StateRevision" = 'changed' WHERE "AddonId" = ?"#
            } else {
                r#"UPDATE "AddonInstallation" SET "Enabled" = 0 WHERE "AddonId" = ?"#
            };
            sqlx::query(sql)
                .bind(&fixture.manifest.id)
                .execute(&fixture.pool)
                .await
                .unwrap();
            blocker.release();
            assert_eq!(
                invocation.await.unwrap(),
                Err(TeletextInvocationError::AdmissionRejected)
            );
            assert!(!fixture.marker.exists());
        }
    }

    #[tokio::test]
    async fn cancelled_tool_canonicalization_is_not_mislabeled_cleanup_uncertainty() {
        let fixture = Fixture::new("exec cat").await;
        let tool = fixture.package.join("tool");
        std::fs::write(&tool, b"synthetic tool").unwrap();
        let digest = super::super::super::calculate_addon_content_sha256(&fixture.package)
            .await
            .unwrap();
        sqlx::query(r#"UPDATE "AddonInstallation" SET "ContentSha256" = ? WHERE "AddonId" = ?"#)
            .bind(digest)
            .bind(&fixture.manifest.id)
            .execute(&fixture.pool)
            .await
            .unwrap();
        let mut manifest = fixture.manifest.clone();
        manifest.settings.push(setting(
            AddonSettingKind::Executable,
            Some(tool.to_string_lossy().into_owned()),
        ));
        fixture.store_manifest(&manifest).await;
        // Root verification, entrypoint, then configured executable canonicalization.
        let blocker = Blocker::new("canonicalize", 3);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + Duration::from_secs(30));
        let stopped = Arc::clone(&fence.stopped);
        let (cancel, cancelled) = oneshot::channel();
        let invocation = tokio::spawn(invoke_with_fence(
            fixture.invocation(Some(cancelled)),
            fence,
            Duration::from_secs(5),
        ));
        blocker.wait_entered().await;
        cancel.send(()).unwrap();
        wait_true(&stopped).await;
        blocker.release();
        assert_eq!(
            invocation.await.unwrap(),
            Err(TeletextInvocationError::Cancelled)
        );
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn resolution_consumes_command_deadline_instead_of_resetting_it() {
        let fixture = Fixture::new("cat >/dev/null; exec sleep 30").await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let started = Instant::now();
        let fence = fenced(&blocker, started + Duration::from_secs(2));
        let invocation = tokio::spawn(invoke_with_fence(
            fixture.invocation(None),
            fence,
            Duration::from_secs(5),
        ));
        blocker.wait_entered().await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        blocker.release();
        let result = tokio::time::timeout(Duration::from_secs(3), invocation)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, Err(TeletextInvocationError::TimedOut));
        assert!(
            fixture.marker.exists(),
            "command began with only the remaining budget"
        );
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[tokio::test]
    async fn execution_cancellation_awaits_managed_leader_cleanup() {
        let fixture =
            Fixture::new("cat >/dev/null; printf '%s\\n' \"$$\" > ../ready; exec sleep 30").await;
        let ready = fixture.package.parent().unwrap().join("ready");
        let (cancel, cancelled) = oneshot::channel();
        let invocation = tokio::spawn(invoke(
            fixture.pool.clone(),
            fixture.manifest.id.clone(),
            AddonRuntimeContext::default(),
            request_bytes(),
            Some(cancelled),
        ));
        tokio::time::timeout(Duration::from_secs(3), async {
            while !tokio::fs::read_to_string(&ready)
                .await
                .is_ok_and(|text| text.ends_with('\n'))
            {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        let pid: i32 = tokio::fs::read_to_string(&ready)
            .await
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        cancel.send(()).unwrap();
        assert_eq!(
            invocation.await.unwrap(),
            Err(TeletextInvocationError::Cancelled)
        );
        assert_eq!(
            nix::sys::signal::killpg(nix::unistd::Pid::from_raw(pid), None),
            Err(nix::errno::Errno::ESRCH)
        );
    }
    // Isolate the durable tool receipt store in a subprocess. Mutating process
    // environment in this test process could affect concurrently running tests.
    async fn isolate_profile_tool_receipts(test_name: &str) -> bool {
        const HELPER: &str = "ERSATZRS_TEST_TELETEXT_PROFILE_TOOL_RECEIPTS";
        if crate::startup_config::environment_variable(HELPER).is_some() {
            return false;
        }
        let temp = tempfile::tempdir().unwrap();
        let name = format!("{}::{test_name}", module_path!());
        let mut process = tokio::process::Command::new(std::env::current_exe().unwrap());
        process
            .args([
                "--exact",
                name.strip_prefix("ersatzrs_infra::").unwrap(),
                "--nocapture",
            ])
            .env(HELPER, "1")
            .env(
                crate::file_system_layout::APP_STATE_DIR_ENV_VAR,
                temp.path(),
            )
            .env(crate::file_system_layout::APP_DATA_DIR_ENV_VAR, temp.path())
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(90), process.output())
            .await
            .unwrap()
            .unwrap();
        assert!(
            output.status.success(),
            "isolated profile tool fixture failed: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        true
    }

    #[tokio::test]
    async fn two_channels_one_package_use_distinct_effective_profiles_and_exact_receipts() {
        if isolate_profile_tool_receipts(
            "two_channels_one_package_use_distinct_effective_profiles_and_exact_receipts",
        )
        .await
        {
            return;
        }
        let fixture =
            Fixture::new("cat >/dev/null; printf '%s' \"$ERSATZRS_ADDON_SETTING_VALUE\"").await;
        let selections = fixture.profile_selections(true).await;
        for (selection, expected) in selections.iter().zip(["left", "right"]) {
            let command = resolve_profile_for_launch(
                &fixture.pool,
                selection,
                &AddonRuntimeContext::default(),
                &ResolutionFence::new(Instant::now() + EXECUTION_TIMEOUT),
            )
            .await
            .unwrap();
            let expected_tool = selection
                .effective_settings
                .iter()
                .find(|value| value.key == "TOOL")
                .unwrap();
            let TeletextProfileValue::Literal(path) = &expected_tool.value else {
                panic!("expected literal")
            };
            assert_eq!(command.tool_paths, vec![dunce::canonicalize(path).unwrap()]);
            let receipt = invoke_profile(
                fixture.pool.clone(),
                selection.clone(),
                AddonRuntimeContext::default(),
                request_bytes(),
                None,
            )
            .await
            .unwrap();
            assert_eq!(receipt.stdout, expected.as_bytes());
            assert_eq!(receipt.selection, *selection);
            assert_eq!(
                receipt.generation,
                TeletextPagesRequest::from_json(&request_bytes())
                    .unwrap()
                    .generation
            );
        }
        let settings: i64 =
            sqlx::query_scalar(r#"SELECT COUNT(*) FROM "AddonSetting" WHERE "AddonId" = ?"#)
                .bind(&fixture.manifest.id)
                .fetch_one(&fixture.pool)
                .await
                .unwrap();
        assert_eq!(settings, 0);
    }

    #[tokio::test]
    async fn genuine_command_cleanup_uncertainty_quarantines_shared_work_capacity() {
        use ersatzrs_core::locking::{EntityLocker, TeletextWorkGuard};

        if isolate_profile_tool_receipts(
            "genuine_command_cleanup_uncertainty_quarantines_shared_work_capacity",
        )
        .await
        {
            return;
        }
        let fixture = Fixture::new("exec cat").await;
        let [selection, _] = fixture.profile_selections(true).await;
        let command = resolve_profile_for_launch(
            &fixture.pool,
            &selection,
            &AddonRuntimeContext::default(),
            &ResolutionFence::new(Instant::now() + EXECUTION_TIMEOUT),
        )
        .await
        .unwrap();
        assert_eq!(command.tool_paths.len(), 1);
        let root = crate::file_system_layout::app_state_folder()
            .join("addons")
            .join("tool-leases");
        let unresolved = crate::addon_tool_gate::ToolLease::try_acquire(
            &root,
            &command.tool_paths,
            crate::addon_tool_gate::ToolLeaseMode::Update,
        )
        .unwrap()
        .unwrap();
        // A retained Update receipt is actual durable cleanup uncertainty.
        // Profile resolution succeeds; managed command admission must reject it.
        drop(unresolved);
        let locker = EntityLocker::new();
        let guard = TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        let hold = guard.hold_work();
        drop(guard);
        let result = invoke_profile_with_deadline_and_hold(
            fixture.pool.clone(),
            selection,
            AddonRuntimeContext::default(),
            request_bytes(),
            std::time::Instant::now() + EXECUTION_TIMEOUT,
            None,
            hold,
        )
        .await;
        assert_eq!(result, Err(TeletextInvocationError::CleanupUnconfirmed));
        assert!(!fixture.marker.exists());
        assert_eq!(locker.active_teletext_work(), 1);
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_none());
        assert_eq!(EntityLocker::new().active_teletext_work(), 0);
    }

    #[tokio::test]
    async fn forged_profile_snapshot_is_rejected_before_filesystem_or_spawn() {
        let fixture = Fixture::new("exec cat").await;
        let [selection, _] = fixture.profile_selections(false).await;
        for field in 0..13 {
            let mut changed = selection.clone();
            match field {
                0 => changed.channel_id = 2,
                1 => changed.addon_id.push_str(".changed"),
                2 => changed.binding_revision += 1,
                3 => changed.profile_id += 1,
                4 => changed.profile_revision += 1,
                5 => changed.installation.addon_id.push_str(".changed"),
                6 => changed.installation.state_revision.push_str("changed"),
                7 => changed.installation.version.push_str("changed"),
                8 => changed.installation.package_sha256.push_str("changed"),
                9 => changed.installation.content_sha256.push_str("changed"),
                10 => changed.installation.manifest_sha256.push_str("changed"),
                11 => changed.effective_settings[0] = profile_literal("VALUE", "changed"),
                _ => changed.contract = TeletextPageContract::V2,
            }
            let blocker = Blocker::new("hash", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let mut invocation = fixture.invocation(None);
            invocation.input = request_for_contract(changed.contract);
            invocation.selection = Some(changed);
            assert_eq!(
                invoke_with_fence(
                    invocation,
                    fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT),
                    Duration::from_secs(1)
                )
                .await,
                Err(TeletextInvocationError::AdmissionRejected)
            );
            assert!(blocker.stages.lock().unwrap().is_empty());
            assert!(!fixture.marker.exists());
        }
    }

    #[tokio::test]
    async fn profile_prelaunch_fence_rejects_changes_after_resolution_started() {
        for change in ["profile", "binding", "global", "manifest"] {
            let fixture = Fixture::new("exec cat").await;
            let [selection, _] = fixture.profile_selections(false).await;
            let blocker = Blocker::new("hash", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let mut invocation = fixture.invocation(None);
            invocation.selection = Some(selection.clone());
            let task = tokio::spawn(invoke_with_fence(
                invocation,
                fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT),
                Duration::from_secs(5),
            ));
            blocker.wait_entered().await;
            match change {
                "profile" => {
                    sqlx::query(r#"UPDATE "TeletextProfileSetting" SET "Value" = 'changed' WHERE "ProfileId" = ? AND "Key" = 'VALUE'"#).bind(selection.profile_id).execute(&fixture.pool).await.unwrap();
                }
                "binding" => {
                    sqlx::query(r#"UPDATE "ChannelTeletextBinding" SET "Enabled" = 0 WHERE "ChannelId" = 1"#).execute(&fixture.pool).await.unwrap();
                }
                "global" => {
                    // Effective inherited values are fenced even when the
                    // installation revision and manifest remain unchanged.
                    sqlx::query(r#"INSERT INTO "AddonSetting" ("AddonId", "Key", "Value") VALUES (?, 'OTHER', 'changed')"#).bind(&fixture.manifest.id).execute(&fixture.pool).await.unwrap();
                }
                _ => {
                    sqlx::query(r#"UPDATE "AddonInstallation" SET "ManifestJson" = "ManifestJson" || ' ' WHERE "AddonId" = ?"#).bind(&fixture.manifest.id).execute(&fixture.pool).await.unwrap();
                }
            }
            blocker.release();
            assert_eq!(
                task.await.unwrap(),
                Err(TeletextInvocationError::AdmissionRejected)
            );
            assert!(!fixture.marker.exists());
        }
    }

    #[tokio::test]
    async fn profile_cancel_or_caller_drop_retains_blocking_resolution_until_joined() {
        for abandon in [false, true] {
            let fixture = Fixture::new("exec cat").await;
            let [selection, _] = fixture.profile_selections(false).await;
            let blocker = Blocker::new("hash", 1);
            let _release = ReleaseOnDrop(Arc::clone(&blocker));
            let fence = fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT);
            let stopped = Arc::clone(&fence.stopped);
            let completed = Arc::clone(&fence.worker_completed);
            let (cancel, cancelled) = oneshot::channel();
            let mut invocation = fixture.invocation(Some(cancelled));
            invocation.selection = Some(selection);
            let task = tokio::spawn(invoke_with_fence(invocation, fence, Duration::from_secs(5)));
            blocker.wait_entered().await;
            if abandon {
                task.abort();
            } else {
                cancel.send(()).unwrap();
            }
            wait_true(&stopped).await;
            assert!(!completed.load(Ordering::Acquire));
            blocker.release();
            wait_true(&completed).await;
            if !abandon {
                assert_eq!(task.await.unwrap(), Err(TeletextInvocationError::Cancelled));
            }
            assert!(blocker.finished.load(Ordering::Acquire));
            assert!(!fixture.marker.exists());
        }
    }
    #[tokio::test]
    async fn profile_work_hold_survives_requester_abort_until_resolution_join() {
        use ersatzrs_core::locking::{EntityLocker, TeletextWorkGuard};

        let fixture = Fixture::new("exec cat").await;
        let [selection, _] = fixture.profile_selections(false).await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT);
        let stopped = Arc::clone(&fence.stopped);
        let completed = Arc::clone(&fence.worker_completed);
        let locker = EntityLocker::new();
        let guard = TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        let mut invocation = fixture.invocation(None);
        invocation.selection = Some(selection);
        invocation.hold = Some(guard.hold_work());
        drop(guard);
        let task = tokio::spawn(invoke_with_fence(invocation, fence, Duration::from_secs(5)));
        blocker.wait_entered().await;
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_none());
        task.abort();
        assert!(task.await.unwrap_err().is_cancelled());
        wait_true(&stopped).await;
        assert!(!completed.load(Ordering::Acquire));
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_none());
        let stages = blocker.stages.lock().unwrap().len();
        blocker.release();
        wait_true(&completed).await;
        assert!(blocker.finished.load(Ordering::Acquire));
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_some());
        assert_eq!(blocker.stages.lock().unwrap().len(), stages);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn profile_work_hold_survives_early_cleanup_error_until_resolution_join() {
        use ersatzrs_core::locking::{EntityLocker, TeletextWorkGuard};

        let fixture = Fixture::new("exec cat").await;
        let [selection, _] = fixture.profile_selections(false).await;
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let fence = fenced(&blocker, Instant::now() + EXECUTION_TIMEOUT);
        let completed = Arc::clone(&fence.worker_completed);
        let locker = EntityLocker::new();
        let guard = TeletextWorkGuard::try_acquire(&locker, 1).unwrap();
        let (cancel, cancelled) = oneshot::channel();
        let mut invocation = fixture.invocation(Some(cancelled));
        invocation.selection = Some(selection);
        invocation.hold = Some(guard.hold_work());
        drop(guard);
        let task = tokio::spawn(invoke_with_fence(
            invocation,
            fence,
            Duration::from_millis(20),
        ));
        blocker.wait_entered().await;
        cancel.send(()).unwrap();
        let result = tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(result, Err(TeletextInvocationError::CleanupUnconfirmed));
        assert!(!blocker.finished.load(Ordering::Acquire));
        assert!(!completed.load(Ordering::Acquire));
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_none());
        let stages = blocker.stages.lock().unwrap().len();
        blocker.release();
        wait_true(&completed).await;
        assert!(blocker.finished.load(Ordering::Acquire));
        assert!(TeletextWorkGuard::try_acquire(&locker, 1).is_some());
        assert_eq!(blocker.stages.lock().unwrap().len(), stages);
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn expired_shared_profile_deadline_prevents_native_work() {
        let fixture = Fixture::new("exec cat").await;
        let [selection, _] = fixture.profile_selections(false).await;
        assert_eq!(
            invoke_profile_with_deadline(
                fixture.pool.clone(),
                selection.clone(),
                AddonRuntimeContext::default(),
                request_bytes(),
                std::time::Instant::now()
                    .checked_sub(Duration::from_secs(1))
                    .unwrap(),
                None,
            )
            .await,
            Err(TeletextInvocationError::TimedOut)
        );
        let blocker = Blocker::new("hash", 1);
        let _release = ReleaseOnDrop(Arc::clone(&blocker));
        let mut invocation = fixture.invocation(None);
        invocation.selection = Some(selection);
        assert_eq!(
            invoke_with_fence(
                invocation,
                fenced(&blocker, Instant::now()),
                Duration::from_secs(1)
            )
            .await,
            Err(TeletextInvocationError::TimedOut),
        );
        assert!(blocker.stages.lock().unwrap().is_empty());
        assert!(!fixture.marker.exists());
    }

    #[tokio::test]
    async fn shared_profile_deadline_is_carried_into_owned_command() {
        let fixture = Fixture::new("cat >/dev/null; exec sleep 30").await;
        let [selection, _] = fixture.profile_selections(false).await;
        let started = std::time::Instant::now();
        let task = tokio::spawn(invoke_profile_with_deadline(
            fixture.pool.clone(),
            selection,
            AddonRuntimeContext::default(),
            request_bytes(),
            started + Duration::from_secs(3),
            None,
        ));
        tokio::time::timeout(Duration::from_secs(2), async {
            while !fixture.marker.exists() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
        assert_eq!(
            tokio::time::timeout(Duration::from_secs(8), task)
                .await
                .unwrap()
                .unwrap(),
            Err(TeletextInvocationError::TimedOut)
        );
        assert!(started.elapsed() < Duration::from_secs(8));
    }
}
