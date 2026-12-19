//! Native forms beside the channel table. Preview data stays out of island props.
use ersatzrs_app::channel_packages::{PackageState, Report, Target};
use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant, CancelLink};
use crate::host::{channel_packages, state::AppState};

stylance::import_crate_style!(style, "src/admin/pages/channels/package.module.css");

mod items;
mod manage;
pub(crate) use manage::Management;

pub(crate) enum PackagePanel {
    Disabled,
    Upload,
    Preview(Box<PackagePreview>),
    Invalid,
    TooLarge,
    Stale,
    Conflict,
    Failed,
    Cancelled,
    Created(i64),
    Manage(Management, Vec<PackageState>),
    Items(Box<Report>, bool),
    ManageUnavailable,
}

pub(crate) struct PackagePreview {
    pub target: Target,
    pub token: String,
    pub sha256: String,
    pub package_id: String,
    pub name: String,
    pub logo_src: String,
    pub graphics: usize,
    pub feed: PackageOrigin,
}

pub(crate) enum PackageOrigin {
    Bundled(usize),
    /// Host only. Never render provider paths or query strings.
    Https(String),
}

pub(super) fn import_panel() -> impl IntoView {
    let code = use_query_map().with_untracked(|params| params.get("package"));
    code.map(|code| {
        let state = expect_context::<AppState>();
        Suspend::new(async move { channel_packages::panel(&state, &code).await.map(panel_view) })
    })
}

fn panel_view(panel: PackagePanel) -> impl IntoView {
    let heading = match &panel {
        PackagePanel::Preview(_) => TextKey::ChannelPackageReview,
        PackagePanel::Items(..) => TextKey::ChannelProgramming,
        PackagePanel::Manage(Management::Detach(_), _) => TextKey::ChannelPackageDetach,
        PackagePanel::Manage(..) | PackagePanel::ManageUnavailable => TextKey::ChannelPackageManage,
        _ => TextKey::ChannelPackageImport,
    };
    let body = match panel {
        PackagePanel::Manage(view, rows) => manage::panel(view, rows),
        PackagePanel::Items(report, retried) => items::panel(*report, retried).into_any(),
        PackagePanel::ManageUnavailable => manage::unavailable().into_any(),
        PackagePanel::Disabled => view! {
            <div class=style::actions data-testid="channel-package-gate">
                <p>{tr(TextKey::UnknownSourcesRequired)}</p>
                <a class=btn_class(ButtonVariant::Secondary) href="/settings/addons?view=sources">
                    {tr(TextKey::UnknownSources)}
                </a>
                <CancelLink href="/channels"/>
            </div>
        }
        .into_any(),
        PackagePanel::Preview(preview) => preview_view(*preview).into_any(),
        PackagePanel::Created(id) => view! {
            <div class=style::actions>
                <p role="status">{tr(TextKey::ChannelPackageCreated)}</p>
                {items::link(id)}
                <a class=btn_class(ButtonVariant::Primary) data-testid="channel-package-created"
                    href=format!("/channels/{id}")>
                    {tr(TextKey::EditChannel)}
                </a>
                <a class=btn_class(ButtonVariant::Text) href="/channels">{tr(TextKey::Close)}</a>
            </div>
        }
        .into_any(),
        PackagePanel::Cancelled => view! {
            <div class=style::actions>
                <p role="status">{tr(TextKey::ChannelPackageCancelled)}</p>
                <a class=btn_class(ButtonVariant::Text) href="/channels">{tr(TextKey::Close)}</a>
            </div>
        }
        .into_any(),
        PackagePanel::Upload => upload_view(None).into_any(),
        PackagePanel::Invalid => upload_view(Some(TextKey::ChannelPackageInvalid)).into_any(),
        PackagePanel::TooLarge => upload_view(Some(TextKey::ChannelPackageTooLarge)).into_any(),
        PackagePanel::Stale => upload_view(Some(TextKey::ChannelPackageStale)).into_any(),
        PackagePanel::Conflict => upload_view(Some(TextKey::ChannelPackageConflict)).into_any(),
        PackagePanel::Failed => upload_view(Some(TextKey::ChannelPackageFailed)).into_any(),
    };
    view! {
        <section class=style::panel id="channel-package" tabindex="-1" aria-labelledby="package-heading">
            <h2 id="package-heading">{tr(heading)}</h2>
            {body}
        </section>
    }
}

fn upload_view(error: Option<TextKey>) -> impl IntoView {
    view! {
        <form method="post" action="/admin-api/channels/packages/preview"
            enctype="multipart/form-data" data-testid="channel-package-upload">
            {error.map(|key| view! {
                <p class=style::error role="alert" data-testid="channel-package-error">{tr(key)}</p>
            })}
            <p id="package-help" class=style::hint>{tr(TextKey::ChannelPackageHelp)}</p>
            <div class=style::actions>
                <label for="package-file">{tr(TextKey::ChannelPackageFile)}</label>
                <input id="package-file" name="package" type="file" accept=".zip,application/zip"
                    aria-describedby="package-help" required/>
                <button class=btn_class(ButtonVariant::Primary) type="submit">
                    {tr(TextKey::Preview)}
                </button>
                <CancelLink href="/channels"/>
            </div>
        </form>
    }
}

fn preview_view(preview: PackagePreview) -> impl IntoView {
    let (source, origin) = match preview.feed {
        PackageOrigin::Bundled(count) => (TextKey::ChannelPackageBundled, count.to_string()),
        PackageOrigin::Https(host) => (TextKey::ChannelPackageHost, host),
    };
    let (explanation, confirm) = match preview.target {
        Target::Replace(target) => (
            view! {
                <p data-testid="channel-package-replacement">
                    <strong><bdi>{target.name}</bdi></strong>
                    " " {tr(TextKey::ChannelPackageReplaceScope)}
                </p>
            }
            .into_any(),
            TextKey::ChannelPackageReplace,
        ),
        Target::Duplicate => (
            view! { <p>{tr(TextKey::ChannelPackageConflict)}</p> }.into_any(),
            TextKey::Back,
        ),
        Target::Create => (
            view! { <p>{tr(TextKey::ChannelPackageScope)}</p> }.into_any(),
            TextKey::ChannelPackageCreate,
        ),
    };
    view! {
        <div data-testid="channel-package-preview">
            <div class=style::summary>
                <img class=style::logo src=preview.logo_src alt="" width="64" height="64"/>
                <div>
                    <h3 dir="auto">{preview.name}</h3>
                    <code>{preview.package_id}</code>
                </div>
                <dl>
                    <div><dt>{tr(source)}</dt><dd>{origin}</dd></div>
                    <div><dt>{tr(TextKey::GraphicsElements)}</dt><dd>{preview.graphics}</dd></div>
                    <div><dt>"SHA-256"</dt><dd><code>{preview.sha256.clone()}</code></dd></div>
                </dl>
            </div>
            <div id="package-scope">{explanation}</div>
            <div class=style::actions>
                <form method="post" action="/admin-api/channels/packages/confirm">
                    <input type="hidden" name="token" value=preview.token.clone()/>
                    <input type="hidden" name="sha256" value=preview.sha256/>
                    <button class=btn_class(ButtonVariant::Primary) type="submit"
                        aria-describedby="package-scope" data-testid="channel-package-confirm">
                        {tr(confirm)}
                    </button>
                </form>
                <form method="post" action="/admin-api/channels/packages/cancel">
                    <input type="hidden" name="token" value=preview.token/>
                    <button class=btn_class(ButtonVariant::Text) type="submit"
                        data-testid="channel-package-cancel">
                        {tr(TextKey::Cancel)}
                    </button>
                </form>
            </div>
        </div>
    }
}
