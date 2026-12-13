//! Native POST/redirect for Home. Paths and provider errors stay out of URLs.

use axum::{
    extract::{Form, State},
    http::{header, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use ersatzrs_app::{
    onboarding::{self, Action},
    ApplicationError,
};
use serde::Deserialize;

use crate::{
    admin::i18n::{supported_ui_language_options, UiLanguage},
    host::state::AppState,
};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Intent {
    Begin,
    Pause,
    Resume,
    Finish,
    Library,
    Scan,
    Start,
}

#[derive(Deserialize)]
pub struct SetupForm {
    intent: Intent,
    previous_language: Option<String>,
    language: Option<String>,
    name: Option<String>,
    path: Option<String>,
    library_id: Option<i64>,
    revision: Option<u64>,
}

impl SetupForm {
    fn into_action(self) -> Option<Action> {
        Some(match self.intent {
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
                    previous_language,
                    language: changed.then_some(language),
                }
            }
            Intent::Pause => Action::Pause,
            Intent::Resume => Action::Resume,
            Intent::Finish => Action::Finish,
            Intent::Library => Action::Library {
                name: self.name?,
                path: self.path?,
            },
            Intent::Scan => Action::Scan {
                library_id: self.library_id?,
            },
            Intent::Start => Action::Start {
                revision: self.revision?,
            },
        })
    }
}

/// Admit one short setup command per host. Scans and builds run in their usual
/// queues after admission. Concurrent clicks fail fast and re-read Home.
pub async fn submit(State(state): State<AppState>, Form(form): Form<SetupForm>) -> Response {
    static SUBMIT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let Some(action) = form.into_action() else {
        return Redirect::to("/?setup-error=changed").into_response();
    };
    let Ok(_guard) = SUBMIT.try_lock() else {
        return Redirect::to("/?setup-error=changed").into_response();
    };
    let draft = match &action {
        Action::Library { name, path } => Some((name.clone(), path.clone())),
        _ => None,
    };
    let location = match onboarding::submit(&state.application, action).await {
        Ok(()) => "/",
        Err(ApplicationError::Conflict(_)) => "/?setup-error=changed",
        Err(error @ ApplicationError::Validation { .. }) if draft.is_some() => {
            if let (Some((name, path)), Ok(settings)) =
                (draft, state.application.load_ui_settings().await)
            {
                let html = crate::admin::pages::home::folder_error_document(
                    UiLanguage::from_config(&settings.language),
                    settings.is_dark_mode,
                    name,
                    path,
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

#[cfg(test)]
mod tests {
    use super::SetupForm;
    use crate::host::state::{AppState, SystemStartup};
    use ersatzrs_app::{
        commands::{ScanWorkRequest, SetAdminSetting},
        onboarding::{current, submit, Action, Review, Step},
        ApplicationError,
    };
    use ersatzrs_core::{
        repositories::{
            ChannelRepository, FfmpegProfileRepository, PlayoutCreateAdmin, PlayoutRepository,
            RepositoryError,
        },
        scheduling::PlayoutBuildRequest,
    };
    use ersatzrs_domain::{
        Channel, FFmpegProfile, CONFIG_KEY_FIRST_CHANNEL_SETUP, CONFIG_KEY_PAGES_LANGUAGE,
    };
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
            sqlx::query(r#"INSERT INTO "Resolution" ("Id","Name","Width","Height") VALUES (1,'Synthetic',1920,1080)"#)
                .execute(&pool).await.unwrap();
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
            state
                .repositories
                .ffmpeg_profile
                .upsert(&FFmpegProfile {
                    id: 163,
                    name: "Synthetic".into(),
                    resolution_id: 1,
                    ..Default::default()
                })
                .await
                .unwrap();
            state
                .repositories
                .channel
                .upsert(&Channel {
                    id: 163,
                    number: "163".into(),
                    name: "Synthetic".into(),
                    ffmpeg_profile_id: 163,
                    is_enabled: true,
                    ..Default::default()
                })
                .await
                .unwrap();
            Self {
                state,
                builds,
                scans,
                folder: tempfile::tempdir().unwrap(),
            }
        }

        fn library(&self) -> Action {
            Action::Library {
                name: "Films".to_owned(),
                path: self.folder.path().to_str().unwrap().to_owned(),
            }
        }

        async fn review(&mut self) -> Review {
            let app = &self.state.application;
            submit(app, begin("en-us", "nl")).await.unwrap();
            submit(app, self.library()).await.unwrap();
            let scan = self.scans.try_recv().unwrap();
            let guard = app
                .operations()
                .scan_activity()
                .start_guard(scan.operation_id)
                .unwrap();
            let pool = &self.state.pool;
            sqlx::query(r#"INSERT INTO "MediaItem" ("Id","LibraryPathId","State") SELECT 10, "Id", 0 FROM "LibraryPath""#)
                .execute(pool).await.unwrap();
            sqlx::query(r#"INSERT INTO "Movie" ("Id") VALUES (10)"#)
                .execute(pool)
                .await
                .unwrap();
            sqlx::query(r#"INSERT INTO "MovieMetadata" ("Id","DateAdded","DateUpdated","MetadataKind","MovieId","Title")
                VALUES (100,'2026-05-22T00:00:00Z','2026-05-22T00:00:00Z',0,10,'Example Movie')"#)
                .execute(pool).await.unwrap();
            sqlx::query(r#"UPDATE "Library" SET "LastScan" = datetime('now')"#)
                .execute(pool)
                .await
                .unwrap();
            guard.complete();
            let Step::Review(review) = current(app).await.unwrap() else {
                panic!("expected confirmation")
            };
            assert_eq!(review.sample, ["Example Movie"]);
            assert_eq!(review.channel_id, 163);
            assert!(review.schedule_id.is_none());
            assert_eq!(app.count_playouts().await.unwrap(), 0);
            review
        }
    }

    fn begin(previous: &str, language: &str) -> Action {
        let form: SetupForm = serde_json::from_value(serde_json::json!({
            "intent": "begin", "previous_language": previous, "language": language
        }))
        .unwrap();
        form.into_action().unwrap()
    }

    fn start(review: &Review) -> Action {
        let form: SetupForm = serde_json::from_value(serde_json::json!({
            "intent": "start", "revision": review.revision()
        }))
        .unwrap();
        form.into_action().unwrap()
    }

    #[tokio::test]
    async fn skip_and_resume_respect_language_edits_and_absent_setup_on_existing_installations() {
        let fixture = Fixture::new().await;
        let app = &fixture.state.application;
        assert!(matches!(current(app).await.unwrap(), Step::Welcome { .. }));
        submit(app, Action::Pause).await.unwrap();
        assert!(matches!(
            current(app).await.unwrap(),
            Step::Paused { started: false }
        ));
        submit(app, Action::Resume).await.unwrap();
        app.set_admin_setting(SetAdminSetting {
            key: CONFIG_KEY_PAGES_LANGUAGE,
            value: "nl-nl".into(),
        })
        .await
        .unwrap();
        assert!(matches!(
            submit(app, begin("en-us", "de-de")).await,
            Err(ApplicationError::Conflict(_))
        ));
        submit(app, begin("nl-nl", "nl")).await.unwrap();
        submit(app, Action::Pause).await.unwrap();
        submit(app, Action::Resume).await.unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Library));
        assert_eq!(app.load_ui_settings().await.unwrap().language, "nl-nl");
        sqlx::query(r#"DELETE FROM "ConfigElement" WHERE "Key" = ?"#)
            .bind(CONFIG_KEY_FIRST_CHANNEL_SETUP)
            .execute(&fixture.state.pool)
            .await
            .unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Hidden));
        assert!(submit(app, fixture.library()).await.is_err());
        assert!(app.list_admin_libraries().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn duplicate_folder_submission_and_failed_scans_do_not_create_more_libraries() {
        let mut fixture = Fixture::new().await;
        let app = &fixture.state.application;
        submit(app, begin("en-us", "nl")).await.unwrap();
        assert_eq!(app.load_ui_settings().await.unwrap().language, "nl");
        let invalid = serde_json::from_value(serde_json::json!({
            "intent": "library", "name": "Films", "path": "relative<script>"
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
        assert!(html.contains("relative"));
        assert!(!html.contains("<script>"));
        assert!(app.list_admin_libraries().await.unwrap().is_empty());
        submit(app, fixture.library()).await.unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Scanning { .. }));
        assert!(submit(app, fixture.library()).await.is_err());
        let scan = fixture.scans.try_recv().unwrap();
        assert!(fixture.scans.try_recv().is_err());
        let registry = app.operations().scan_activity();
        registry
            .start_guard(scan.operation_id)
            .unwrap()
            .fail("synthetic");
        let Step::Scan {
            failed: true,
            library_id,
            paths,
            ..
        } = current(app).await.unwrap()
        else {
            panic!("expected retry")
        };
        assert_eq!(paths.len(), 1);
        assert_eq!(std::path::Path::new(&paths[0]), fixture.folder.path());
        submit(app, Action::Scan { library_id }).await.unwrap();
        let scan = fixture.scans.try_recv().unwrap();
        registry.start_guard(scan.operation_id).unwrap().complete();
        assert!(matches!(
            current(app).await.unwrap(),
            Step::Scan { failed: false, .. }
        ));
        assert_eq!(app.list_local_libraries().await.unwrap().len(), 1);
        assert_eq!(app.count_playouts().await.unwrap(), 0);
    }

    #[tokio::test]
    async fn review_samples_three_titles_and_counts_the_same_primary_movies_as_the_schedule() {
        let mut fixture = Fixture::new().await;
        let before = fixture.review().await;
        let app = &fixture.state.application;
        let pool = &fixture.state.pool;
        for (id, kind) in [(11_i64, 0), (12, 0), (13, 0), (14, 1), (15, 2)] {
            sqlx::query(
                r#"INSERT INTO "MediaItem" ("Id","LibraryPathId","State","ContentKind")
                SELECT ?, "Id", 0, ? FROM "LibraryPath""#,
            )
            .bind(id)
            .bind(kind)
            .execute(pool)
            .await
            .unwrap();
            sqlx::query(r#"INSERT INTO "Movie" ("Id") VALUES (?)"#)
                .bind(id)
                .execute(pool)
                .await
                .unwrap();
            sqlx::query(r#"INSERT INTO "MovieMetadata" ("DateAdded","DateUpdated","MetadataKind","MovieId","Title")
                VALUES ('2026-05-22T00:00:00Z','2026-05-22T00:00:00Z',0,?,?)"#)
                .bind(id).bind(format!("Sample {id}")).execute(pool).await.unwrap();
        }
        let Step::Review(review) = current(app).await.unwrap() else {
            panic!("expected review")
        };
        let hits = app
            .admin_search_documents(&format!("type:movie AND library_id:{}", review.library_id))
            .await
            .unwrap();
        assert_eq!(review.sample, ["Example Movie", "Sample 11", "Sample 12"]);
        assert_eq!(review.movie_count, 4);
        assert_eq!(hits.len(), 4);
        assert!(matches!(
            submit(app, start(&before)).await,
            Err(ApplicationError::Conflict(_))
        ));
        sqlx::query(r#"UPDATE "Library" SET "LastScan" = NULL"#)
            .execute(pool)
            .await
            .unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Scan { .. }));
    }

    #[tokio::test]
    async fn only_current_confirmation_creates_a_single_playout_and_preview_requires_a_programme() {
        let mut fixture = Fixture::new().await;
        let review = fixture.review().await;
        let app = &fixture.state.application;
        let mut stale = review.clone();
        stale.channel = "Renamed".to_owned();
        assert!(matches!(
            submit(app, start(&stale)).await,
            Err(ApplicationError::Conflict(_))
        ));
        submit(app, start(&review)).await.unwrap();
        assert!(matches!(
            submit(app, start(&review)).await,
            Err(ApplicationError::Conflict(_))
        ));
        let request = fixture.builds.try_recv().unwrap();
        assert!(fixture.builds.try_recv().is_err());
        assert!(matches!(current(app).await.unwrap(), Step::Building));
        let (rows, total) = app
            .ports()
            .program_schedules()
            .list_admin("", 0, 2)
            .await
            .unwrap();
        assert_eq!(total, 1);
        let items = app.list_schedule_items(rows[0].id).await.unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].search_query,
            Some(format!("type:movie AND library_id:{}", review.library_id))
        );
        let duplicate = fixture
            .state
            .repositories
            .playout
            .create_admin(&PlayoutCreateAdmin {
                channel_id: review.channel_id,
                schedule_kind: 1,
                program_schedule_id: Some(rows[0].id),
                schedule_file: String::new(),
                seed: 1,
            })
            .await;
        assert!(matches!(duplicate, Err(RepositoryError::Conflict(_))));
        assert_eq!(app.count_playouts().await.unwrap(), 1);
        app.operations()
            .playout_activity()
            .finish(request.playout_id);
        assert!(matches!(current(app).await.unwrap(), Step::NeedsAttention));
        sqlx::query(r#"INSERT INTO "PlayoutItem" ("Id","DisableWatermarks","FillerKind","Finish","GuideGroup",
            "InPoint","MediaItemId","OutPoint","PlayoutId","Start")
            VALUES (1,0,0,datetime('now','+5 minutes'),0,'00:00:00',10,'00:10:00',?,datetime('now','-5 minutes'))"#)
            .bind(request.playout_id).execute(&fixture.state.pool).await.unwrap();
        assert!(
            matches!(current(app).await.unwrap(), Step::Preview { channel_id: 163, title } if title == "Example Movie")
        );
        submit(app, Action::Finish).await.unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Hidden));
    }

    #[tokio::test]
    async fn failed_item_rolls_back_and_failed_build_reuses_only_an_unchanged_schedule() {
        let mut fixture = Fixture::new().await;
        let review = fixture.review().await;
        let app = &fixture.state.application;
        let pool = &fixture.state.pool;
        sqlx::query(
            r#"CREATE TRIGGER RejectItem BEFORE INSERT ON "ProgramScheduleItem"
            BEGIN SELECT RAISE(ABORT, 'synthetic'); END"#,
        )
        .execute(pool)
        .await
        .unwrap();
        assert!(submit(app, start(&review)).await.is_err());
        assert_eq!(
            app.ports()
                .program_schedules()
                .list_admin("", 0, 2)
                .await
                .unwrap()
                .1,
            0
        );
        sqlx::query("DROP TRIGGER RejectItem")
            .execute(pool)
            .await
            .unwrap();
        drop(fixture.builds);
        assert!(submit(app, start(&review)).await.is_err());
        let Step::Review(retry) = current(app).await.unwrap() else {
            panic!("expected build retry")
        };
        assert!(retry.schedule_id.is_some());
        assert_ne!(retry.revision(), review.revision());
        assert!(submit(app, start(&retry)).await.is_err());
        assert_eq!(
            app.ports()
                .program_schedules()
                .list_admin("", 0, 2)
                .await
                .unwrap()
                .1,
            1
        );
        assert_eq!(app.count_playouts().await.unwrap(), 0);
        sqlx::query(r#"UPDATE "ProgramScheduleItem" SET "CustomTitle" = 'Edited'"#)
            .execute(pool)
            .await
            .unwrap();
        assert!(matches!(current(app).await.unwrap(), Step::Manual));
        assert!(matches!(
            submit(app, start(&retry)).await,
            Err(ApplicationError::Conflict(_))
        ));
    }
}
