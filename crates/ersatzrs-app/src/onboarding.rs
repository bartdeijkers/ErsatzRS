//! First-channel setup for a newly initialized server (ADR 0149).
//! Only the prompt preference is persisted. Re-read the actual library, scan,
//! schedule and programme state on every visit and before every submission.

use crate::{
    commands::{self, CreatePlayout, RequestLibraryScan, RequestScanOutcome, SetAdminSetting},
    queries::{self, GetChannelWatch, GetLibraryScanStatus, LibraryScanStatus, ListChannels},
    ApplicationError, ApplicationServices, Result,
};
use ersatzrs_core::repositories::{
    LocalLibraryAdmin, LocalLibraryPathAdmin, ScheduleAdminForm, ScheduleItemAdmin,
};
use ersatzrs_domain::{EntityId, CONFIG_KEY_FIRST_CHANNEL_SETUP, CONFIG_KEY_PAGES_LANGUAGE};
use ersatzrs_time::Utc;
use std::hash::{DefaultHasher, Hash, Hasher};

/// The channel and library pairing visible on the confirmation page.
#[derive(Clone, Debug, Hash)]
pub struct Review {
    pub channel_id: EntityId,
    pub channel: String,
    pub library_id: EntityId,
    pub library: String,
    pub movie_count: u64,
    pub sample: Vec<String>,
    pub schedule_id: Option<EntityId>,
}

impl Review {
    /// Optimistic concurrency check for a stale tab, never an authorization token.
    #[must_use]
    pub fn revision(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        self.hash(&mut hasher);
        hasher.finish()
    }
}

/// The current step is derived from the server, never from a browser step number.
#[derive(Clone, Debug)]
pub enum Step {
    Hidden,
    Welcome {
        language: String,
    },
    Paused {
        started: bool,
    },
    Library,
    Scanning {
        name: String,
    },
    Scan {
        library_id: EntityId,
        name: String,
        failed: bool,
        paths: Vec<String>,
    },
    Review(Review),
    Building,
    NeedsAttention,
    Preview {
        channel_id: EntityId,
        title: String,
    },
    Manual,
}

// Keep the template and its retry comparison together. Include every persisted
// editor field so manual changes, even to a filler or a title, require handoff.
fn schedule(name: &str, id: EntityId) -> ScheduleAdminForm {
    ScheduleAdminForm {
        id,
        name: name.to_owned(),
        keep_multi_part_episodes_together: true,
        ..Default::default()
    }
}

fn movie_item(name: &str, library_id: EntityId, id: EntityId) -> ScheduleItemAdmin {
    const DYNAMIC: i32 = 1;
    const SEARCH_QUERY: i32 = 9;
    const SHUFFLE: i32 = 3;
    const FLOOD: i32 = 1;
    ScheduleItemAdmin {
        id,
        start_type: DYNAMIC,
        collection_type: SEARCH_QUERY,
        search_title: Some(name.to_owned()),
        search_query: Some(format!("type:movie AND library_id:{library_id}")),
        collection_name: name.to_owned(),
        playback_order: SHUFFLE,
        playout_mode: FLOOD,
        multiple_count: "1".to_owned(),
        duration_hours: 1,
        ..Default::default()
    }
}

/// Resolve setup from the same projections the library, playout and preview pages use.
pub async fn current(app: &ApplicationServices) -> Result<Step> {
    let preference =
        queries::get_optional_setting(CONFIG_KEY_FIRST_CHANNEL_SETUP, app.ports().admin_settings())
            .await?;
    match preference.as_deref() {
        Some("welcome" | "paused") => {
            if !unconfigured(app).await? {
                return Ok(Step::Hidden);
            }
            if preference.as_deref() == Some("paused") {
                return Ok(Step::Paused { started: false });
            }
            return Ok(Step::Welcome {
                language: app.load_ui_settings().await?.language,
            });
        }
        Some("later") => return Ok(Step::Paused { started: true }),
        Some("active") => {}
        _ => return Ok(Step::Hidden),
    }
    let channels = app
        .list_channels(ListChannels {
            show_disabled: true,
            page: 0,
            page_size: 2,
        })
        .await?;
    let [channel] = channels.as_slice() else {
        return Ok(Step::Manual);
    };
    if !channel.is_enabled {
        return Ok(Step::Manual);
    }
    if channel.playout_count > 0 {
        return preview(app, channel.id).await;
    }
    let libraries = app.list_local_libraries().await?;
    if app.list_admin_libraries().await?.len() != libraries.len() {
        return Ok(Step::Manual);
    }
    let (schedules, _) = app.ports().program_schedules().list_admin("", 0, 2).await?;
    let library = match libraries.as_slice() {
        [] if schedules.is_empty() => return Ok(Step::Library),
        [library] if library.media_kind == 1 && !library.managed_by_addon => library,
        _ => return Ok(Step::Manual),
    };
    let status = app.library_scan_status(GetLibraryScanStatus::new(library.id));
    if matches!(
        status,
        LibraryScanStatus::Queued | LibraryScanStatus::Running
    ) {
        return Ok(Step::Scanning {
            name: library.name.clone(),
        });
    }
    let failed = matches!(status, LibraryScanStatus::Failed { .. });
    let (movie_count, sample) = app
        .ports()
        .media_sources()
        .preview_primary_movies_admin(library.id)
        .await?;
    if failed || movie_count == 0 {
        let Some(details) = app.get_local_library(library.id).await? else {
            return Ok(Step::Manual);
        };
        return Ok(Step::Scan {
            library_id: library.id,
            name: library.name.clone(),
            failed,
            paths: details.paths.into_iter().map(|row| row.path).collect(),
        });
    }
    // A failed build-queue admission can leave the verified schedule in place.
    // Reuse it only after a new review. Never replace a schedule or its items.
    let schedule_id = match schedules.as_slice() {
        [] => None,
        [row] if app.get_schedule(row.id).await? == Some(schedule(&library.name, row.id)) => {
            let items = app.list_schedule_items(row.id).await?;
            match items.as_slice() {
                [item] if *item == movie_item(&library.name, library.id, item.id) => Some(row.id),
                _ => return Ok(Step::Manual),
            }
        }
        _ => return Ok(Step::Manual),
    };
    Ok(Step::Review(Review {
        channel_id: channel.id,
        channel: format!("{} · {}", channel.number, channel.name),
        library_id: library.id,
        library: library.name.clone(),
        movie_count,
        sample,
        schedule_id,
    }))
}

async fn unconfigured(app: &ApplicationServices) -> Result<bool> {
    if app.count_playouts().await? > 0
        || !app.list_admin_libraries().await?.is_empty()
        || app.count_channels(true).await? != 1
        || app.count_channels(false).await? != 1
    {
        return Ok(false);
    }
    let (_, total) = app.ports().program_schedules().list_admin("", 0, 1).await?;
    Ok(total == 0)
}

async fn preview(app: &ApplicationServices, channel_id: EntityId) -> Result<Step> {
    let now = Utc::now();
    let Some(watch) = app
        .get_channel_watch(GetChannelWatch {
            channel_id,
            now,
            history_minutes: 0,
            horizon_minutes: 1,
        })
        .await?
    else {
        return Ok(Step::NeedsAttention);
    };
    let Some(id) = watch.playout_id else {
        return Ok(Step::NeedsAttention);
    };
    let activity = app.operations().playout_activity();
    if activity.queued_playouts().contains(&id) || activity.building_playouts().contains(&id) {
        return Ok(Step::Building);
    }
    if let Some(programme) = watch
        .programmes
        .into_iter()
        .find(|row| !row.is_gap && row.start <= now && now < row.finish)
    {
        return Ok(Step::Preview {
            channel_id,
            title: programme.title,
        });
    }
    Ok(Step::NeedsAttention)
}

/// Library and schedule selections are rechecked against the current step
/// before making changes. Only the server supplies the schedule template.
#[derive(Debug)]
pub enum Action {
    Begin {
        previous_language: String,
        language: Option<String>,
    },
    Pause,
    Resume,
    Finish,
    Library {
        name: String,
        path: String,
    },
    Scan {
        library_id: EntityId,
    },
    Start {
        revision: u64,
    },
}

/// Apply a single step. The caller serializes setup submissions on the host.
/// A queued scan or build still needs a fresh projection to establish success.
pub async fn submit(app: &ApplicationServices, action: Action) -> Result<()> {
    let step = current(app).await?;
    let preference = |value: &str| SetAdminSetting {
        key: CONFIG_KEY_FIRST_CHANNEL_SETUP,
        value: value.to_owned(),
    };
    match (step, action) {
        (
            Step::Welcome { language: current },
            Action::Begin {
                previous_language,
                language,
            },
        ) if previous_language == current => {
            let mut settings = vec![preference("active")];
            if let Some(value) = language {
                settings.push(SetAdminSetting {
                    key: CONFIG_KEY_PAGES_LANGUAGE,
                    value,
                });
            }
            app.set_admin_settings(settings).await
        }
        (Step::Paused { started }, Action::Resume) => {
            app.set_admin_setting(preference(if started { "active" } else { "welcome" }))
                .await
        }
        (Step::Preview { .. } | Step::Manual, Action::Finish) => {
            app.set_admin_setting(preference("done")).await
        }
        (Step::Hidden | Step::Paused { .. }, _) => Err(stale()),
        (Step::Welcome { .. }, Action::Pause) => app.set_admin_setting(preference("paused")).await,
        (_, Action::Pause) => app.set_admin_setting(preference("later")).await,
        (Step::Library, Action::Library { name, path }) => {
            if name.trim().is_empty() || name.trim().chars().count() > 50 || path.len() > 4096 {
                return Err(ApplicationError::Validation {
                    field: "library",
                    message: "Invalid library name or path".to_owned(),
                });
            }
            let id = app
                .save_local_library(LocalLibraryAdmin {
                    id: 0,
                    name,
                    media_kind: 1,
                    paths: vec![LocalLibraryPathAdmin { id: 0, path }],
                })
                .await?;
            scan(app, id).await
        }
        (
            Step::Scan { library_id, .. },
            Action::Scan {
                library_id: submitted,
            },
        ) if library_id == submitted => scan(app, library_id).await,
        (Step::Review(review), Action::Start { revision }) if review.revision() == revision => {
            let id = if let Some(id) = review.schedule_id {
                id
            } else {
                commands::create_first_schedule(
                    schedule(&review.library, 0),
                    movie_item(&review.library, review.library_id, 0),
                    app.ports().program_schedules(),
                )
                .await?
            };
            app.create_playout(CreatePlayout {
                kind: "classic".to_owned(),
                channel_id: review.channel_id,
                program_schedule_id: Some(id),
                schedule_file: String::new(),
            })
            .await?;
            Ok(())
        }
        _ => Err(stale()),
    }
}

fn stale() -> ApplicationError {
    ApplicationError::Conflict("Setup changed".to_owned())
}

async fn scan(app: &ApplicationServices, id: EntityId) -> Result<()> {
    match app
        .request_library_scan(RequestLibraryScan::new(id, false))
        .await
    {
        RequestScanOutcome::Accepted { .. } => Ok(()),
        RequestScanOutcome::Rejected(_) | RequestScanOutcome::Unavailable { .. } => {
            Err(ApplicationError::Unavailable {
                operation: "scan",
                message: "Scan was not queued".to_owned(),
            })
        }
    }
}
