//! Native modal keeps Tab navigation inside the side panel and restores the opener.
use leptos::{html, prelude::*};

use super::{editor, group_icon, review, style, State, Step, Work};
use crate::admin::i18n::{tr, TextKey as T};
use crate::admin::server_fns::element_groups::group_filename;
use crate::admin::ui::primitives::{
    icon::{Icon, IconName},
    table::list_style,
};

pub(super) fn focus(id: &'static str) {
    #[cfg(target_arch = "wasm32")]
    {
        use wasm_bindgen::JsCast;
        if let Some(target) = document()
            .get_element_by_id(id)
            .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
        {
            let _ = target.focus();
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = id;
}

#[cfg(target_arch = "wasm32")]
fn bind(dialog: NodeRef<html::Dialog>, state: State) {
    Effect::new(move |_| {
        let Some(panel) = dialog.get() else { return };
        if state.step.get() == Step::Closed {
            if panel.open() {
                panel.close();
                if document().active_element() == document().body().map(Into::into) {
                    focus("gquery");
                }
            }
        } else {
            if !panel.open() {
                let _ = panel.show_modal();
            }
            if let Some(body) = document().get_element_by_id("group-body") {
                body.set_scroll_top(0);
            }
            focus("group-title");
        }
    });
    Effect::new(move |_| {
        if state.receipt.with(Option::is_some) {
            request_animation_frame(|| focus("feedback"));
        }
    });
}

pub(super) fn panel(state: State) -> impl IntoView {
    let dialog = NodeRef::<html::Dialog>::new();
    #[cfg(target_arch = "wasm32")]
    bind(dialog, state);
    let cancel = move || state.leave(Step::Closed);
    let title = move || {
        tr(match state.step.get() {
            Step::Edit if state.original.with(|g| g.id == 0) => T::ElementGroupAdd,
            Step::Edit => T::ElementGroupEdit,
            Step::Link => T::ElementGroupLinkChannels,
            Step::Review => T::ElementGroupReview,
            Step::Delete => T::ConfirmDelete,
            Step::Export => T::ElementGroupExportTitle,
            Step::Closed => T::ElementGroups,
        })
    };
    // Mount the controls once per open panel. Back and review updates keep
    // the same inputs, their search values, and the active conflict selector.
    let open = Memo::new(move |_| state.step.get() != Step::Closed);
    view! {
        <dialog id="gpanel" class=style::drawer node_ref=dialog aria-labelledby="group-title"
            on:cancel=move |ev: leptos::web_sys::Event| { ev.prevent_default(); cancel(); }>
            <header class=style::heading>
                <h2 tabindex="-1" id="group-title">{title}</h2>
                <button class=style::clear aria-label=tr(T::Close) type="button"
                    disabled=move || state.work.get()==Work::Saving on:click=move |_| cancel()>
                    <Icon name=IconName::Close/>
                </button>
            </header>
            <div class=style::body id="group-body">
                {move || open.get().then_some(()).map(|()| body(state))}
            </div>
            <div role="alert" class=style::error tabindex="-1"
                hidden=move || state.error.with(String::is_empty)>{move || state.error.get()}</div>
            {footer(state)}
        </dialog>
    }
}

fn body(state: State) -> impl IntoView {
    let origin = state.origin.get_value();
    let editing = move || matches!(state.step.get(), Step::Edit | Step::Delete);
    view! {
        <div class=style::identity hidden=editing>
            {group_icon()}
            <div>
                <h3>{move || state.draft.with(|g|g.name.clone())}</h3>
                <p>{move || state.draft.with(editor::summary)}</p>
            </div>
        </div>
        <div hidden=move || state.step.get()==Step::Delete>{editor::missing_files(state)}</div>
        <div class=style::sections hidden=move || state.step.get()!=Step::Delete>
            <p>{state.original.with_untracked(|g| tr(T::AreYouSureDelete).replace("{name}",&g.name))}</p>
            <p>{tr(T::ElementGroupKeepItems)}</p>
        </div>
        <fieldset disabled=move || state.work.get()!=Work::Idle hidden=move || state.step.get()!=origin>
            {match origin {
                Step::Edit => editor::elements(state).into_any(),
                Step::Link => editor::channels(state).into_any(),
                _ => editor::export(state).into_any(),
            }}
        </fieldset>
        <div class=style::sections hidden=move || state.step.get()!=Step::Review>
            {review::contents(state)}
        </div>
    }
}

fn footer(state: State) -> impl IntoView {
    let reviewing = move || state.step.get() == Step::Review;
    let returnable = move || reviewing() || state.step.get() == Step::Delete;
    let direct =
        move || state.step.get() == Step::Edit && state.original.with(|g| g.channels.is_empty());
    let busy = move || state.work.get() != Work::Idle;
    let blocked = move || state.download.with(Option::is_none);
    view! {
        <footer class=style::footer>
            <span role="status" hidden=move || !busy()>{tr(T::Loading)}</span>
            <button type="button" class=style::button disabled=move || state.work.get()==Work::Saving
                data-action=move || if returnable() {"back"} else {"cancel"}
                on:click=move |_| state.leave(if matches!(state.step.get_untracked(),Step::Review | Step::Delete) {
                    state.origin.get_value()
                } else {Step::Closed})>
                {move || tr(if returnable() {T::Back} else {T::Cancel})}
            </button>
            <button type="button" class=list_style::primary data-action=move || if direct() {"save"} else {"preview"}
                hidden=move || !matches!(state.step.get(),Step::Edit | Step::Link)
                disabled=busy on:click=move |_| state.review()>
                <span hidden=direct><Icon name=IconName::ChevronRight/></span>
                {move || tr(if direct() { T::ElementGroupSave } else { T::ElementGroupReview })}
            </button>
            <button type="button" class=list_style::primary data-action="apply"
                hidden=move || !reviewing()
                disabled=move || busy() || state.review.with(|r| !r.ready || r.blocked)
                on:click=move |_| state.apply()>
                <Icon name=IconName::Check/>{tr(T::Apply)}
            </button>
            <button type="button" class=style::danger data-action="confirm-delete"
                hidden=move || state.step.get()!=Step::Delete disabled=busy on:click=move |_| state.delete()>
                {tr(T::ConfirmDelete)}
            </button>
            <a class=list_style::primary href=move || state.download.get()
                download=move || state.original.with(group_filename) data-action="download"
                hidden=move || state.step.get()!=Step::Export || blocked()>
                <Icon name=IconName::Download/>{tr(T::ElementGroupDownload)}
            </a>
            <button type="button" class=list_style::primary disabled
                hidden=move || state.step.get()!=Step::Export || !blocked()>
                <Icon name=IconName::Download/>{tr(T::ElementGroupDownload)}
            </button>
        </footer>
    }
}
