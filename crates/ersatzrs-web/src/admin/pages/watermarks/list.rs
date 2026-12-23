#![allow(clippy::too_many_lines)]
use crate::admin::ui::primitives::pagination_preference::{PageSizePreference, STANDARD_SIZES};
use leptos::prelude::*;

use crate::admin::i18n::{delete_failed, tr, watermark_error_message, TextKey};
use crate::admin::server_fns::watermarks::{
    copy_watermark, count_watermarks, delete_watermark, list_watermark_rows, WatermarkListRow,
};
use crate::admin::ui::primitives::{
    dialog::{DeleteDialog, Modal},
    form::TextField,
    page_header::{PageAction, PageHeader},
    row_actions::{RowActionButton, RowActionLink, RowActions, RowIcon},
    table::{list_style, refresh_after_delete, Column, PageParams, PagedTable, RowActionsRenderer},
    toast::{load_or_notify, use_toast, ToastSeverity},
};

stylance::import_crate_style!(style, "src/admin/pages/watermarks/list.module.css");

const PAGE_SIZE: u32 = 25;

#[cfg(target_arch = "wasm32")]
fn set_browser_location(path: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(path);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_browser_location(_path: &str) {}

const ROWS: PageSizePreference = PageSizePreference::new("watermarks", "/watermarks");

#[component]
pub fn WatermarksListPage() -> impl IntoView {
    view! {
        <div class=list_style::overview data-stitch-surface data-asset-list>
            <WatermarksListIsland initial_page_size=ROWS.initial(PAGE_SIZE, &STANDARD_SIZES)/>
        </div>
    }
}

#[island]
fn WatermarksListIsland(initial_page_size: u32) -> impl IntoView {
    let params = RwSignal::new(PageParams::new(initial_page_size));
    let toast = use_toast();

    let rows_resource: LocalResource<Vec<WatermarkListRow>> = LocalResource::new(move || {
        let p = params.get();
        async move { load_or_notify(list_watermark_rows(p.page, p.page_size).await, toast) }
    });

    let count_resource: LocalResource<u64> =
        LocalResource::new(move || async move { load_or_notify(count_watermarks().await, toast) });

    let total = Signal::derive(move || count_resource.get());

    let delete_action = Action::new(|id: &i64| delete_watermark(*id));
    let delete_target: RwSignal<Option<WatermarkListRow>> = RwSignal::new(None);
    let delete_open = RwSignal::new(false);

    Effect::new(move |_| match delete_action.value().get() {
        Some(Ok(())) => {
            refresh_after_delete(params, rows_resource);
            count_resource.refetch();
            delete_open.set(false);
        }
        // A failed delete must stay visible: the dialog closes and the
        // localized reason is reported instead of being dropped.
        Some(Err(error)) => {
            toast.push(
                delete_failed(watermark_error_message(error)),
                ToastSeverity::Error,
            );
            delete_open.set(false);
        }
        None => {}
    });

    // Copy watermark state
    let copy_action = Action::new(|(id, name): &(i64, String)| {
        let id = *id;
        let name = name.clone();
        async move { copy_watermark(id, name).await }
    });
    let copy_source: RwSignal<Option<WatermarkListRow>> = RwSignal::new(None);
    let copy_open = RwSignal::new(false);
    let copy_name = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(res) = copy_action.value().get() {
            match res {
                Ok(new_id) => {
                    toast.push(
                        tr(TextKey::WatermarkCopied).to_string(),
                        ToastSeverity::Success,
                    );
                    copy_open.set(false);
                    set_browser_location(&format!("/watermarks/{new_id}"));
                }
                Err(e) => toast.push(
                    format!(
                        "{}: {}",
                        tr(TextKey::CopyFailed),
                        watermark_error_message(e)
                    ),
                    ToastSeverity::Error,
                ),
            }
        }
    });

    let columns: Vec<Column<WatermarkListRow>> = vec![
        Column::new(tr(TextKey::Name), |r: &WatermarkListRow| {
            let n = r.name.clone();
            view! { <span class=style::name>{n}</span> }.into_any()
        })
        .title(),
        Column::new(tr(TextKey::Image), |r: &WatermarkListRow| {
            if let Some(path) = r.image_path.clone() {
                view! {
                    <img
                        src=format!("/artwork/watermarks/{path}")
                        class=style::thumb
                        alt=tr(TextKey::WatermarkPreview)
                    />
                }
                .into_any()
            } else if r.image_source == 1 {
                view! { <span class=list_style::muted>{tr(TextKey::ChannelLogo)}</span> }.into_any()
            } else {
                view! { <span/> }.into_any()
            }
        })
        .media(),
        Column::new(tr(TextKey::Mode), |r: &WatermarkListRow| {
            let m = watermark_mode_label(r.mode_id);
            view! { <span class=list_style::muted>{m}</span> }.into_any()
        }),
        Column::new(tr(TextKey::Location), |r: &WatermarkListRow| {
            let l = watermark_location_label(r.location_id);
            view! { <span class=list_style::muted>{l}</span> }.into_any()
        }),
    ];

    let row_actions: RowActionsRenderer<WatermarkListRow> = Box::new(move |r| {
        let id = r.id;
        let r_for_delete = r.clone();
        let r_for_copy = r.clone();
        view! {
            <RowActions attr:role="group" attr:aria-description=r.name.clone()>
                <RowActionLink
                    icon=RowIcon::Edit
                    href=format!("/watermarks/{id}")
                    label=tr(TextKey::EditWatermark)
                />
                <RowActionButton
                    icon=RowIcon::Copy
                    label=tr(TextKey::CopyWatermark)
                    on_click=Callback::new(move |()| {
                        copy_source.set(Some(r_for_copy.clone()));
                        copy_name.set(format!("{} {}", tr(TextKey::CopyOf), r_for_copy.name));
                        copy_open.set(true);
                    })
                />
                <RowActionButton
                    icon=RowIcon::Delete
                    label=tr(TextKey::DeleteWatermark)
                    on_click=Callback::new(move |()| {
                        delete_target.set(Some(r_for_delete.clone()));
                        delete_open.set(true);
                    })
                />
            </RowActions>
        }
        .into_any()
    });

    let delete_name =
        Signal::derive(move || delete_target.get().map_or_default(|r| r.name.clone()));

    view! {
        <div class=list_style::panel>
            <PageHeader title=tr(TextKey::Watermarks)>
                <PageAction href="/watermarks/add" label=tr(TextKey::AddWatermark)/>
            </PageHeader>

            <PagedTable
                preference=ROWS
                rows=rows_resource
                columns=columns
                row_actions=Some(row_actions)
                params=params
                total=total
            />

            <DeleteDialog
                dialog_id="watermark-delete-dialog"
                open=delete_open
                focus_cancel=true
                entity_name=delete_name
                on_confirm=Callback::new(move |confirmed: bool| {
                    if confirmed {
                        if let Some(r) = delete_target.get_untracked() {
                            delete_action.dispatch(r.id);
                        }
                    } else {
                        delete_open.set(false);
                    }
                })
            />

            <Modal
                dialog_id="watermark-copy-dialog"
                open=copy_open
                title=tr(TextKey::CopyWatermark).to_string()
                on_close=Callback::new(move |confirmed: bool| {
                    if confirmed {
                        if let Some(src) = copy_source.get_untracked() {
                            copy_action.dispatch((src.id, copy_name.get_untracked()));
                        }
                    } else {
                        copy_open.set(false);
                    }
                })
            >
                <TextField label=tr(TextKey::NewName) value=copy_name/>
            </Modal>
        </div>
    }
}

fn watermark_mode_label(mode: i32) -> &'static str {
    match mode {
        0 => tr(TextKey::NoneOption),
        1 => tr(TextKey::Permanent),
        2 => tr(TextKey::Intermittent),
        3 => tr(TextKey::OpacityExpression),
        _ => tr(TextKey::Unavailable),
    }
}

fn watermark_location_label(location: i32) -> &'static str {
    match location {
        0 => tr(TextKey::BottomRight),
        1 => tr(TextKey::BottomLeft),
        2 => tr(TextKey::TopRight),
        3 => tr(TextKey::TopLeft),
        4 => tr(TextKey::TopMiddle),
        5 => tr(TextKey::RightMiddle),
        6 => tr(TextKey::BottomMiddle),
        7 => tr(TextKey::LeftMiddle),
        8 => tr(TextKey::MiddleCenter),
        _ => tr(TextKey::Unavailable),
    }
}
