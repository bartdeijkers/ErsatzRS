#![allow(clippy::too_many_lines)]
use leptos::prelude::*;
use leptos_meta::provide_meta_context;
use leptos_router::components::Router;

#[cfg(not(target_arch = "wasm32"))]
use crate::admin::hydration::AdminHydrationScripts;
use crate::admin::i18n::provide_i18n_context;
#[cfg(not(target_arch = "wasm32"))]
use crate::admin::i18n::UiLanguage;
use crate::admin::layout::AppShell;
#[cfg(not(target_arch = "wasm32"))]
use crate::admin::layout::NavStateHeadScript;
use crate::admin::routes::AdminRoutes;
use crate::admin::ui::primitives::toast::provide_toast_store;
#[cfg(not(target_arch = "wasm32"))]
use crate::host::assets::resolve_hydration_pkg_dir;
#[cfg(not(target_arch = "wasm32"))]
use crate::host::state::AppState;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();
    provide_toast_store();
    provide_i18n_context();

    view! {
        <Router>
            <AppShell>
                <AdminRoutes/>
            </AppShell>
        </Router>
    }
}

#[allow(clippy::needless_pass_by_value)] // signature dictated by leptos_axum
#[cfg(not(target_arch = "wasm32"))]
pub fn shell(options: LeptosOptions, app_state: AppState) -> impl IntoView {
    let hydration_assets_available = resolve_hydration_pkg_dir(&options).is_some();
    let language = crate::admin::i18n::load_language_initial_for_state(&app_state);

    let title = if use_context::<axum::http::request::Parts>()
        .is_some_and(|parts| parts.uri.path() == "/system/health")
    {
        format!(
            "{} | ErsatzRS",
            crate::admin::i18n::text(language, crate::admin::i18n::TextKey::HealthChecks)
        )
    } else {
        "ErsatzRS".to_owned()
    };

    // The streaming renderer appends a marker to dynamic text. In a title
    // that marker would be visible, so emit escaped RCDATA directly.
    let title = title.replace('&', "&amp;").replace('<', "&lt;");

    view! {
        <!DOCTYPE html>
        <html lang=language.code()>
            <head>
                <meta charset="UTF-8"/>
                <meta name="viewport" content="width=device-width, initial-scale=1.0"/>
                <meta name="color-scheme" content="dark light"/>
                <title inner_html=title></title>
                <NavStateHeadScript/>
                <link rel="stylesheet" href="/public/bundle.css"/>
                <script type="module" src="/public/channel-preview.js"></script>
                <script type="module" src="/public/troubleshooting-preview.js"></script>
                <script type="module" src="/public/pagination-auto-apply.js"></script>
                <script type="module" src="/public/teletext-atlas.js"></script>
                <script type="module" src="/public/jukebox-drag.js"></script>
                <script type="module" src="/public/teletext-guide-theme.js"></script>
                {hydration_assets_available.then(|| {
                    view! { <AdminHydrationScripts options=options.clone()/> }
                })}
            </head>
            <body>
                <AppWithState app_state=app_state/>
            </body>
        </html>
    }
}

#[component]
#[cfg(not(target_arch = "wasm32"))]
fn AppWithState(app_state: AppState) -> impl IntoView {
    let language = crate::admin::i18n::load_language_initial_for_state(&app_state);
    provide_context(app_state);
    provide_context::<UiLanguage>(language);
    view! { <App/> }
}
