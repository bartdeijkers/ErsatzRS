//! Remote library and path editors run inside the provider-specific islands.

use leptos::prelude::*;

use crate::admin::i18n::{
    media_kind_label, media_source_error_message, provider_libraries_title, provider_path_label,
    provider_path_replacements_title, save_failed, tr, TextKey,
};
use crate::admin::server_fns::media_sources::{
    list_emby_libraries, list_emby_paths, list_jellyfin_libraries, list_jellyfin_paths,
    list_plex_libraries, list_plex_paths, save_emby_library_prefs, save_emby_paths,
    save_jellyfin_library_prefs, save_jellyfin_paths, save_plex_library_prefs, save_plex_paths,
    LibraryPrefRow, PathReplacementRow,
};
use crate::admin::ui::primitives::toast::load_failed_message;

use super::{jellyfin::PathsEditor, style};

#[derive(Clone, Copy)]
pub(super) enum Provider {
    Emby,
    Jellyfin,
    Plex,
}

impl Provider {
    fn source_page(self) -> (&'static str, &'static str) {
        match self {
            Self::Emby => ("Emby", "/media/sources/emby"),
            Self::Jellyfin => ("Jellyfin", "/media/sources/jellyfin"),
            Self::Plex => ("Plex", "/media/sources/plex"),
        }
    }
}

pub(super) fn libraries(provider: Provider, source_id: i64) -> impl IntoView {
    let (name, href) = provider.source_page();
    let libs: Resource<Result<Vec<LibraryPrefRow>, String>> = Resource::new(
        move || source_id,
        move |id| async move {
            match provider {
                Provider::Emby => list_emby_libraries(id).await,
                Provider::Jellyfin => list_jellyfin_libraries(id).await,
                Provider::Plex => list_plex_libraries(id).await,
            }
            .map_err(load_failed_message)
        },
    );
    // A failed load must stay visible and must not offer to persist an empty
    // list over real data. The toast channel cannot do that here: this loader
    // runs during SSR, where `ToastStore::push` is inert by construction
    // (hydration-lint rule-3).
    let load_error: RwSignal<Option<String>> = RwSignal::new(None);

    let prefs: RwSignal<Vec<LibraryPrefRow>> = RwSignal::new(vec![]);
    Effect::new(move |_| match libs.get() {
        Some(Ok(list)) => {
            load_error.set(None);
            prefs.set(list);
        }
        Some(Err(message)) => load_error.set(Some(message)),
        None => {}
    });

    let err: RwSignal<Option<String>> = RwSignal::new(None);
    let saved = RwSignal::new(false);

    let save_action = Action::new(move |p: &Vec<LibraryPrefRow>| {
        let p = p.clone();
        async move {
            match provider {
                Provider::Emby => save_emby_library_prefs(p).await,
                Provider::Jellyfin => save_jellyfin_library_prefs(p).await,
                Provider::Plex => save_plex_library_prefs(p).await,
            }
        }
    });

    Effect::new(move |_| match save_action.value().get() {
        Some(Ok(())) => saved.set(true),
        Some(Err(e)) => err.set(Some(save_failed(media_source_error_message(e)))),
        None => {}
    });

    view! {
        <div class=style::page>
            <div class=style::toolbar>
                <div>
                    <a href=href class=style::back_link>{format!("← {name}")}</a>
                    <h1 class=style::page_title>{provider_libraries_title(name)}</h1>
                </div>
                <div class=style::toolbar_actions>
                    <button
                        class=style::btn_primary
                        disabled=move || load_error.get().is_some()
                        on:click=move |_| {
                            saved.set(false);
                            save_action.dispatch(prefs.get_untracked());
                        }
                    >{tr(TextKey::Save)}</button>
                </div>
            </div>

            <Suspense fallback=|| view! { <p class=style::cell_muted>{tr(TextKey::Loading)}</p> }>
                {move || library_table(prefs)}
            </Suspense>

            <p
                class=style::form_error
                style:display=move || {
                    if load_error.get().or_else(|| err.get()).is_some() { "" } else { "none" }
                }
            >
                {move || load_error.get().or_else(|| err.get()).unwrap_or_default()}
            </p>
            <p
                class=style::success_msg
                style:display=move || if saved.get() { "" } else { "none" }
            >
                {tr(TextKey::Saved)}
            </p>
        </div>
    }
}

fn library_table(prefs: RwSignal<Vec<LibraryPrefRow>>) -> impl IntoView {
    let list = prefs.read();
    view! {
        <table style="width:100%;border-collapse:collapse">
            <thead>
                <tr>
                    <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Library)}</th>
                    <th style="text-align:left;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Kind)}</th>
                    <th style="text-align:center;padding:0.5rem;font-weight:600;font-size:0.875rem">{tr(TextKey::Sync)}</th>
                </tr>
            </thead>
            <tbody>
                {list.iter().enumerate().map(|(i, lib)| {
                    view! {
                        <tr>
                            <td style="padding:0.5rem;font-size:0.875rem">{lib.name.clone()}</td>
                            <td style="padding:0.5rem;font-size:0.875rem" class=style::cell_muted>
                                {media_kind_label(i64::from(lib.media_kind))}
                            </td>
                            <td style="padding:0.5rem;text-align:center">
                                <input
                                    type="checkbox"
                                    prop:checked=move || prefs.with(|list| list.get(i).is_some_and(|p| p.should_sync))
                                    on:change=move |e| {
                                        prefs.update(|list| {
                                            if let Some(p) = list.get_mut(i) {
                                                p.should_sync = event_target_checked(&e);
                                            }
                                        });
                                    }
                                />
                            </td>
                        </tr>
                    }
                }).collect::<Vec<_>>()}
            </tbody>
        </table>
    }
}

pub(super) fn paths(provider: Provider, source_id: i64) -> impl IntoView {
    let (name, href) = provider.source_page();
    let loaded: Resource<Result<Vec<PathReplacementRow>, String>> = Resource::new(
        move || source_id,
        move |id| async move {
            match provider {
                Provider::Emby => list_emby_paths(id).await,
                Provider::Jellyfin => list_jellyfin_paths(id).await,
                Provider::Plex => list_plex_paths(id).await,
            }
            .map_err(load_failed_message)
        },
    );
    // A failed load must stay visible and must not offer to persist an empty
    // list over real data. The toast channel cannot do that here: this loader
    // runs during SSR, where `ToastStore::push` is inert by construction
    // (hydration-lint rule-3).
    let load_error: RwSignal<Option<String>> = RwSignal::new(None);

    let paths: RwSignal<Vec<PathReplacementRow>> = RwSignal::new(vec![]);
    Effect::new(move |_| match loaded.get() {
        Some(Ok(list)) => {
            load_error.set(None);
            paths.set(list);
        }
        Some(Err(message)) => load_error.set(Some(message)),
        None => {}
    });

    let new_remote = RwSignal::new(String::new());
    let new_local = RwSignal::new(String::new());
    let err: RwSignal<Option<String>> = RwSignal::new(None);
    let saved = RwSignal::new(false);

    let save_action = Action::new(move |args: &(i64, Vec<PathReplacementRow>)| {
        let (id, list) = args.clone();
        async move {
            match provider {
                Provider::Emby => save_emby_paths(id, list).await,
                Provider::Jellyfin => save_jellyfin_paths(id, list).await,
                Provider::Plex => save_plex_paths(id, list).await,
            }
        }
    });

    Effect::new(move |_| match save_action.value().get() {
        Some(Ok(())) => saved.set(true),
        Some(Err(e)) => err.set(Some(save_failed(media_source_error_message(e)))),
        None => {}
    });

    let on_add = move |_: leptos::ev::MouseEvent| {
        let r = new_remote.get_untracked().trim().to_string();
        let l = new_local.get_untracked().trim().to_string();
        if r.is_empty() || l.is_empty() {
            return;
        }
        paths.update(|list| {
            list.push(PathReplacementRow {
                id: 0,
                remote_path: r,
                local_path: l,
            });
        });
        new_remote.set(String::new());
        new_local.set(String::new());
    };

    view! {
        <div class=style::page>
            <div class=style::toolbar>
                <div>
                    <a href=href class=style::back_link>{format!("← {name}")}</a>
                    <h1 class=style::page_title>{provider_path_replacements_title(name)}</h1>
                </div>
                <div class=style::toolbar_actions>
                    <button
                        class=style::btn_primary
                        disabled=move || load_error.get().is_some()
                        on:click=move |_| {
                            saved.set(false);
                            save_action.dispatch((source_id, paths.get_untracked()));
                        }
                    >{tr(TextKey::Save)}</button>
                </div>
            </div>

            <PathsEditor
                paths=paths
                new_remote=new_remote
                new_local=new_local
                on_add=on_add
                remote_label=provider_path_label(name)
            />

            <p
                class=style::form_error
                style:display=move || {
                    if load_error.get().or_else(|| err.get()).is_some() { "" } else { "none" }
                }
            >
                {move || load_error.get().or_else(|| err.get()).unwrap_or_default()}
            </p>
            <p
                class=style::success_msg
                style:display=move || if saved.get() { "" } else { "none" }
            >
                {tr(TextKey::Saved)}
            </p>
        </div>
    }
}
