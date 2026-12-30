use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::admin::i18n::{
    delete_failed, media_source_error_message, provider_connection_title, save_failed, tr, TextKey,
};
use crate::admin::server_fns::media_sources::{
    delete_jellyfin_source, get_jellyfin_connection, list_jellyfin_sources,
    save_jellyfin_connection, ConnectionForm, PathReplacementRow, RemoteSourceRow,
};
use crate::admin::ui::primitives::dialog::DeleteDialog;
use crate::admin::ui::primitives::icon::{icon_style, IconName};
use crate::admin::ui::primitives::page_header::PageHeader;
use crate::admin::ui::primitives::resource_state::{
    admin_loading_resource_view, admin_result_view,
};
use crate::admin::ui::primitives::row_actions::{RowActionButton, RowActionLink, RowIcon};
use crate::admin::ui::primitives::table::{list_style, style as table_style, CompleteTable};
use crate::admin::ui::primitives::toast::{load_failed_message, use_toast, ToastSeverity};

use super::{
    remote_editors::{self, Provider},
    style,
};

stylance::import_crate_style!(source, "src/admin/pages/media_sources/jellyfin.module.css");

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
pub fn JellyfinSourcesPage() -> impl IntoView {
    let initial = Resource::new_blocking(|| (), |()| list_jellyfin_sources());

    view! {
        <div class=list_style::overview data-stitch-surface data-asset-list>
            <Suspense fallback=admin_loading_resource_view>
                {move || {
                    initial.get().map(|result| admin_result_view(result, |initial_rows| {
                        view! { <JellyfinSourcesIsland initial_rows=initial_rows/> }.into_any()
                    }))
                }}
            </Suspense>
        </div>
    }
}

#[island]
fn JellyfinSourcesIsland(initial_rows: Vec<RemoteSourceRow>) -> impl IntoView {
    #[cfg(target_arch = "wasm32")]
    crate::admin::i18n::provide_i18n_context();
    let current_rows = RwSignal::new(initial_rows);
    let load_toast = use_toast();
    let load_error = RwSignal::new(String::new());
    let rows = LocalResource::new(list_jellyfin_sources);
    Effect::new(move |_| match rows.get() {
        Some(Ok(next)) => {
            current_rows.set(next);
            load_error.set(String::new());
        }
        Some(Err(error)) => load_error.set(load_failed_message(error)),
        None => {}
    });

    let delete_action = Action::new(|id: &i64| delete_jellyfin_source(*id));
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
        <div class=list_style::panel>
            <div class=source::heading>
                <PageHeader title="Jellyfin"/>
                <section class=source::connection data-jellyfin-connection
                    data-empty=move || current_rows.with(Vec::is_empty).then_some("")>
                    <div style:display=move || if current_rows.with(Vec::is_empty) { "" } else { "none" }>
                        <h2>{tr(TextKey::JellyfinEmptyTitle)}</h2>
                        <p>{tr(TextKey::JellyfinSetupHelp)}</p>
                    </div>
                    <a class=list_style::primary href="/media/sources/jellyfin/edit">
                        <span style=icon_style(IconName::Settings, "1.125rem") aria-hidden="true"/>
                        {tr(TextKey::ConfigureConnection)}
                    </a>
                </section>
            </div>
            <div class=list_style::warning role="alert"
                style:display=move || if load_error.get().is_empty() { "none" } else { "" }>
                <span>{move || load_error.get()}</span>
                <button type="button" on:click=move |_| {
                    load_error.set(String::new());
                    rows.refetch();
                }>{tr(TextKey::Retry)}</button>
            </div>

            <div class=table_style::wrapper
                style:display=move || if current_rows.with(Vec::is_empty) { "none" } else { "" }>
                <div class=table_style::scroll>
                    <CompleteTable headers=vec![TextKey::Name, TextKey::Address] attr:data-jellyfin-table="">
                        {move || current_rows.get().into_iter().map(|row| {
                            let id = row.id;
                            let name = row.name.clone();
                            view! {
                                <tr class=table_style::tr>
                                    <td class=table_style::td_title><strong>{name.clone()}</strong></td>
                                    <td class=table_style::td data-label=tr(TextKey::Address)>
                                        <span class=source::address>{row.address.clone()}</span>
                                    </td>
                                    <td class=table_style::td_actions>
                                        <div class=source::actions role="group" aria-description=name>
                                            <a href=format!("/media/sources/jellyfin/{id}/libraries")>{tr(TextKey::Libraries)}</a>
                                            <a href=format!("/media/sources/jellyfin/{id}/paths")>{tr(TextKey::Paths)}</a>
                                            <RowActionLink icon=RowIcon::Edit href="/media/sources/jellyfin/edit" label=tr(TextKey::Edit)/>
                                            <RowActionButton icon=RowIcon::Delete label=tr(TextKey::Delete)
                                                on_click=Callback::new(move |()| {
                                                    delete_target.set(Some(row.clone()));
                                                    delete_open.set(true);
                                                })
                                            />
                                        </div>
                                    </td>
                                </tr>
                            }
                        }).collect_view()}
                    </CompleteTable>
                </div>
            </div>

            <DeleteDialog
                dialog_id="jellyfin-source-delete-dialog"
                focus_cancel=true
                consequence=tr(TextKey::JellyfinRemovalHelp)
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
pub fn JellyfinConnectionPage() -> impl IntoView {
    let initial = Resource::new_blocking(|| (), |()| get_jellyfin_connection());

    view! {
        <Suspense fallback=admin_loading_resource_view>
            {move || {
                initial.get().map(|result| admin_result_view(result, |initial_form| {
                    view! { <JellyfinConnectionEditorIsland initial_form=initial_form/> }.into_any()
                }))
            }}
        </Suspense>
    }
}

#[island]
fn JellyfinConnectionEditorIsland(initial_form: ConnectionForm) -> impl IntoView {
    view! { <JellyfinConnectionEditorForm initial_form=initial_form/> }
}

#[component]
fn JellyfinConnectionEditorForm(initial_form: ConnectionForm) -> impl IntoView {
    let source_id = initial_form.source_id;
    let address = RwSignal::new(initial_form.address);
    let api_key = RwSignal::new(initial_form.api_key);
    let err: RwSignal<Option<String>> = RwSignal::new(None);
    let saving = RwSignal::new(false);

    let save_action = Action::new(move |form: &ConnectionForm| {
        let form = form.clone();
        async move { save_jellyfin_connection(form).await }
    });

    Effect::new(move |_| match save_action.value().get() {
        Some(Ok(_)) => {
            saving.set(false);
            set_browser_location("/media/sources/jellyfin");
        }
        Some(Err(e)) => {
            saving.set(false);
            err.set(Some(save_failed(media_source_error_message(e))));
        }
        None => {}
    });

    let on_save = move |_| {
        let a = address.get_untracked().trim().to_string();
        let k = api_key.get_untracked().trim().to_string();
        if a.is_empty() {
            err.set(Some(tr(TextKey::AddressRequired).to_owned()));
            return;
        }
        if k.is_empty() {
            err.set(Some(tr(TextKey::ApiKeyRequired).to_owned()));
            return;
        }
        err.set(None);
        saving.set(true);
        save_action.dispatch(ConnectionForm {
            source_id,
            address: a,
            api_key: k,
        });
    };

    view! {
        <div class=style::page>
            <div class=style::toolbar>
                <div>
                    <a href="/media/sources/jellyfin" class=style::back_link>"← Jellyfin"</a>
                    <h1 class=style::page_title>{provider_connection_title("Jellyfin")}</h1>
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
                    <label class=style::form_label>{tr(TextKey::Address)}</label>
                    <input
                        class=style::form_input
                        type="url"
                        placeholder="http://jellyfin:8096"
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
pub fn JellyfinLibrariesPage() -> impl IntoView {
    let params = use_params_map();
    let source_id = params.with(|p| p.get("id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0));
    view! { <JellyfinLibrariesIsland source_id=source_id/> }
}

#[island]
fn JellyfinLibrariesIsland(source_id: i64) -> impl IntoView {
    remote_editors::libraries(Provider::Jellyfin, source_id)
}

// ─── Path replacements editor ─────────────────────────────────────────────────

#[component]
pub fn JellyfinPathsPage() -> impl IntoView {
    let params = use_params_map();
    let source_id = params.with(|p| p.get("id").and_then(|s| s.parse::<i64>().ok()).unwrap_or(0));
    view! { <JellyfinPathsIsland source_id=source_id/> }
}

#[island]
fn JellyfinPathsIsland(source_id: i64) -> impl IntoView {
    remote_editors::paths(Provider::Jellyfin, source_id)
}

// ─── Shared path editor sub-component ────────────────────────────────────────

#[component]
pub fn PathsEditor(
    paths: RwSignal<Vec<PathReplacementRow>>,
    new_remote: RwSignal<String>,
    new_local: RwSignal<String>,
    on_add: impl Fn(leptos::ev::MouseEvent) + 'static + Clone,
    remote_label: String,
    #[prop(optional)] disabled: Signal<bool>,
    #[prop(optional)] on_remove: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <div class=style::editor_form>
            <div class=style::path_add_row>
                <div class=style::form_row style="flex:1">
                    <label class=style::form_label>{remote_label}</label>
                    <input
                        class=style::form_input
                        type="text"
                        placeholder="/remote/path"
                        disabled=move || disabled.get()
                        prop:value=move || new_remote.get()
                        on:input=move |e| {
                            if !disabled.get_untracked() {
                                new_remote.set(event_target_value(&e));
                            }
                        }
                    />
                </div>
                <div class=style::form_row style="flex:1">
                    <label class=style::form_label>{tr(TextKey::LocalPath)}</label>
                    <input
                        class=style::form_input
                        type="text"
                        placeholder="/local/path"
                        disabled=move || disabled.get()
                        prop:value=move || new_local.get()
                        on:input=move |e| {
                            if !disabled.get_untracked() {
                                new_local.set(event_target_value(&e));
                            }
                        }
                    />
                </div>
                <button
                    class=style::btn_secondary
                    disabled=move || disabled.get()
                    on:click=on_add
                >{tr(TextKey::Add)}</button>
            </div>

            {move || {
                let list = paths.read();
                let displayed_count = list.len();
                if list.is_empty() {
                    view! { <p class=style::cell_muted>{tr(TextKey::NoPathReplacements)}</p> }.into_any()
                } else {
                    view! {
                        <div class=style::path_table_wrap>
                            <table class=style::path_table>
                                <thead>
                                    <tr>
                                        <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Remote)}</th>
                                        <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Local)}</th>
                                        <th class=style::path_action_cell/>
                                    </tr>
                                </thead>
                                <tbody>
                                    {list.iter().enumerate().map(|(i, p)| {
                                        view! {
                                            <tr>
                                                <td style="padding:0.5rem;font-size:0.875rem" class=style::cell_muted>{p.remote_path.clone()}</td>
                                                <td style="padding:0.5rem;font-size:0.875rem" class=style::cell_muted>{p.local_path.clone()}</td>
                                                <td style="padding:0.5rem" class=style::path_action_cell>
                                                    <button
                                                        class=style::row_btn_del
                                                        disabled=move || disabled.get()
                                                        on:click=move |_| {
                                                            if disabled.get_untracked()
                                                                || paths.with_untracked(Vec::len) != displayed_count
                                                            {
                                                                return;
                                                            }
                                                            paths.update(|list| { list.remove(i); });
                                                            if let Some(on_remove) = on_remove {
                                                                on_remove.run(());
                                                            }
                                                        }
                                                    >{tr(TextKey::Remove)}</button>
                                                </td>
                                            </tr>
                                        }
                                    }).collect::<Vec<_>>()}
                                </tbody>
                            </table>
                        </div>
                    }.into_any()
                }
            }}
        </div>
    }
}
