use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::release_notes::ReleaseNotesCard;

#[cfg(feature = "ssr")]
mod onboarding;

#[cfg(feature = "ssr")]
pub(crate) use onboarding::folder_error_document;
#[cfg(feature = "ssr")]
use onboarding::setup;

// Home is server-rendered. There is no client-side copy of the wizard state.
#[cfg(not(feature = "ssr"))]
fn setup() {}

stylance::import_crate_style!(style, "src/admin/pages/home.module.css");

#[component]
pub fn HomePage() -> impl IntoView {
    view! {
        <div class=style::page_home>
            <h1 class=style::page_home_title>"ErsatzRS"</h1>
            <p class=style::page_home_subtitle>{tr(TextKey::HomeRunning)}</p>
            {setup()}
            <p>
                <a href="/channels" class=style::page_home_link>{format!("-> {}", tr(TextKey::Channels))}</a>
            </p>
            <ReleaseNotesCard/>
        </div>
    }
}
