//! Optional server setup on Home (ADR 0149). Persist navigation only. The
//! library and provider editors remain the source of truth for saved media.
use crate::{
    commands::{RequestLibraryScan, RequestScanOutcome, SetAdminSetting},
    queries::{GetLibraryScanStatus, LibraryScanStatus},
    ApplicationError, ApplicationServices, Result,
};
use ersatzrs_core::repositories::{
    LocalLibraryAdmin, LocalLibraryPathAdmin, RemoteMediaSourceKind,
};
use ersatzrs_domain::{EntityId, CONFIG_KEY_FIRST_CHANNEL_SETUP, CONFIG_KEY_PAGES_LANGUAGE};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Stage {
    Welcome,
    Choose,
    Profile,
    New,
    Import,
    Restore,
}

impl Stage {
    const fn code(self) -> &'static str {
        match self {
            Self::Welcome => "language",
            Self::Choose => "choose",
            Self::Profile => "profile",
            Self::New => "new",
            Self::Import => "import",
            Self::Restore => "restore",
        }
    }

    fn from_setting(value: &str) -> Option<(Self, bool)> {
        // Older versions used "active"/"later" after language selection.
        match value {
            "welcome" => return Some((Self::Welcome, false)),
            "paused" => return Some((Self::Welcome, true)),
            "later" => return Some((Self::Choose, true)),
            "active" => return Some((Self::Choose, false)),
            _ => {}
        }
        let paused = value.strip_prefix("paused:");
        [
            Self::Welcome,
            Self::Choose,
            Self::Profile,
            Self::New,
            Self::Import,
            Self::Restore,
        ]
        .into_iter()
        .find(|stage| stage.code() == paused.unwrap_or(value))
        .map(|stage| (stage, paused.is_some()))
    }

    const fn sources(self) -> bool {
        matches!(self, Self::New | Self::Import)
    }
}

/// The shared shell only needs the navigation preference on linked pages.
pub async fn show_return_link(app: &ApplicationServices) -> Result<bool> {
    Ok(matches!(
        app.get_optional_setting(CONFIG_KEY_FIRST_CHANNEL_SETUP)
            .await?
            .as_deref(),
        Some("new" | "import" | "restore")
    ))
}

#[derive(Debug)]
pub struct Library {
    pub id: EntityId,
    pub name: String,
    pub media_kind: i32,
    pub path_count: u64,
    pub scan: LibraryScanStatus,
}

impl Library {
    #[must_use]
    pub const fn scanning(&self) -> bool {
        matches!(
            self.scan,
            LibraryScanStatus::Queued | LibraryScanStatus::Running
        )
    }
}

#[derive(Debug)]
pub struct Step {
    pub stage: Stage,
    pub paused: bool,
    pub language: String,
    pub libraries: Vec<Library>,
    pub providers: Vec<(RemoteMediaSourceKind, usize)>,
}

impl Step {
    /// Detect stale submissions across tabs without invalidating the form when
    /// a scan completes while the user is entering the next library.
    #[must_use]
    pub fn revision(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        (self.stage, self.paused, &self.language).hash(&mut hasher);
        for library in &self.libraries {
            (
                library.id,
                &library.name,
                library.media_kind,
                library.path_count,
            )
                .hash(&mut hasher);
        }
        hasher.finish()
    }
}

/// Only a genuine first run offers setup automatically. Once explicitly
/// started, setup can be resumed even after a visit to a regular editor.
pub async fn current(app: &ApplicationServices) -> Result<Option<Step>> {
    let preference = app
        .get_optional_setting(CONFIG_KEY_FIRST_CHANNEL_SETUP)
        .await?;
    let Some((stage, paused)) = preference.as_deref().and_then(Stage::from_setting) else {
        return Ok(None);
    };
    if preference.as_deref() == Some("welcome")
        && (app.count_channels(true).await? > 0 || !app.list_admin_libraries().await?.is_empty())
    {
        return Ok(None);
    }
    let mut step = Step {
        stage,
        paused,
        language: app.load_ui_settings().await?.language,
        libraries: Vec::new(),
        providers: Vec::new(),
    };
    if stage.sources() && !paused {
        for row in app.list_local_libraries().await? {
            if !row.managed_by_addon {
                step.libraries.push(Library {
                    id: row.id,
                    name: row.name,
                    media_kind: row.media_kind,
                    path_count: row.path_count,
                    scan: app.library_scan_status(GetLibraryScanStatus::new(row.id)),
                });
            }
        }
        for kind in RemoteMediaSourceKind::ALL {
            step.providers
                .push((kind, app.list_remote_sources(kind).await?.len()));
        }
    }
    Ok(Some(step))
}

#[derive(Clone, Debug)]
pub struct LibraryDraft {
    pub name: String,
    pub media_kind: i32,
    pub paths_text: String,
}

#[derive(Debug)]
pub enum Action {
    Open,
    Begin {
        language: Option<String>,
    },
    Pause,
    Resume,
    Back,
    Choose(Stage),
    /// Only the host can validate and activate an installation profile.
    ProfileSelected,
    Finish,
    Library(LibraryDraft),
    Scan {
        library_id: EntityId,
    },
}

fn preference(value: impl Into<String>) -> SetAdminSetting {
    SetAdminSetting {
        key: CONFIG_KEY_FIRST_CHANNEL_SETUP,
        value: value.into(),
    }
}

/// Apply a single step. The host serializes setup posts. Editor operations are
/// explicit and additive, so navigating back never rolls back saved libraries.
pub async fn submit(app: &ApplicationServices, revision: u64, action: Action) -> Result<()> {
    let conflict = || ApplicationError::Conflict("Setup changed".to_owned());
    let Some(step) = current(app).await? else {
        return if matches!(action, Action::Open) && revision == 0 {
            app.set_admin_setting(preference(Stage::Welcome.code()))
                .await
        } else {
            Err(conflict())
        };
    };
    if step.revision() != revision || step.paused != matches!(action, Action::Resume) {
        return Err(conflict());
    }
    let target = match (step.stage, action) {
        (Stage::Welcome, Action::Begin { language }) => {
            let mut settings = vec![preference(Stage::Choose.code())];
            if let Some(value) = language {
                settings.push(SetAdminSetting {
                    key: CONFIG_KEY_PAGES_LANGUAGE,
                    value,
                });
            }
            return app.set_admin_settings(settings).await;
        }
        (stage, Action::Pause) => preference(format!("paused:{}", stage.code())),
        (stage, Action::Resume) => preference(stage.code()),
        (Stage::Choose, Action::Back) => preference(Stage::Welcome.code()),
        (Stage::Choose, Action::Choose(Stage::New)) | (Stage::New, Action::Back) => {
            preference(Stage::Profile.code())
        }
        (Stage::Profile, Action::ProfileSelected) => preference(Stage::New.code()),
        (Stage::Choose, Action::Choose(stage @ (Stage::Import | Stage::Restore))) => {
            preference(stage.code())
        }
        (Stage::Profile | Stage::Import | Stage::Restore, Action::Back) => {
            preference(Stage::Choose.code())
        }
        (Stage::New | Stage::Import | Stage::Restore, Action::Finish) => preference("done"),
        (stage, Action::Library(draft)) if stage.sources() => return add_library(app, draft).await,
        (stage, Action::Scan { library_id })
            if stage.sources()
                && step
                    .libraries
                    .iter()
                    .any(|row| row.id == library_id && !row.scanning()) =>
        {
            return scan(app, library_id).await;
        }
        _ => return Err(conflict()),
    };
    app.set_admin_setting(target).await
}

async fn add_library(app: &ApplicationServices, draft: LibraryDraft) -> Result<()> {
    let paths = draft
        .paths_text
        .lines()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| LocalLibraryPathAdmin {
            id: 0,
            path: path.to_owned(),
        })
        .collect::<Vec<_>>();
    if draft.name.trim().is_empty()
        || draft.name.trim().chars().count() > 50
        || paths.is_empty()
        || paths.iter().any(|row| row.path.len() > 4096)
        || !(1..=7).contains(&draft.media_kind)
    {
        return Err(ApplicationError::Validation {
            field: "library",
            message: "Invalid library name, media kind or path".to_owned(),
        });
    }
    let id = app
        .save_local_library(LocalLibraryAdmin {
            id: 0,
            name: draft.name,
            media_kind: draft.media_kind,
            paths,
        })
        .await?;
    scan(app, id).await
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
