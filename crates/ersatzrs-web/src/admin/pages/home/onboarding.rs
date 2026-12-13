//! The Home wizard is in-order SSR, including its loaded and failed states.
//! All changes go through native POST forms with a fixed return destination.

use ersatzrs_app::onboarding::{self, Review, Step};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::admin::{
    i18n::{supported_ui_language_options, tr, TextKey, UiLanguage},
    ui::primitives::{
        button::{btn_class, ButtonVariant, LinkButton},
        icon::{Icon, IconName},
        resource_state::admin_result_view,
    },
};
use crate::host::state::AppState;

use super::style;

const POST: &str = "/admin-api/onboarding";

pub(super) fn setup() -> impl IntoView {
    let state = use_context::<AppState>();
    let error = use_query_map().with_untracked(|params| params.get("setup-error"));
    Suspend::new(async move {
        let Some(state) = state else {
            return ().into_any();
        };
        let result = onboarding::current(&state.application)
            .await
            .map_err(|_| tr(TextKey::SetupLoadFailed));
        if matches!(result, Ok(Step::Hidden)) {
            return ().into_any();
        }
        admin_result_view(result, |step| wizard(step, error.as_deref()))
    })
}

fn wizard(step: Step, error: Option<&str>) -> AnyView {
    let notice = match error {
        Some("changed") => Some(TextKey::SetupChanged),
        Some("scan") => Some(TextKey::SetupScanFailed),
        Some("save") => Some(TextKey::SetupSaveFailed),
        _ => None,
    }
    .map(|key| view! { <p role="alert" class=style::alert>{tr(key)}</p> });
    let position = match &step {
        Step::Hidden => return ().into_any(),
        Step::Paused { .. } => {
            return view! {
                {notice}
                {simple_form("resume", TextKey::SetupResume)}
            }
            .into_any()
        }
        Step::Welcome { .. } => 1,
        Step::Library | Step::Scanning { .. } | Step::Scan { .. } => 2,
        Step::Review(_) => 3,
        Step::Building | Step::NeedsAttention | Step::Preview { .. } => 4,
        Step::Manual => 0,
    };
    let finish = matches!(step, Step::Preview { .. } | Step::Manual);
    let controls = if finish {
        simple_form("finish", TextKey::SetupFinish)
    } else {
        simple_form("pause", TextKey::SetupSkip)
    };
    view! {
        <section class=style::setup aria-labelledby="setup-title" data-first-channel=position>
            <header>
                <h2 id="setup-title"><Icon name=IconName::Tv/>{tr(TextKey::SetupTitle)}</h2>
                {controls}
            </header>
            {(position != 0).then(|| progress(position))}
            {notice}
            {content(step)}
        </section>
    }
    .into_any()
}

fn progress(position: usize) -> impl IntoView {
    let steps = [
        TextKey::Language,
        TextKey::Library,
        TextKey::Schedule,
        TextKey::Preview,
    ];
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

fn simple_form(intent: &'static str, key: TextKey) -> impl IntoView {
    view! {
        <form method="post" action=POST>
            <button type="submit" class=btn_class(ButtonVariant::Text) name="intent" value=intent>{tr(key)}</button>
        </form>
    }
}

fn content(step: Step) -> AnyView {
    match step {
        Step::Welcome { language } => welcome(language).into_any(),
        Step::Library => folder(tr(TextKey::Movies).to_owned(), String::new()).into_any(),
        Step::Scanning { name } => view! {
            <p role="status">{tr(TextKey::Scanning)}" "{name}</p>
            {refresh("/media/libraries", TextKey::Libraries)}
        }.into_any(),
        Step::Scan { library_id, name, failed, paths } => view! {
            <p><strong>{name}</strong></p>
            <p role="status">{tr(if failed { TextKey::ScanFailed } else { TextKey::SetupEmpty })}</p>
            <div>
                <a href=format!("/media/sources/local/{library_id}/edit#local-library-paths")>
                    {tr(TextKey::Edit)}" · "{tr(TextKey::LibraryPaths)}
                </a>
                {paths.into_iter().map(|path| view! { <p><code>{path}</code></p> }).collect_view()}
            </div>
            <form method="post" action=POST class=style::actions>
                <input type="hidden" name="library_id" value=library_id/>
                <button type="submit" name="intent" value="scan" class=btn_class(ButtonVariant::Secondary)>
                    {tr(TextKey::ScanLibrary)}
                </button>
                <a href="/media/libraries">{tr(TextKey::Libraries)}</a>
                <a href="/system/health">{tr(TextKey::HealthChecks)}</a>
            </form>
        }.into_any(),
        Step::Review(review) => review_form(review).into_any(),
        Step::Building => view! {
            <p role="status">{tr(TextKey::SetupBuilding)}</p>
            {refresh("/playouts", TextKey::Playouts)}
        }.into_any(),
        Step::NeedsAttention => view! {
            <p role="alert">{tr(TextKey::SetupWaiting)}</p>
            {refresh("/playouts", TextKey::Playouts)}
        }.into_any(),
        Step::Preview { channel_id, title } => view! {
            <p role="status">{tr(TextKey::NowPlaying)}" · "<strong>{title}</strong></p>
            <div class=style::actions>
                <LinkButton href=format!("/channels/{channel_id}/watch") variant=ButtonVariant::Secondary>{tr(TextKey::Watch)}</LinkButton>
                <a href="/iptv/channels.m3u">{tr(TextKey::M3u)}</a>
                <a href="/system/health">{tr(TextKey::HealthChecks)}</a>
            </div>
        }.into_any(),
        Step::Manual => view! {
            <p>{tr(TextKey::SetupManual)}</p>
            <div class=style::actions>
                <a href="/media/libraries">{tr(TextKey::Libraries)}</a>
                <a href="/schedules">{tr(TextKey::Schedule)}</a>
                <a href="/playouts">{tr(TextKey::Playouts)}</a>
            </div>
        }.into_any(),
        Step::Hidden | Step::Paused { .. } => ().into_any(),
    }
}

fn refresh(href: &'static str, key: TextKey) -> impl IntoView {
    view! {
        <div class=style::actions>
            <LinkButton href="/".to_owned() variant=ButtonVariant::Secondary>{tr(TextKey::Refresh)}</LinkButton>
            <a href=href>{tr(key)}</a>
            <a href="/system/health">{tr(TextKey::HealthChecks)}</a>
        </div>
    }
}

fn welcome(language: String) -> impl IntoView {
    let current = UiLanguage::from_config(&language).code();
    view! {
        <p>{tr(TextKey::SetupWelcome)}</p>
        <form method="post" action=POST class=style::fields>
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
        <details>
            <summary>{tr(TextKey::MediaSources)}</summary>
            <div class=style::actions>
                <a href="/media/sources/plex">"Plex"</a>
                <a href="/media/sources/jellyfin">"Jellyfin"</a>
                <a href="/media/sources/emby">"Emby"</a>
                <a href="/settings/addons">{tr(TextKey::Addons)}</a>
            </div>
        </details>
    }
}

fn folder(name: String, path: String) -> impl IntoView {
    view! {
        <p id="setup-folder-hint">{tr(TextKey::SetupFolder)}</p>
        <form method="post" action=POST class=style::fields>
            <label>
                {tr(TextKey::Name)}
                <input name="name" required maxlength="50" value=name/>
            </label>
            <label class=style::folder>
                {tr(TextKey::SetupPath)}
                <input name="path" required maxlength="4096" value=path aria-describedby="setup-folder-hint"
                    autocomplete="off" spellcheck="false"/>
            </label>
            <button type="submit" name="intent" value="library" class=btn_class(ButtonVariant::Secondary)>
                <Icon name=IconName::Folder/>{tr(TextKey::SetupScan)}
            </button>
        </form>
    }
}

/// Render the submitted values only in the direct, uncached response, like
/// the regular local library editor. No folder path goes into a redirect.
pub(crate) fn folder_error_document(
    language: UiLanguage,
    dark: bool,
    name: String,
    path: String,
    error: &ersatzrs_app::ApplicationError,
) -> String {
    let owner = Owner::new();
    owner.with(|| {
        provide_context(language);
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
                        <section class=style::setup data-first-channel="2" aria-labelledby="setup-title">
                            <header>
                                <h1 id="setup-title" class=style::page_home_title>{tr(TextKey::SetupTitle)}</h1>
                                {simple_form("pause", TextKey::SetupSkip)}
                            </header>
                            {progress(2)}
                            <p role="alert" class=style::alert>{message}</p>
                            {folder(name, path)}
                            <a href="/">"ErsatzRS"</a>
                        </section>
                    </main>
                </body>
            </html>
        }
        .to_html()
    })
}

fn review_form(review: Review) -> impl IntoView {
    let revision = review.revision();
    let submit_key = if review.schedule_id.is_some() {
        TextKey::SetupRetry
    } else {
        TextKey::SetupStart
    };
    view! {
        <dl class=style::facts>
            <div><dt>{tr(TextKey::Channel)}</dt><dd>{review.channel}</dd></div>
            <div><dt>{tr(TextKey::Library)}</dt><dd>{review.library}</dd></div>
            <div><dt>{tr(TextKey::Movies)}</dt><dd>{review.movie_count}</dd></div>
        </dl>
        <p>{review.sample.join(" · ")}</p>
        <p>{tr(TextKey::SetupReview)}</p>
        <form method="post" action=POST class=style::actions>
            <input type="hidden" name="revision" value=revision/>
            <button type="submit" class=btn_class(ButtonVariant::Secondary) name="intent" value="start">
                <Icon name=IconName::Play/>{tr(submit_key)}
            </button>
            <a href=format!("/media/movies?query=library_id%3A{}", review.library_id)>{tr(TextKey::Movies)}</a>
        </form>
    }
}
