//! Native POST/redirect for Home. Paths and provider errors stay out of URLs.

use axum::{
    extract::{Form, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use ersatzrs_app::{
    onboarding::{self, Action, LibraryDraft, Stage},
    ApplicationError,
};
use serde::Deserialize;

use crate::{
    admin::i18n::{supported_ui_language_options, UiLanguage},
    host::{
        setup_profile::{self, ProfileError, ProfileLocation, ProfileMode},
        state::AppState,
    },
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Intent {
    Open,
    Begin,
    Pause,
    Resume,
    Finish,
    Library,
    Scan,
    Back,
    New,
    Import,
    Restore,
    ProfileCheck,
    ProfileUse,
    ProfileCreate,
    ProfileReplace,
}

#[derive(Deserialize)]
pub struct SetupForm {
    intent: Intent,
    previous_language: Option<String>,
    language: Option<String>,
    name: Option<String>,
    media_kind: Option<i32>,
    paths_text: Option<String>,
    library_id: Option<i64>,
    revision: u64,
    profile_location: Option<String>,
    profile_revision: Option<u64>,
    confirm_replace: Option<String>,
}

impl SetupForm {
    fn into_action(self) -> Option<Action> {
        Some(match self.intent {
            Intent::Open => Action::Open,
            Intent::ProfileCheck
            | Intent::ProfileCreate
            | Intent::ProfileUse
            | Intent::ProfileReplace => return None,
            Intent::Begin => {
                let language = self.language?;
                if !supported_ui_language_options()
                    .iter()
                    .any(|option| option.value == language)
                {
                    return None;
                }
                let previous_language = self.previous_language?;
                let changed = UiLanguage::from_config(&previous_language).code() != language;
                Action::Begin {
                    language: changed.then_some(language),
                }
            }
            Intent::Pause => Action::Pause,
            Intent::Resume => Action::Resume,
            Intent::Finish => Action::Finish,
            Intent::Library => Action::Library(LibraryDraft {
                name: self.name?,
                media_kind: self.media_kind?,
                paths_text: self.paths_text?,
            }),
            Intent::Scan => Action::Scan {
                library_id: self.library_id?,
            },
            Intent::New => Action::Choose(Stage::New),
            Intent::Import => Action::Choose(Stage::Import),
            Intent::Restore => Action::Choose(Stage::Restore),
            Intent::Back => Action::Back,
        })
    }

    fn profile_mode(&self, inspected: &ProfileLocation) -> Option<ProfileMode> {
        if self.profile_revision != Some(inspected.revision) {
            return None;
        }
        match self.intent {
            Intent::ProfileUse if inspected.fixed || inspected.existing => Some(ProfileMode::Use),
            Intent::ProfileCreate if !inspected.fixed && !inspected.existing => {
                Some(ProfileMode::Create)
            }
            Intent::ProfileReplace
                if inspected.existing
                    && !inspected.fixed
                    && self.confirm_replace.as_deref() == Some("yes") =>
            {
                Some(ProfileMode::Replace)
            }
            _ => None,
        }
    }
}

/// Admit one short setup command per host. Scans run in their usual queue.
/// Concurrent clicks fail fast and re-read Home.
pub async fn submit(State(state): State<AppState>, Form(form): Form<SetupForm>) -> Response {
    static SUBMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let revision = form.revision;
    let Ok(_guard) = SUBMIT.try_lock() else {
        return Redirect::to("/?setup-error=changed").into_response();
    };
    if setup_profile::pending(&state) {
        return Redirect::to("/").into_response();
    }
    if matches!(
        form.intent,
        Intent::ProfileCheck | Intent::ProfileUse | Intent::ProfileCreate | Intent::ProfileReplace
    ) {
        return select_profile(&state, &form).await;
    }
    let Some(action) = form.into_action() else {
        return Redirect::to("/?setup-error=changed").into_response();
    };
    let draft = match &action {
        Action::Library(draft) => Some(draft.clone()),
        _ => None,
    };
    let location = match onboarding::submit(&state.application, revision, action).await {
        Ok(()) => "/",
        Err(ApplicationError::Conflict(_)) => "/?setup-error=changed",
        Err(error @ ApplicationError::Validation { .. }) if draft.is_some() => {
            if let (Some(draft), Ok(settings), Ok(Some(step))) = (
                draft,
                state.application.load_ui_settings().await,
                onboarding::current(&state.application).await,
            ) {
                let html = crate::admin::pages::home::folder_error_document(
                    UiLanguage::from_config(&settings.language),
                    settings.is_dark_mode,
                    draft,
                    revision,
                    step.stage == Stage::New,
                    &error,
                );
                return (
                    StatusCode::BAD_REQUEST,
                    [(header::CACHE_CONTROL, "no-store")],
                    Html(html),
                )
                    .into_response();
            }
            "/?setup-error=save"
        }
        Err(ApplicationError::Unavailable {
            operation: "scan", ..
        }) => "/?setup-error=scan",
        Err(_) => "/?setup-error=save",
    };
    Redirect::to(location).into_response()
}

/// The submitted path stays relative when requested. Display the resolved path
/// only for review, then recheck the same input and host revision before saving.
async fn select_profile(state: &AppState, form: &SetupForm) -> Response {
    let changed = || Redirect::to("/?setup-error=changed").into_response();
    let Ok(Some(step)) = onboarding::current(&state.application).await else {
        return changed();
    };
    let Some(location) = form.profile_location.as_deref() else {
        return changed();
    };
    if step.stage != Stage::Profile || step.paused || form.revision != step.revision() {
        return changed();
    }
    let Ok(settings) = state.application.load_ui_settings().await else {
        return Redirect::to("/?setup-error=save").into_response();
    };
    let review = |result: Result<ProfileLocation, ProfileError>| {
        let status = if result.is_ok() {
            StatusCode::OK
        } else {
            StatusCode::BAD_REQUEST
        };
        let html = crate::admin::pages::home::profile_document(
            UiLanguage::from_config(&settings.language),
            settings.is_dark_mode,
            form.revision,
            location,
            result,
        );
        (status, [(header::CACHE_CONTROL, "no-store")], Html(html)).into_response()
    };
    if matches!(form.intent, Intent::ProfileCheck) && location.trim().is_empty() {
        return review(Err(ProfileError::Invalid));
    }
    let inspection = setup_profile::inspect(state, location).await;
    if matches!(form.intent, Intent::ProfileCheck) {
        return review(inspection);
    }
    let inspected = match inspection {
        Ok(inspected) => inspected,
        Err(error) => return review(Err(error)),
    };
    let Some(mode) = form.profile_mode(&inspected) else {
        return review(Err(ProfileError::Changed));
    };
    match setup_profile::select(state, location, inspected.revision, mode).await {
        Err(error) => return review(Err(error)),
        Ok(true) => return Redirect::to("/").into_response(),
        Ok(false) => {}
    }
    match onboarding::submit(&state.application, form.revision, Action::ProfileSelected).await {
        Ok(()) => Redirect::to("/").into_response(),
        Err(ApplicationError::Conflict(_)) => changed(),
        Err(_) => Redirect::to("/?setup-error=save").into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::{ProfileLocation, ProfileMode, SetupForm};
    use crate::host::state::{AppState, SystemStartup};
    use ersatzrs_app::{
        commands::{ScanWorkRequest, SetAdminSetting},
        onboarding::{current, submit, Action, LibraryDraft, Stage, Step},
        ApplicationError,
    };
    use ersatzrs_core::scheduling::PlayoutBuildRequest;
    use ersatzrs_domain::{CONFIG_KEY_FIRST_CHANNEL_SETUP, CONFIG_KEY_PAGES_LANGUAGE};
    use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

    struct Fixture {
        state: AppState,
        builds: UnboundedReceiver<PlayoutBuildRequest>,
        scans: UnboundedReceiver<ScanWorkRequest>,
        folder: tempfile::TempDir,
    }

    impl Fixture {
        async fn new() -> Self {
            let pool = ersatzrs_infra::db::init("sqlite::memory:").await.unwrap();
            let (build, builds) = unbounded_channel();
            let (scan, scans) = unbounded_channel();
            let state = AppState::new_with_scan_queue(
                pool,
                ersatzrs_infra::db::DatabaseBackend::Sqlite,
                SystemStartup {
                    database_ready: true,
                    schema_status: ersatzrs_infra::db::DatabaseSchemaStatus::default(),
                },
                ersatzrs_ffmpeg::FfmpegRuntimeReport::for_tests(),
                uuid::Uuid::nil(),
                2,
                false,
                build,
                scan,
                ersatzrs_core::locking::EntityLocker::default(),
                None,
            );
            state
                .application
                .operations()
                .scan_activity()
                .worker_started();
            Self {
                state,
                builds,
                scans,
                folder: tempfile::tempdir().unwrap(),
            }
        }

        async fn step(&self) -> Step {
            current(&self.state.application).await.unwrap().unwrap()
        }

        async fn apply(&self, action: Action) {
            submit(
                &self.state.application,
                self.step().await.revision(),
                action,
            )
            .await
            .unwrap();
        }

        async fn choose(&self, stage: Stage) {
            self.apply(begin("en-us", "nl")).await;
            self.apply(Action::Choose(stage)).await;
            if stage == Stage::New {
                self.apply(Action::ProfileSelected).await;
            }
        }

        fn library(&self, name: &str, media_kind: i32, folders: &[&str]) -> Action {
            let paths = folders
                .iter()
                .map(|folder| {
                    let path = self.folder.path().join(folder);
                    std::fs::create_dir_all(&path).unwrap();
                    path.to_str().unwrap().to_owned()
                })
                .collect::<Vec<_>>();
            Action::Library(LibraryDraft {
                name: name.to_owned(),
                media_kind,
                paths_text: paths.join("\r\n"),
            })
        }

        async fn assert_no_programming(&mut self) {
            let app = &self.state.application;
            assert_eq!(app.count_channels(true).await.unwrap(), 0);
            assert_eq!(app.count_playouts().await.unwrap(), 0);
            let count: i64 = sqlx::query_scalar(r#"SELECT count(*) FROM "ProgramSchedule""#)
                .fetch_one(&self.state.pool)
                .await
                .unwrap();
            assert_eq!(count, 0);
            assert!(self.builds.try_recv().is_err());
        }
    }

    fn begin(previous: &str, language: &str) -> Action {
        let form: SetupForm = serde_json::from_value(serde_json::json!({
            "intent": "begin", "previous_language": previous, "language": language, "revision": 0
        }))
        .unwrap();
        form.into_action().unwrap()
    }

    #[tokio::test]
    async fn pause_and_resume_preserve_language_and_reject_a_stale_tab() {
        let fixture = Fixture::new().await;
        let app = &fixture.state.application;
        assert_eq!(fixture.step().await.stage, Stage::Welcome);
        fixture.apply(Action::Pause).await;
        assert!(fixture.step().await.paused);
        fixture.apply(Action::Resume).await;
        let stale = fixture.step().await.revision();
        app.set_admin_setting(SetAdminSetting {
            key: CONFIG_KEY_PAGES_LANGUAGE,
            value: "nl-nl".into(),
        })
        .await
        .unwrap();
        assert!(matches!(
            submit(app, stale, begin("en-us", "de-de")).await,
            Err(ApplicationError::Conflict(_))
        ));
        fixture.apply(begin("nl-nl", "nl")).await;
        fixture.apply(Action::Pause).await;
        fixture.apply(Action::Resume).await;
        assert_eq!(fixture.step().await.stage, Stage::Choose);
        assert_eq!(app.load_ui_settings().await.unwrap().language, "nl-nl");
        sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(CONFIG_KEY_FIRST_CHANNEL_SETUP)
            .execute(&fixture.state.pool)
            .await
            .unwrap();
        assert!(current(app).await.unwrap().is_none());
        assert!(submit(app, stale, Action::Choose(Stage::New))
            .await
            .is_err());
        submit(app, 0, Action::Open).await.unwrap();
        assert_eq!(fixture.step().await.stage, Stage::Welcome);
        assert_eq!(app.load_ui_settings().await.unwrap().language, "nl-nl");
        assert!(submit(app, 0, Action::Open).await.is_err());
    }

    #[tokio::test]
    async fn profile_selection_precedes_libraries_and_resumes_without_side_effects() {
        let mut fixture = Fixture::new().await;
        let app = &fixture.state.application;
        fixture.apply(begin("en-us", "nl")).await;
        fixture.apply(Action::Choose(Stage::New)).await;
        let step = fixture.step().await;
        assert_eq!(step.stage, Stage::Profile);
        assert!(submit(app, step.revision(), Action::Finish).await.is_err());
        assert!(submit(
            app,
            step.revision(),
            fixture.library("Movies", 1, &["films"])
        )
        .await
        .is_err());
        fixture.apply(Action::Pause).await;
        assert!(submit(app, step.revision(), Action::ProfileSelected)
            .await
            .is_err());
        fixture.apply(Action::Resume).await;
        assert_eq!(fixture.step().await.stage, Stage::Profile);
        fixture.apply(Action::ProfileSelected).await;
        assert_eq!(fixture.step().await.stage, Stage::New);
        assert!(submit(app, step.revision(), Action::ProfileSelected)
            .await
            .is_err());
        assert!(app.list_admin_libraries().await.unwrap().is_empty());
        fixture.assert_no_programming().await;
    }

    fn location(existing: bool, fixed: bool) -> ProfileLocation {
        ProfileLocation {
            path: "Example & Profiles".to_owned(),
            current: true,
            existing,
            fixed,
            revision: 42,
        }
    }

    #[test]
    fn replacement_requires_a_matching_review_explicit_consent_and_a_writable_profile() {
        let form = |intent: &str, confirmation: Option<&str>, revision: u64| {
            serde_json::from_value::<SetupForm>(serde_json::json!({
                "intent": intent, "revision": 1, "profile_revision": revision,
                "profile_location": "profile", "confirm_replace": confirmation
            }))
            .unwrap()
        };
        let existing = location(true, false);
        let empty = location(false, false);
        let fixed = location(true, true);
        let replace = form("profile_replace", Some("yes"), 42);
        assert!(matches!(
            replace.profile_mode(&existing),
            Some(ProfileMode::Replace)
        ));
        assert!(replace.profile_mode(&empty).is_none());
        assert!(replace.profile_mode(&fixed).is_none());
        assert!(form("profile_replace", None, 42)
            .profile_mode(&existing)
            .is_none());
        assert!(form("profile_replace", Some("yes"), 41)
            .profile_mode(&existing)
            .is_none());
        assert!(form("profile_create", None, 42)
            .profile_mode(&existing)
            .is_none());
        assert!(matches!(
            form("profile_create", None, 42).profile_mode(&empty),
            Some(ProfileMode::Create)
        ));
        assert!(matches!(
            form("profile_use", None, 42).profile_mode(&fixed),
            Some(ProfileMode::Use)
        ));
        assert!(form("profile_check", None, 42)
            .profile_mode(&existing)
            .is_none());
    }

    #[test]
    fn profile_review_preserves_portable_input_and_hides_unsafe_actions() {
        let render = |path, inspected| {
            crate::admin::pages::home::profile_document(
                super::UiLanguage::English,
                true,
                1,
                path,
                inspected,
            )
        };
        let html = render("profile", Ok(location(true, false)));
        assert!(html.contains("value=\"profile\""));
        assert!(html.contains("value=\"profile_use\""));
        assert!(html.contains("name=\"confirm_replace\""));
        assert!(!html.contains("value=\"profile_create\""));
        let fixed = render("", Ok(location(true, true)));
        assert!(!fixed.contains("profile_replace"));
        assert!(!fixed.contains("confirm_replace"));
        assert!(!fixed.contains("profile_check"));
        let invalid = render("\"><script>", Err(super::ProfileError::Invalid));
        assert!(invalid.contains("role=\"alert\""));
        assert!(!invalid.contains("<script>"));
        assert!(!invalid.contains("profile_create"));
    }

    #[tokio::test]
    async fn import_and_recovery_navigation_never_writes_a_lineup_or_overwrites_data() {
        let mut fixture = Fixture::new().await;
        let app = &fixture.state.application;
        fixture.choose(Stage::Restore).await;
        let step = fixture.step().await;
        assert!(step.providers.is_empty());
        assert!(submit(
            app,
            step.revision(),
            fixture.library("Movies", 1, &["films"])
        )
        .await
        .is_err());
        assert!(app.list_admin_libraries().await.unwrap().is_empty());
        fixture.apply(Action::Back).await;
        fixture.apply(Action::Choose(Stage::Import)).await;
        fixture.apply(Action::Pause).await;
        assert!(!super::onboarding::show_return_link(app).await.unwrap());
        fixture.apply(Action::Resume).await;
        let step = fixture.step().await;
        assert_eq!(step.stage, Stage::Import);
        assert_eq!(step.providers.len(), 3);
        assert!(super::onboarding::show_return_link(app).await.unwrap());
        fixture.apply(Action::Finish).await;
        assert!(current(app).await.unwrap().is_none());
        assert!(!super::onboarding::show_return_link(app).await.unwrap());
        assert!(submit(app, step.revision(), Action::Back).await.is_err());
        assert!(serde_json::from_value::<SetupForm>(serde_json::json!({
            "intent": "start", "revision": step.revision()
        }))
        .is_err());
        fixture.assert_no_programming().await;
    }

    #[tokio::test]
    async fn multiple_libraries_keep_their_kind_paths_and_scan_status_across_navigation() {
        let mut fixture = Fixture::new().await;
        let app = &fixture.state.application;
        fixture.choose(Stage::New).await;
        let stale = fixture.step().await.revision();
        fixture
            .apply(fixture.library("Cinema", 1, &["films", "archive"]))
            .await;
        assert!(submit(app, stale, fixture.library("Cinema", 1, &["films"]))
            .await
            .is_err());
        let step = fixture.step().await;
        let first = &step.libraries[0];
        assert_eq!((first.media_kind, first.path_count), (1, 2));
        assert!(first.scanning());
        assert!(submit(
            app,
            step.revision(),
            Action::Scan {
                library_id: first.id
            }
        )
        .await
        .is_err());
        let scan = fixture.scans.try_recv().unwrap();
        assert!(fixture.scans.try_recv().is_err());
        let registry = app.operations().scan_activity();
        registry
            .start_guard(scan.operation_id)
            .unwrap()
            .fail("synthetic");
        submit(
            app,
            step.revision(),
            fixture.library("Series", 2, &["shows"]),
        )
        .await
        .unwrap();
        let other_scan = fixture.scans.try_recv().unwrap();
        registry
            .start_guard(other_scan.operation_id)
            .unwrap()
            .complete();
        fixture
            .apply(Action::Scan {
                library_id: first.id,
            })
            .await;
        let retry = fixture.scans.try_recv().unwrap();
        registry.start_guard(retry.operation_id).unwrap().complete();
        fixture.apply(Action::Back).await;
        assert_eq!(fixture.step().await.stage, Stage::Profile);
        fixture.apply(Action::Back).await;
        fixture.apply(Action::Back).await;
        assert_eq!(fixture.step().await.stage, Stage::Welcome);
        fixture.apply(begin("nl", "nl")).await;
        fixture.apply(Action::Choose(Stage::New)).await;
        fixture.apply(Action::ProfileSelected).await;
        let step = fixture.step().await;
        assert_eq!(step.libraries.len(), 2);
        assert!(step
            .libraries
            .iter()
            .any(|row| row.name == "Series" && row.media_kind == 2 && row.path_count == 1));
        fixture.apply(Action::Finish).await;
        assert_eq!(app.list_local_libraries().await.unwrap().len(), 2);
        fixture.assert_no_programming().await;
    }

    #[tokio::test]
    async fn rejected_library_keeps_escaped_input_only_in_the_uncached_response() {
        let fixture = Fixture::new().await;
        let app = &fixture.state.application;
        fixture.choose(Stage::New).await;
        assert_eq!(app.load_ui_settings().await.unwrap().language, "nl");
        let revision = fixture.step().await.revision();
        for action in [
            fixture.library("Missing", 1, &[]),
            fixture.library("Bad kind", 8, &["movies"]),
            fixture.library("  ", 2, &["shows"]),
        ] {
            assert!(matches!(
                submit(app, revision, action).await,
                Err(ApplicationError::Validation { .. })
            ));
        }
        let invalid = serde_json::from_value(serde_json::json!({
            "intent": "library", "name": "Series", "media_kind": 2,
            "paths_text": "relative</textarea><script>\nsecond", "revision": revision
        }))
        .unwrap();
        let response =
            super::submit(super::State(fixture.state.clone()), super::Form(invalid)).await;
        assert_eq!(response.status(), super::StatusCode::BAD_REQUEST);
        assert_eq!(response.headers()[super::header::CACHE_CONTROL], "no-store");
        let body = axum::body::to_bytes(response.into_body(), 32_768)
            .await
            .unwrap();
        let html = std::str::from_utf8(&body).unwrap();
        assert!(html.contains(crate::admin::i18n::text(
            super::UiLanguage::Dutch,
            crate::admin::i18n::TextKey::SetupTitle
        )));
        assert!(html.contains("relative") && html.contains("second"));
        assert!(!html.contains("<script>"));
        assert!(app.list_admin_libraries().await.unwrap().is_empty());
    }
}
