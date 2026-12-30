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

// An empty draft can replace stored paths only after removing the last row.
// Loading, an empty source and a successful clear must never request a delete.
#[derive(Clone, Copy, PartialEq, Eq)]
enum PathListState {
    Unloaded,
    StoredEmpty,
    StoredPaths,
    ClearRequested,
}

impl PathListState {
    fn persisted(empty: bool) -> Self {
        if empty {
            Self::StoredEmpty
        } else {
            Self::StoredPaths
        }
    }

    fn edited(self, empty: bool) -> Self {
        match (self, empty) {
            (Self::StoredPaths, true) => Self::ClearRequested,
            (Self::ClearRequested, false) => Self::StoredPaths,
            _ => self,
        }
    }

    fn can_save(self, empty: bool) -> bool {
        if empty {
            self == Self::ClearRequested
        } else {
            self != Self::Unloaded
        }
    }
}

pub(super) fn paths(provider: Provider, source_id: i64) -> impl IntoView {
    let (name, href) = provider.source_page();
    let paths: RwSignal<Vec<PathReplacementRow>> = RwSignal::new(vec![]);
    let state = RwSignal::new(PathListState::Unloaded);
    let load_error = load_paths(provider, source_id, paths, state);
    let saving = RwSignal::new(false);
    let disabled = Signal::derive(move || state.get() == PathListState::Unloaded || saving.get());
    let can_save =
        Signal::derive(move || !saving.get() && state.get().can_save(paths.with(Vec::is_empty)));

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

    Effect::new(move |_| {
        let Some(result) = save_action.value().get() else {
            return;
        };
        match result {
            Ok(()) => {
                state.set(PathListState::persisted(
                    paths.with_untracked(Vec::is_empty),
                ));
                saved.set(true);
            }
            Err(e) => err.set(Some(save_failed(media_source_error_message(e)))),
        }
        saving.set(false);
    });

    let reset_feedback = move || {
        saved.set(false);
        err.set(None);
    };
    let on_edit = Callback::new(move |()| {
        reset_feedback();
        state.set(
            state
                .get_untracked()
                .edited(paths.with_untracked(Vec::is_empty)),
        );
    });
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
                        disabled=move || !can_save.get()
                        on:click=move |_| {
                            if !can_save.get_untracked() {
                                return;
                            }
                            saving.set(true);
                            reset_feedback();
                            save_action.dispatch((source_id, paths.get_untracked()));
                        }
                    >{tr(TextKey::Save)}</button>
                </div>
            </div>

            {path_fields(name, paths, disabled, on_edit)}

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

fn load_paths(
    provider: Provider,
    source_id: i64,
    paths: RwSignal<Vec<PathReplacementRow>>,
    state: RwSignal<PathListState>,
) -> RwSignal<Option<String>> {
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

    Effect::new(move |_| match loaded.get() {
        Some(Ok(list)) => {
            let stored = PathListState::persisted(list.is_empty());
            load_error.set(None);
            paths.set(list);
            state.set(stored);
        }
        Some(Err(message)) => {
            state.set(PathListState::Unloaded);
            load_error.set(Some(message));
        }
        None => {}
    });

    load_error
}

fn path_fields(
    name: &'static str,
    paths: RwSignal<Vec<PathReplacementRow>>,
    disabled: Signal<bool>,
    on_edit: Callback<()>,
) -> impl IntoView {
    let new_remote = RwSignal::new(String::new());
    let new_local = RwSignal::new(String::new());
    let on_add = move |_: leptos::ev::MouseEvent| {
        if disabled.get_untracked() {
            return;
        }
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
        on_edit.run(());
    };

    view! {
        <PathsEditor
            paths=paths
            new_remote=new_remote
            new_local=new_local
            on_add=on_add
            on_remove=on_edit
            disabled=disabled
            remote_label=provider_path_label(name)
        />
    }
}

#[cfg(test)]
mod tests {
    use super::PathListState;

    #[test]
    fn only_removing_the_last_persisted_path_allows_an_empty_save() {
        assert!(!PathListState::Unloaded.can_save(true));
        assert!(!PathListState::Unloaded.can_save(false));

        let empty = PathListState::persisted(true);
        assert!(!empty.can_save(true));
        let added = empty.edited(false);
        assert!(added.can_save(false));
        assert!(!added.edited(true).can_save(true));

        let stored = PathListState::persisted(false);
        assert!(!stored.can_save(true));
        assert!(stored.edited(false).can_save(false));
        let clear = stored.edited(true);
        assert!(clear.can_save(true));
        assert!(!clear.edited(false).can_save(true));
        assert!(!PathListState::persisted(true).can_save(true));
    }
}
