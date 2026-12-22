#![allow(clippy::too_many_lines, dead_code)]
use crate::admin::ui::primitives::pagination_preference::{PageSizePreference, STANDARD_SIZES};
use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::admin::i18n::{
    delete_failed, media_kind_label, media_source_error_message, tr, TextKey,
};
use crate::admin::server_fns::media_sources::{
    delete_local_library, get_local_library_form, list_local_libraries,
    list_managed_addon_media_sources, LocalLibraryForm, LocalLibraryRow,
    ManagedAddonMediaSourceRow,
};
use crate::admin::ui::primitives::{
    dialog::DeleteDialog,
    icon::{icon_style, IconName},
    page_header::{PageAction, PageHeader},
    resource_state::{admin_loading_resource_view, admin_result_view},
    row_actions::{RowActionButton, RowActionLink, RowActions, RowIcon},
    table::{list_style, Column, PageParams, PagedTable, RowActionsRenderer},
    toast::{load_or_notify, use_toast, ToastSeverity},
};

stylance::import_crate_style!(style, "src/admin/pages/media_sources/shared.module.css");

// ─── List ─────────────────────────────────────────────────────────────────────

/// One row of the local sources table: either an operator-managed library or
/// the storage root a schema-v3 add-on owns.
#[derive(Clone)]
enum LocalSourceRow {
    Library(LocalLibraryRow),
    AddonStorage(ManagedAddonMediaSourceRow),
}

impl LocalSourceRow {
    fn name(&self) -> &str {
        match self {
            Self::Library(row) => &row.name,
            Self::AddonStorage(row) => &row.name,
        }
    }
}

/// Merge both loaders into one alphabetical list so add-on storage roots read
/// as ordinary rows instead of a separate section above the table.
fn merge_local_sources(
    libraries: Vec<LocalLibraryRow>,
    addon_sources: Vec<ManagedAddonMediaSourceRow>,
) -> Vec<LocalSourceRow> {
    let mut rows: Vec<LocalSourceRow> = libraries
        .into_iter()
        .map(LocalSourceRow::Library)
        .chain(addon_sources.into_iter().map(LocalSourceRow::AddonStorage))
        .collect();
    rows.sort_by_key(|row| row.name().to_lowercase());
    rows
}

/// Row actions for add-on owned rows: the primary action opens the owning
/// add-on instead of the library editor, and deleting stays disabled because
/// the add-on — not the operator — manages the registration.
fn addon_row_actions(name: String, href: String, label: &'static str) -> AnyView {
    view! {
        <RowActions attr:role="group" attr:aria-description=name>
            <RowActionLink icon=RowIcon::Edit href=href label=label/>
            <RowActionButton
                icon=RowIcon::Delete
                label=tr(TextKey::Delete)
                title=tr(TextKey::ManagedByAddon)
                disabled=true
                on_click=Callback::new(|()| {})
            />
        </RowActions>
    }
    .into_any()
}

const ROWS: PageSizePreference = PageSizePreference::new("local", "/media/sources/local");

#[component]
pub fn LocalLibrariesPage() -> impl IntoView {
    view! {
        <div class=list_style::overview data-stitch-surface data-asset-list data-local-libraries>
            <LocalLibrariesIsland initial_page_size=ROWS.initial(50, &STANDARD_SIZES)/>
        </div>
    }
}

#[island]
fn LocalLibrariesIsland(initial_page_size: u32) -> impl IntoView {
    #[cfg(target_arch = "wasm32")]
    crate::admin::i18n::provide_i18n_context();
    let load_toast = use_toast();
    let libraries: LocalResource<Vec<LocalLibraryRow>> = LocalResource::new(move || async move {
        load_or_notify(list_local_libraries().await, load_toast)
    });
    let addon_sources = LocalResource::new(move || async move {
        load_or_notify(list_managed_addon_media_sources().await, load_toast)
    });

    let rows =
        Signal::derive(move || Some(merge_local_sources(libraries.get()?, addon_sources.get()?)));
    let total = Signal::derive(move || rows.get().map(|r| r.len() as u64));
    let params = RwSignal::new(PageParams::new(initial_page_size));
    let page_rows = Signal::derive(move || {
        let rows = rows.get()?;
        let params = params.get();
        if params.page_size == 0 {
            Some(rows)
        } else {
            let size = usize::try_from(params.page_size).unwrap_or(usize::MAX);
            let offset = usize::try_from(params.page)
                .unwrap_or(usize::MAX)
                .saturating_mul(size);
            Some(rows.into_iter().skip(offset).take(size).collect())
        }
    });

    let delete_action = Action::new(|id: &i64| delete_local_library(*id));
    let delete_target: RwSignal<Option<LocalLibraryRow>> = RwSignal::new(None);
    let delete_open = RwSignal::new(false);

    Effect::new(move |_| match delete_action.value().get() {
        Some(Ok(())) => {
            // The pager slices the combined library and add-on rows locally.
            if params.get_untracked().page > 0
                && page_rows
                    .get_untracked()
                    .is_some_and(|page| page.len() == 1)
            {
                params.update(|current| current.page -= 1);
            }
            libraries.refetch();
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

    let columns: Vec<Column<LocalSourceRow>> = vec![
        Column::new(tr(TextKey::Name), |r: &LocalSourceRow| match r {
            LocalSourceRow::Library(row) => {
                let name = row.name.clone();
                view! { <strong>{name}</strong> }.into_any()
            }
            LocalSourceRow::AddonStorage(row) => {
                let name = row.name.clone();
                let root_path = row.root_path.clone();
                view! {
                    <strong data-testid="managed-addon-media-source" title=root_path>{name}</strong>
                }
                .into_any()
            }
        })
        .title(),
        Column::new(tr(TextKey::MediaKind), |r: &LocalSourceRow| {
            let label = match r {
                LocalSourceRow::Library(row) => media_kind_label(i64::from(row.media_kind)),
                LocalSourceRow::AddonStorage(_) => tr(TextKey::Addon).to_owned(),
            };
            view! { <span class=list_style::muted>{label}</span> }.into_any()
        }),
        Column::new(tr(TextKey::Paths), |r: &LocalSourceRow| {
            let n = match r {
                LocalSourceRow::Library(row) => row.path_count,
                // The add-on owns exactly one storage root.
                LocalSourceRow::AddonStorage(_) => 1,
            };
            view! {
                <span class=list_style::path_count>
                    <span style=icon_style(IconName::Folder, "1rem") aria-hidden="true"/>
                    {n}
                </span>
            }
            .into_any()
        }),
    ];

    let row_actions: RowActionsRenderer<LocalSourceRow> = Box::new(move |r| match r {
        LocalSourceRow::AddonStorage(row) => addon_row_actions(
            row.name.clone(),
            format!("/settings/addons/{}", row.addon_id),
            tr(TextKey::Edit),
        ),
        LocalSourceRow::Library(row) if row.managed_by_addon => addon_row_actions(
            row.name.clone(),
            "/media/addon-lists".to_owned(),
            tr(TextKey::AddonMediaLists),
        ),
        LocalSourceRow::Library(row) => {
            let id = row.id;
            let r_clone = row.clone();
            view! {
                <RowActions attr:role="group" attr:aria-description=row.name.clone()>
                    <RowActionLink
                        icon=RowIcon::Edit
                        href=format!("/media/sources/local/{id}/edit")
                        label=tr(TextKey::Edit)
                    />
                    <RowActionButton
                        icon=RowIcon::Delete
                        label=tr(TextKey::Delete)
                        on_click=Callback::new(move |()| {
                            delete_target.set(Some(r_clone.clone()));
                            delete_open.set(true);
                        })
                    />
                </RowActions>
            }
            .into_any()
        }
    });

    view! {
        <div class=list_style::panel>
            <PageHeader title=tr(TextKey::LocalLibraries)>
                <PageAction href="/media/sources/local/add" label=tr(TextKey::AddLibrary)/>
            </PageHeader>

            <PagedTable
                preference=ROWS
                rows=page_rows
                total=total
                params=params
                columns=columns
                row_actions=Some(row_actions)
            />

            // DeleteDialog is always rendered; visibility is controlled via `open`.
            <DeleteDialog
                dialog_id="local-source-delete-dialog"
                focus_cancel=true
                consequence=tr(TextKey::LibraryRemovalHelp)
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

// ─── Editor ───────────────────────────────────────────────────────────────────

#[component]
pub fn LocalLibraryEditorPage() -> impl IntoView {
    let params = use_params_map();
    let lib_id = move || params.with(|p| p.get("id").and_then(|s| s.parse::<i64>().ok()));

    let initial = Resource::new(lib_id, |id| async move {
        match id {
            Some(id) => get_local_library_form(id).await,
            None => Ok(LocalLibraryForm::new_defaults(tr(TextKey::NewLocalLibrary))),
        }
    });

    view! {
        <Suspense fallback=admin_loading_resource_view>
            {move || initial.get().map(|result| admin_result_view(result.map_err(media_source_error_message), |initial_form| {
                view! { <LocalLibraryEditorForm initial_form=initial_form/> }.into_any()
            }))}
        </Suspense>
    }
}

#[component]
fn LocalLibraryEditorForm(
    initial_form: LocalLibraryForm,
    #[prop(optional)] error: Option<String>,
    #[prop(optional)] preview: Vec<LocalFolderPreview>,
) -> impl IntoView {
    let lib_id = initial_form.id;
    view! {
        <div class=style::page>
            <form method="post" action="/admin-api/media-sources/local/save">
                <input type="hidden" name="id" value=lib_id.to_string()/>

                <div class=style::toolbar>
                    <div>
                        <a href="/media/sources/local" class=style::back_link>{format!("← {}", tr(TextKey::LocalLibraries))}</a>
                        <h1 class=style::page_title>
                            {if lib_id != 0 { tr(TextKey::EditLibrary) } else { tr(TextKey::AddLibrary) }}
                        </h1>
                    </div>
                    <div class=style::toolbar_actions>
                        <button class=style::btn_primary type="submit">
                            {if lib_id != 0 { tr(TextKey::Save) } else { tr(TextKey::Add) }}
                        </button>
                    </div>
                </div>

                <div class=style::editor_form>
                    {error.filter(|message| !message.is_empty()).map(|message| view! { <p class=style::error_msg role="alert">{message}</p> })}
                    <a
                        href=format!("/media/remote/streams/playlists/{lib_id}")
                        class=style::back_link
                        style:display=if lib_id != 0 && initial_form.media_kind == 7 { "" } else { "none" }
                    >
                        {tr(TextKey::RemoteStreamPlaylists)}
                    </a>
                    <LocalLibraryFields initial_form=initial_form/>
                    <div class=style::form_section>
                        <button class=style::btn_secondary type="submit" name="intent" value="preview">
                            {tr(TextKey::FolderPreview)}
                        </button>
                        <p class=style::cell_muted>{tr(TextKey::FolderPreviewHelp)}</p>
                        <FolderDiscoveryResults reports=preview/>
                    </div>
                </div>
            </form>
        </div>
    }
}

/// Native form controls shared by Home and the full local library editor.
#[component]
pub(crate) fn LocalLibraryFields(
    initial_form: LocalLibraryForm,
    #[prop(optional)] setup: bool,
) -> impl IntoView {
    let lib_id = initial_form.id;
    #[cfg(target_os = "windows")]
    let path_example = r"C:\Media\Movies";
    #[cfg(not(target_os = "windows"))]
    let path_example = "/media/movies";
    let media_kind_opts: Vec<(i32, String)> = vec![
        (1, tr(TextKey::Movies).into()),
        (2, tr(TextKey::TvShows).into()),
        (3, tr(TextKey::MusicVideos).into()),
        (4, tr(TextKey::OtherVideos).into()),
        (5, tr(TextKey::Songs).into()),
        (6, tr(TextKey::Images).into()),
        (7, tr(TextKey::RemoteStreams).into()),
    ];
    let paths_text = initial_form
        .paths
        .iter()
        .map(|p| p.path.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    // Leptos treats textarea children as raw text during SSR. Encode the
    // content explicitly so a rejected path cannot close the textarea tag.
    let paths_html = paths_text
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    view! {
        <div class=style::form_row>
            <label class=style::form_label for="local-library-name">{tr(TextKey::Name)}</label>
            <input
                id="local-library-name"
                class=style::form_input
                type="text"
                name="name"
                required=setup
                maxlength=setup.then_some("50")
                value=initial_form.name
            />
        </div>

        <div class=style::form_row>
            <label class=style::form_label for="local-library-kind">{tr(TextKey::MediaKind)}</label>
            <select
                id="local-library-kind"
                class=style::form_select
                name="media_kind"
                disabled=lib_id != 0
            >
                {media_kind_opts.iter().map(|(val, label)| {
                    let v = *val;
                    let l = label.clone();
                    let selected = v == initial_form.media_kind;
                    view! {
                        <option value=v.to_string() selected=selected>{l}</option>
                    }
                }).collect::<Vec<_>>()}
            </select>
            <input
                type="hidden"
                name="media_kind"
                value=initial_form.media_kind.to_string()
                disabled=lib_id == 0
            />
        </div>

        <div class=style::form_row>
            <label class=style::form_label for="local-library-paths">{tr(TextKey::LibraryPaths)}</label>
            <textarea
                id="local-library-paths"
                class=style::form_input
                name="paths_text"
                rows=if setup { "3" } else { "5" }
                required=setup
                aria-describedby="local-library-paths-hint"
                placeholder=path_example
                inner_html=paths_html
            ></textarea>
            <p id="local-library-paths-hint" class=style::cell_muted>{tr(TextKey::EnterOnePathPerLine)}</p>
        </div>
    }
}

/// Localized display values; no native filesystem types enter the WASM graph.
#[derive(Clone, Default)]
struct LocalFolderPreview {
    path: String,
    counts: Vec<(String, usize)>,
    examples: Vec<(String, String)>,
    truncated: bool,
}

#[component]
fn FolderDiscoveryResults(reports: Vec<LocalFolderPreview>) -> impl IntoView {
    view! {
        <section aria-label=tr(TextKey::FolderPreview) data-folder-discovery>
            {reports.into_iter().map(|report| view! {
                <section class=style::form_section>
                    <h2 class=style::page_title style="overflow-wrap:anywhere">{report.path}</h2>
                    <p class=style::cell_muted>{tr(TextKey::FolderPreviewCandidates)}</p>
                    {report.truncated.then(|| view! {
                        <p class=style::error_msg role="status">{tr(TextKey::FolderPreviewPartial)}</p>
                    })}
                    <dl>{report.counts.into_iter().map(|(label, count)| view! {
                        <dt>{label}</dt><dd>{count}</dd>
                    }).collect_view()}</dl>
                    <ul>{report.examples.into_iter().map(|(label, path)| view! {
                        <li style="overflow-wrap:anywhere"><strong>{label}</strong>{": "}{path}</li>
                    }).collect_view()}</ul>
                </section>
            }).collect_view()}
        </section>
    }
}

/// Render the same correction form for a failed HTML POST, retaining all input.
/// This response needs no JavaScript; Leptos escapes submitted paths and names.
#[cfg(feature = "ssr")]
pub(crate) fn local_library_error_document(
    initial_form: LocalLibraryForm,
    message: String,
    language: crate::admin::i18n::UiLanguage,
    is_dark_mode: bool,
) -> String {
    local_library_document(
        initial_form,
        Some(message),
        Vec::new(),
        language,
        is_dark_mode,
    )
}

#[cfg(feature = "ssr")]
pub(crate) fn local_library_preview_document(
    initial_form: LocalLibraryForm,
    reports: Vec<ersatzrs_core::television_discovery::TelevisionFolderPreview>,
    language: crate::admin::i18n::UiLanguage,
    is_dark_mode: bool,
) -> String {
    use ersatzrs_core::television_discovery::DiscoveryIssueKind;
    let label = |key| crate::admin::i18n::text(language, key).to_owned();
    let reason = |kind| {
        label(match kind {
            DiscoveryIssueKind::IgnoredExtension => TextKey::FolderIgnoredExtension,
            DiscoveryIssueKind::UnsupportedNesting => TextKey::FolderUnsupportedNesting,
            DiscoveryIssueKind::EmptyShow => TextKey::FolderEmptyShow,
            DiscoveryIssueKind::UnreadableEntry => TextKey::FolderUnreadable,
            DiscoveryIssueKind::RepeatedDirectory => TextKey::FolderRepeated,
            DiscoveryIssueKind::DepthLimit => TextKey::FolderDepthLimit,
        })
    };
    let preview = reports
        .into_iter()
        .map(|report| {
            let discovery = report.discovery;
            let mut counts = vec![
                (label(TextKey::FolderInspected), discovery.inspected_entries),
                (label(TextKey::Shows), discovery.shows),
                (label(TextKey::Seasons), discovery.seasons),
                (label(TextKey::Episodes), discovery.episodes),
                (label(TextKey::FolderExtras), discovery.extras),
                (label(TextKey::FolderHidden), discovery.hidden_entries),
            ];
            counts.extend(
                discovery
                    .issue_counts
                    .into_iter()
                    .map(|(kind, count)| (reason(kind), count)),
            );
            LocalFolderPreview {
                path: report.path,
                counts,
                examples: discovery
                    .examples
                    .into_iter()
                    .map(|issue| (reason(issue.kind), issue.path))
                    .collect(),
                truncated: discovery.truncated,
            }
        })
        .collect();
    local_library_document(initial_form, None, preview, language, is_dark_mode)
}

#[cfg(feature = "ssr")]
fn local_library_document(
    initial_form: LocalLibraryForm,
    error: Option<String>,
    preview: Vec<LocalFolderPreview>,
    language: crate::admin::i18n::UiLanguage,
    is_dark_mode: bool,
) -> String {
    let owner = Owner::new();
    owner.with(|| {
        provide_context(language);
        view! {
            <!DOCTYPE html>
            <html lang=language.code()>
                <head>
                    <meta charset="utf-8"/>
                    <meta name="viewport" content="width=device-width, initial-scale=1"/>
                    <title>{tr(TextKey::LocalLibraries)}</title>
                    <link rel="stylesheet" href="/public/bundle.css"/>
                </head>
                <body data-theme=if is_dark_mode { "dark" } else { "light" }>
                    <main class=style::validation_page>
                        <LocalLibraryEditorForm initial_form error=error.unwrap_or_default() preview/>
                    </main>
                </body>
            </html>
        }
        .to_html()
    })
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::{merge_local_sources, LocalSourceRow};
    use crate::admin::server_fns::media_sources::{LocalLibraryRow, ManagedAddonMediaSourceRow};

    fn library(name: &str) -> LocalLibraryRow {
        LocalLibraryRow {
            id: 1,
            name: name.to_owned(),
            media_kind: 1,
            path_count: 2,
            managed_by_addon: false,
        }
    }

    #[test]
    fn addon_storage_roots_sort_into_the_library_rows() {
        let rows = merge_local_sources(
            vec![library("Movies"), library("TV Shows")],
            vec![ManagedAddonMediaSourceRow {
                addon_id: "org.example.addon".to_owned(),
                name: "beeldengeluid".to_owned(),
                root_path: "/srv/media/beeldengeluid".to_owned(),
            }],
        );

        assert_eq!(
            rows.iter().map(LocalSourceRow::name).collect::<Vec<_>>(),
            vec!["beeldengeluid", "Movies", "TV Shows"]
        );
        assert!(matches!(rows[0], LocalSourceRow::AddonStorage(_)));
    }
}
