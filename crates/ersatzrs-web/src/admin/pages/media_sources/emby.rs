use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::admin::i18n::{
    delete_failed, media_source_error_message, no_media_source_configured,
    provider_connection_title, save_failed, tr, TextKey,
};
use crate::admin::server_fns::media_sources::{
    delete_emby_source, get_emby_connection, list_emby_sources, save_emby_connection,
    ConnectionForm, RemoteSourceRow,
};
use crate::admin::ui::primitives::dialog::DeleteDialog;
use crate::admin::ui::primitives::resource_state::{
    admin_loading_resource_view, admin_result_view,
};
use crate::admin::ui::primitives::toast::{load_or_notify, use_toast, ToastSeverity};

use super::{
    remote_editors::{self, Provider},
    style,
};

#[cfg(target_arch = "wasm32")]
fn set_browser_location(path: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(path);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_browser_location(_path: &str) {}

// ─── Sources list ─────────────────────────────────────────────────────────────

#[component]
pub fn EmbySourcesPage() -> impl IntoView {
    let initial = Resource::new_blocking(|| (), |()| list_emby_sources());

    view! {
        <Suspense fallback=admin_loading_resource_view>
            {move || {
                initial.get().map(|result| admin_result_view(result, |initial_rows| {
                    view! { <EmbySourcesIsland initial_rows=initial_rows/> }.into_any()
                }))
            }}
        </Suspense>
    }
}

#[island]
fn EmbySourcesIsland(initial_rows: Vec<RemoteSourceRow>) -> impl IntoView {
    let current_rows = RwSignal::new(initial_rows);
    let load_toast = use_toast();
    let rows: LocalResource<Vec<RemoteSourceRow>> =
        LocalResource::new(
            move || async move { load_or_notify(list_emby_sources().await, load_toast) },
        );
    Effect::new(move |_| {
        if let Some(next_rows) = rows.get() {
            current_rows.set(next_rows);
        }
    });

    let delete_action = Action::new(|id: &i64| delete_emby_source(*id));
    let delete_target: RwSignal<Option<RemoteSourceRow>> = RwSignal::new(None);
    let delete_open = RwSignal::new(false);

    Effect::new(move |_| match delete_action.value().get() {
        Some(Ok(())) => {
            rows.refetch();
            delete_open.set(false);
        }
        // A failed delete must stay visible: the dialog closes and the
        // localized reason is reported instead of being dropped.
        Some(Err(error)) => {
            load_toast.push(
                delete_failed(media_source_error_message(error)),
                ToastSeverity::Error,
            );
            delete_open.set(false);
        }
        None => {}
    });

    view! {
        <div class=style::page>
            <div class=style::toolbar>
                <h1 class=style::page_title>"Emby"</h1>
                <div class=style::toolbar_actions>
                    <a href="/media/sources/emby/edit" class=style::btn_primary>
                        {tr(TextKey::ConfigureConnection)}
                    </a>
                </div>
            </div>

            <Suspense fallback=|| view! { <p class=style::cell_muted>{tr(TextKey::Loading)}</p> }>
                {move || {
                    let list = current_rows.get();
                    let show_sources = !list.is_empty();
                    view! {
                        <p
                            class=style::cell_muted
                            style:display=move || if show_sources { "none" } else { "" }
                        >
                            {no_media_source_configured("Emby")}
                        </p>
                        <table
                            style:display=move || if show_sources { "" } else { "none" }
                            style="width:100%;border-collapse:collapse"
                        >
                            <thead>
                                <tr>
                                    <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Name)}</th>
                                    <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Address)}</th>
                                    <th/>
                                </tr>
                            </thead>
                            <tbody>
                                {list.into_iter().map(|r| {
                                    let id = r.id;
                                    let r_clone = r.clone();
                                    view! {
                                        <tr>
                                            <td style="padding:0.5rem;font-size:0.875rem">{r.name.clone()}</td>
                                            <td style="padding:0.5rem;font-size:0.875rem" class=style::cell_muted>{r.address.clone()}</td>
                                            <td style="padding:0.5rem;text-align:right">
                                                <div class=style::row_actions>
                                                    <a href=format!("/media/sources/emby/{id}/libraries") class=style::row_btn>{tr(TextKey::Libraries)}</a>
                                                    <a href=format!("/media/sources/emby/{id}/paths") class=style::row_btn>{tr(TextKey::Paths)}</a>
                                                    <a href="/media/sources/emby/edit" class=style::row_btn>{tr(TextKey::Edit)}</a>
                                                    <button
                                                        class=style::row_btn_del
                                                        on:click=move |_| {
                                                            delete_target.set(Some(r_clone.clone()));
                                                            delete_open.set(true);
                                                        }
                                                    >{tr(TextKey::Delete)}</button>
                                                </div>
                                            </td>
                                        </tr>
                                    }
                                }).collect::<Vec<_>>()}
                            </tbody>
                        </table>
                    }
                }}
            </Suspense>

            <DeleteDialog
                dialog_id="emby-source-delete-dialog"
                open=delete_open
                entity_name=Signal::derive(move || {
                    delete_target.get().map_or_default(|r| r.name.clone())
                })
                on_confirm=Callback::new(move |confirmed: bool| {
                    if let Some(r) = delete_target.get_untracked() {
                        if confirmed { delete_action.dispatch(r.id); }
                        else { delete_open.set(false); }
                    } else {
                        delete_open.set(false);
                    }
                })
            />
        </div>
    }
}

// ─── Connection editor ────────────────────────────────────────────────────────

#[component]
pub fn EmbyConnectionPage() -> impl IntoView {
    let initial = Resource::new_blocking(|| (), |()| get_emby_connection());

    view! {
        <Suspense fallback=admin_loading_resource_view>
            {move || {
                initial.get().map(|result| admin_result_view(result, |initial_form| {
                    view! { <EmbyConnectionEditorIsland initial_form=initial_form/> }.into_any()
                }))
            }}
        </Suspense>
    }
}

#[island]
fn EmbyConnectionEditorIsland(initial_form: ConnectionForm) -> impl IntoView {
    view! { <EmbyConnectionEditorForm initial_form=initial_form/> }
}

#[component]
fn EmbyConnectionEditorForm(initial_form: ConnectionForm) -> impl IntoView {
    let source_id = initial_form.source_id;
    let address = RwSignal::new(initial_form.address);
    let api_key = RwSignal::new(initial_form.api_key);
    let err: RwSignal<Option<String>> = RwSignal::new(None);
    let saving = RwSignal::new(false);

    let save_action = Action::new(move |form: &ConnectionForm| {
        let form = form.clone();
        async move { save_emby_connection(form).await }
    });

    Effect::new(move |_| match save_action.value().get() {
        Some(Ok(_)) => {
            saving.set(false);
            set_browser_location("/media/sources/emby");
        }
        Some(Err(e)) => {
            saving.set(false);
            err.set(Some(save_failed(media_source_error_message(e))));
        }
        None => {}
    });

    let on_save = move |_| {
        let a = address.get_untracked().trim().to_string();
        if a.is_empty() {
            err.set(Some(tr(TextKey::AddressRequired).to_owned()));
            return;
        }
        err.set(None);
        saving.set(true);
        save_action.dispatch(ConnectionForm {
            source_id,
            address: a,
            api_key: api_key.get_untracked(),
        });
    };

    view! {
        <div class=style::page>
            <div class=style::toolbar>
                <div>
                    <a href="/media/sources/emby" class=style::back_link>"← Emby"</a>
                    <h1 class=style::page_title>{provider_connection_title("Emby")}</h1>
                </div>
                <div class=style::toolbar_actions>
                    <button
                        class=style::btn_primary
                        on:click=on_save
                        disabled=move || saving.get()
                    >
                        {move || if saving.get() { tr(TextKey::Saving) } else { tr(TextKey::Save) }}
                    </button>
                </div>
            </div>

            <div class=style::editor_form>
                <div class=style::form_row>
                    <label class=style::form_label>{tr(TextKey::ServerAddress)}</label>
                    <input
                        class=style::form_input
                        type="url"
                        placeholder="http://emby:8096"
                        prop:value=move || address.get()
                        on:input=move |e| address.set(event_target_value(&e))
                    />
                </div>
                <div class=style::form_row>
                    <label class=style::form_label>{tr(TextKey::ApiKey)}</label>
                    <input
                        class=style::form_input
                        type="password"
                        prop:value=move || api_key.get()
                        on:input=move |e| api_key.set(event_target_value(&e))
                    />
                </div>
                <span
                    class=style::form_error
                    style:display=move || if err.get().is_some() { "" } else { "none" }
                >
                    {move || err.get().unwrap_or_default()}
                </span>
            </div>
        </div>
    }
}

// ─── Libraries editor ─────────────────────────────────────────────────────────

#[component]
pub fn EmbyLibrariesPage() -> impl IntoView {
    let params = use_params_map();
    let source_id = params.with(|p| p.get("id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0));
    view! { <EmbyLibrariesIsland source_id=source_id/> }
}

#[island]
fn EmbyLibrariesIsland(source_id: i64) -> impl IntoView {
    remote_editors::libraries(Provider::Emby, source_id)
}

// ─── Path replacements editor ─────────────────────────────────────────────────

#[component]
pub fn EmbyPathsPage() -> impl IntoView {
    let params = use_params_map();
    let source_id = params.with(|p| p.get("id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0));
    view! { <EmbyPathsIsland source_id=source_id/> }
}

#[island]
fn EmbyPathsIsland(source_id: i64) -> impl IntoView {
    remote_editors::paths(Provider::Emby, source_id)
}
