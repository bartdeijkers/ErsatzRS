use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::release_notes::ReleaseNotesCard;
use crate::admin::ui::primitives::{
    button::LinkButton,
    icon::{Icon, IconName},
};

#[cfg(feature = "ssr")]
mod onboarding;

#[cfg(feature = "ssr")]
use onboarding::setup;
#[cfg(feature = "ssr")]
pub(crate) use onboarding::{folder_error_document, profile_document, setup_return_link};

// Home is server-rendered. There is no client-side copy of the wizard state.
#[cfg(not(feature = "ssr"))]
fn setup() {}

#[cfg(not(feature = "ssr"))]
pub(crate) fn setup_return_link() {}

stylance::import_crate_style!(style, "src/admin/pages/home.module.css");

/// Hydrate only the native dialog. Its children are already resolved SSR
/// forms and remain usable if scripts or the WASM bundle are unavailable.
#[island]
fn SetupDialog(children: Children) -> impl IntoView {
    let panel = NodeRef::<leptos::html::Dialog>::new();
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        use wasm_bindgen::JsCast;

        let Some(dialog) = panel.get() else { return };
        // A user may already be filling the SSR form on a slow connection.
        let previous = document()
            .active_element()
            .filter(|element| dialog.contains(Some(element)));
        // showModal requires a closed dialog. Promote the same node in one
        // turn so that browser focus management takes over without a redraw.
        dialog.set_open(false);
        if dialog.show_modal().is_err() {
            dialog.set_open(true);
        }
        let target = previous.or_else(|| dialog.query_selector("#setup-title").ok().flatten());
        if let Some(target) =
            target.and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = target.focus();
        }
    });
    let pause = move |event: leptos::web_sys::Event| {
        event.prevent_default();
        #[cfg(target_arch = "wasm32")]
        {
            use wasm_bindgen::JsCast;
            if let Some(button) = panel
                .get_untracked()
                .and_then(|dialog| {
                    dialog
                        .query_selector("button[value='pause']")
                        .ok()
                        .flatten()
                })
                .and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok())
            {
                button.click();
            }
        }
    };
    view! {
        <dialog node_ref=panel class=style::setup_dialog open
            aria-labelledby="setup-title" on:cancel=pause>
            {children()}
        </dialog>
    }
}

#[component]
pub fn HomePage() -> impl IntoView {
    view! {
        <div class=style::page_home data-stitch-surface>
            <div class=style::intro>
                <header>
                    <h1>"ErsatzRS"</h1>
                    <p>{tr(TextKey::HomeRunning)}</p>
                </header>
                {setup()}
                <LinkButton href="/channels".to_owned()>
                    <Icon name=IconName::ChevronRight/>{tr(TextKey::Channels)}
                </LinkButton>
            </div>
            <ReleaseNotesCard/>
        </div>
    }
}
