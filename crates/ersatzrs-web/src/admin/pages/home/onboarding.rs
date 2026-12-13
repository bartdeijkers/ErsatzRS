//! In-order SSR and native forms. Home reads the records saved by the editors
//! on every visit. No browser storage or client copy of setup state is needed.
use ersatzrs_app::{
    onboarding::{self, Library, LibraryDraft, Stage, Step},
    queries::LibraryScanStatus,
};
use ersatzrs_core::repositories::RemoteMediaSourceKind;
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::admin::{
    i18n::{media_kind_label, supported_ui_language_options, tr, TextKey, UiLanguage},
    pages::media_sources::local::LocalLibraryFields,
    server_fns::media_sources::{LocalLibraryForm, LocalLibraryPath},
    ui::primitives::{
        button::{btn_class, ButtonVariant},
        icon::{Icon, IconName},
        resource_state::admin_result_view,
    },
};
use crate::host::{
    setup_profile::{self, ProfileError, ProfileLocation},
    state::AppState,
};

use super::{style, SetupDialog};

mod profile;
pub(crate) use profile::profile_document;

const POST: &str = "/admin-api/onboarding";

pub(super) fn setup() -> impl IntoView {
    let state = use_context::<AppState>();
    let error = use_query_map().with_untracked(|params| params.get("setup-error"));
    Suspend::new(async move {
        let Some(state) = state else {
            return ().into_any();
        };
        if setup_profile::pending(&state) {
            return profile::restart().into_any();
        }
        let result = onboarding::current(&state.application)
            .await
            .map_err(|_| tr(TextKey::SetupLoadFailed));
        if matches!(result, Ok(None)) {
            return simple_form(0, "open", TextKey::SetupOpen).into_any();
        }
        let location = if matches!(&result, Ok(Some(step)) if step.stage == Stage::Profile && !step.paused)
        {
            Some(setup_profile::inspect(&state, "").await)
        } else {
            None
        };
        admin_result_view(result, |step| {
            step.map(|step| wizard(step, error.as_deref(), location))
                .into_any()
        })
    })
}

/// Keep the return path visible across saves, discovery and library selection.
/// The rest of the shell incurs no additional database query.
pub(crate) fn setup_return_link() -> AnyView {
    let Some(parts) = use_context::<axum::http::request::Parts>() else {
        return ().into_any();
    };
    let path = parts.uri.path();
    let remote = path.starts_with("/media/sources/") && !path.starts_with("/media/sources/local");
    if !remote
        && !path.starts_with("/media/sources/local")
        && !path.starts_with("/graphics-elements")
        && !matches!(
            path,
            "/media/libraries" | "/system/health" | "/system/logs" | "/system/troubleshooting"
        )
    {
        return ().into_any();
    }
    let state = use_context::<AppState>();
    Suspend::new(async move {
        let Some(state) = state else {
            return ().into_any();
        };
        matches!(
            onboarding::show_return_link(&state.application).await,
            Ok(true)
        )
        .then(|| {
            view! {
                <a href="/" data-setup-return class=btn_class(ButtonVariant::Text)>
                    <Icon name=IconName::ChevronLeft/>{tr(TextKey::SetupReturn)}
                </a>
                {remote.then(|| view! { <noscript><p>{tr(TextKey::SetupProviderScript)}</p></noscript> })}
            }
        })
        .into_any()
    })
    .into_any()
}

fn wizard(
    step: Step,
    error: Option<&str>,
    location: Option<Result<ProfileLocation, ProfileError>>,
) -> AnyView {
    let notice = match error {
        Some("changed") => Some(TextKey::SetupChanged),
        Some("scan") => Some(TextKey::SetupScanFailed),
        Some("save") => Some(TextKey::SetupSaveFailed),
        _ => None,
    }
    .map(|key| view! { <p role="alert" class=style::alert>{tr(key)}</p> });
    let revision = step.revision();
    if step.paused {
        return view! {
            {notice}
            {simple_form(revision, "resume", TextKey::SetupResume)}
        }
        .into_any();
    }
    let stage = step.stage;
    let (position, content) = match stage {
        Stage::Welcome => (1, welcome(revision, step.language).into_any()),
        Stage::Choose => (2, choose(revision).into_any()),
        Stage::Profile => (
            3,
            profile::choice(
                revision,
                "",
                location.unwrap_or(Err(ProfileError::Unavailable)),
            )
            .into_any(),
        ),
        Stage::New => (4, sources(revision, step).into_any()),
        Stage::Import => (3, sources(revision, step).into_any()),
        Stage::Restore => (3, restore().into_any()),
    };
    view! {
        <SetupDialog>
            <div class=style::setup data-setup=position>
                <header>
                    <h2 id="setup-title" tabindex="-1">{tr(TextKey::SetupTitle)}</h2>
                    {simple_form(revision, "pause", TextKey::SetupSkip)}
                </header>
                {progress(position, matches!(stage, Stage::Profile | Stage::New))}
                {notice}
                {content}
                {(position > 1).then(|| view! {
                    <footer>
                        {simple_form(revision, "back", TextKey::Back)}
                        {matches!(stage, Stage::New | Stage::Import | Stage::Restore)
                            .then(|| simple_form(revision, "finish", TextKey::SetupFinish))}
                    </footer>
                })}
            </div>
        </SetupDialog>
    }
    .into_any()
}

fn progress(position: usize, new_install: bool) -> impl IntoView {
    let mut steps = vec![TextKey::Language, TextKey::SetupInstallation];
    if new_install {
        steps.extend([TextKey::SetupProfile, TextKey::MediaSources]);
    } else {
        steps.push(TextKey::SetupConfigure);
    }
    view! {
        <ol class=style::steps>
            {steps.into_iter().enumerate().map(|(index, key)| {
                let current = index + 1 == position;
                view! {
                    <li aria-current=current.then_some("step") data-complete=(index + 1 < position).to_string()>
                        <span>{index + 1}</span> {tr(key)}
                    </li>
                }
            }).collect_view()}
        </ol>
    }
}

fn simple_form(revision: u64, intent: &'static str, key: TextKey) -> impl IntoView {
    // Redirects preserve the fragment. Focus Resume only after pausing, not
    // every time the operator returns to Home with setup already paused.
    let action = if intent == "pause" {
        "/admin-api/onboarding#setup-resume"
    } else {
        POST
    };
    let variant = if intent == "finish" {
        ButtonVariant::Primary
    } else {
        ButtonVariant::Text
    };
    view! {
        <form method="post" action=action>
            <input type="hidden" name="revision" value=revision/>
            <button type="submit" class=btn_class(variant) name="intent" value=intent
                id=(intent == "resume").then_some("setup-resume")>{tr(key)}</button>
        </form>
    }
}

fn welcome(revision: u64, language: String) -> impl IntoView {
    let current = UiLanguage::from_config(&language).code();
    view! {
        <p>{tr(TextKey::SetupWelcome)}</p>
        <form method="post" action=POST class=style::fields>
            <input type="hidden" name="revision" value=revision/>
            <input type="hidden" name="previous_language" value=language/>
            <label>
                {tr(TextKey::Language)}
                <select name="language">
                    {supported_ui_language_options().into_iter().map(|language| {
                        let selected = language.value == current;
                        view! { <option value=language.value selected=selected>{language.label}</option> }
                    }).collect_view()}
                </select>
            </label>
            <button type="submit" class=btn_class(ButtonVariant::Secondary) name="intent" value="begin">
                {tr(TextKey::SetupBegin)}<Icon name=IconName::ChevronRight/>
            </button>
        </form>
    }
}

fn choose(revision: u64) -> impl IntoView {
    let choices = [
        ("new", TextKey::SetupNew, TextKey::SetupNewHint),
        ("import", TextKey::SetupImport, TextKey::SetupImportHint),
        ("restore", TextKey::SetupRestore, TextKey::SetupRestoreHint),
    ];
    view! {
        <form method="post" action=POST class=style::choices>
            <input type="hidden" name="revision" value=revision/>
            {choices.into_iter().map(|(intent, title, hint)| view! {
                <button type="submit" name="intent" value=intent>
                    <span><strong>{tr(title)}</strong>{tr(hint)}</span>
                    <Icon name=IconName::ChevronRight/>
                </button>
            }).collect_view()}
        </form>
    }
}

fn sources(revision: u64, step: Step) -> impl IntoView {
    let importing = step.stage == Stage::Import;
    view! {
        {importing.then(|| view! {
            <div class=style::instructions>
                <h3>{tr(TextKey::SetupImport)}</h3>
                <p>{tr(TextKey::SetupImportHelp)}</p>
                <a href="/graphics-elements/add">{tr(TextKey::Import)}" · "{tr(TextKey::GraphicsYaml)}</a>
            </div>
        })}
        <div class=style::sources>
            {folder(revision, LocalLibraryForm::new_defaults(""))}
            <section>
                <h3>{tr(TextKey::SetupRemote)}</h3>
                <p>{tr(TextKey::SetupRemoteHint)}</p>
                <noscript><p>{tr(TextKey::SetupProviderScript)}</p></noscript>
                <div class=style::providers>
                    {step.providers.into_iter().map(|(kind, count)| {
                        let href = match (kind, count) {
                            (RemoteMediaSourceKind::Emby, 0) => "/media/sources/emby/edit",
                            (RemoteMediaSourceKind::Emby, _) => "/media/sources/emby",
                            (RemoteMediaSourceKind::Jellyfin, 0) => "/media/sources/jellyfin/edit",
                            (RemoteMediaSourceKind::Jellyfin, _) => "/media/sources/jellyfin",
                            (RemoteMediaSourceKind::Plex, _) => "/media/sources/plex",
                        };
                        view! {
                            <a class=btn_class(ButtonVariant::Text) href=href>
                                {kind.provider_name()}{(count > 0).then(|| format!(" ({count})"))}
                                <Icon name=IconName::ChevronRight/>
                            </a>
                        }
                    }).collect_view()}
                </div>
            </section>
        </div>
        {(!step.libraries.is_empty()).then(|| view! {
            <section>
                <header>
                    <h3>{tr(TextKey::LocalLibraries)}</h3>
                    <div class=style::actions>
                        <a href="/">{tr(TextKey::Refresh)}</a>
                        <a href="/media/libraries">{tr(TextKey::Libraries)}</a>
                    </div>
                </header>
                <ul class=style::libraries>
                    {step.libraries.into_iter().map(|row| saved_library(revision, row)).collect_view()}
                </ul>
            </section>
        })}
    }
}

fn saved_library(revision: u64, row: Library) -> impl IntoView {
    let id = row.id;
    let status = match row.scan {
        LibraryScanStatus::Idle => None,
        LibraryScanStatus::Queued | LibraryScanStatus::Running => Some(TextKey::Scanning),
        LibraryScanStatus::Completed => Some(TextKey::Completed),
        LibraryScanStatus::Failed { .. } => Some(TextKey::ScanFailed),
    };
    let retry = !row.scanning();
    view! {
        <li>
            <div>
                <strong>{row.name}</strong>
                <p>{media_kind_label(i64::from(row.media_kind))}" · "{tr(TextKey::Paths)}" "{row.path_count}</p>
            </div>
            <div class=style::actions>
                {status.map(|key| view! { <span role="status">{tr(key)}</span> })}
                <a href=format!("/media/sources/local/{id}/edit#local-library-paths")>{tr(TextKey::Edit)}</a>
                {retry.then(|| view! {
                    <form method="post" action=POST>
                        <input type="hidden" name="revision" value=revision/>
                        <input type="hidden" name="library_id" value=id/>
                        <button type="submit" name="intent" value="scan" class=btn_class(ButtonVariant::Text)>
                            {tr(TextKey::ScanLibrary)}
                        </button>
                    </form>
                })}
            </div>
        </li>
    }
}

fn folder(revision: u64, initial: LocalLibraryForm) -> impl IntoView {
    view! {
        <form method="post" action=POST class=style::library>
            <input type="hidden" name="revision" value=revision/>
            <h3>{tr(TextKey::AddLibrary)}</h3>
            <p>{tr(TextKey::SetupFolder)}</p>
            <LocalLibraryFields initial_form=initial setup=true/>
            <button type="submit" name="intent" value="library" class=btn_class(ButtonVariant::Secondary)>
                <Icon name=IconName::Folder/>{tr(TextKey::SetupScan)}
            </button>
        </form>
    }
}

fn restore() -> impl IntoView {
    view! {
        <h3>{tr(TextKey::SetupRestore)}</h3>
        <p>{tr(TextKey::SetupRestoreHint)}</p>
        <ol class=style::instructions>
            <li>{tr(TextKey::SetupStop)}</li>
            <li>{tr(TextKey::SetupCopy)}</li>
            <li>{tr(TextKey::SetupRestart)}</li>
        </ol>
        <div class=style::actions>
            <a href="/system/health">{tr(TextKey::HealthChecks)}</a>
            <a href="/system/logs">{tr(TextKey::Logs)}</a>
            <a href="/system/troubleshooting">{tr(TextKey::Troubleshooting)}</a>
        </div>
    }
}

/// Keep rejected paths only in the direct, uncached response.
pub(crate) fn folder_error_document(
    language: UiLanguage,
    dark: bool,
    draft: LibraryDraft,
    revision: u64,
    new_install: bool,
    error: &ersatzrs_app::ApplicationError,
) -> String {
    setup_document(
        language,
        dark,
        revision,
        if new_install { 4 } else { 3 },
        new_install,
        || {
            let message = if matches!(
                error,
                ersatzrs_app::ApplicationError::Validation {
                    field: "library",
                    ..
                }
            ) {
                tr(TextKey::SetupInvalid).to_owned()
            } else {
                crate::admin::server_fns::media_sources::local_library_error_text(language, error)
            };
            let initial = LocalLibraryForm {
                id: 0,
                name: draft.name,
                media_kind: draft.media_kind,
                paths: vec![LocalLibraryPath {
                    id: 0,
                    path: draft.paths_text,
                }],
            };
            view! {
                <p role="alert" class=style::alert>{message}</p>
                {folder(revision, initial)}
                <a href="/">{tr(TextKey::SetupReturn)}</a>
            }
        },
    )
}

/// Render a native form response with the same theme, language and navigation.
fn setup_document<V: IntoView>(
    language: UiLanguage,
    dark: bool,
    revision: u64,
    position: usize,
    new_install: bool,
    content: impl FnOnce() -> V,
) -> String {
    let owner = Owner::new();
    owner.with(|| {
        provide_context(language);
        view! {
            <!DOCTYPE html>
            <html lang=language.code()>
                <head>
                    <meta charset="utf-8"/>
                    <meta name="viewport" content="width=device-width, initial-scale=1"/>
                    <title>{tr(TextKey::SetupTitle)}</title>
                    <link rel="stylesheet" href="/public/bundle.css"/>
                </head>
                <body data-theme=if dark { "dark" } else { "light" }>
                    <main class=style::page_home>
                        <section class=style::setup data-setup=position aria-labelledby="setup-title">
                            <header>
                                <h1 id="setup-title" class=style::page_home_title>{tr(TextKey::SetupTitle)}</h1>
                                {simple_form(revision, "pause", TextKey::SetupSkip)}
                            </header>
                            {progress(position, new_install)}
                            {content()}
                        </section>
                    </main>
                </body>
            </html>
        }.to_html()
    })
}
