#![allow(clippy::too_many_lines)]
use crate::admin::ui::primitives::pagination_preference::{PageSizePreference, STANDARD_SIZES};
use leptos::prelude::*;

use super::preview::ChannelPreviewPlayer;
use crate::admin::i18n::{
    channel_language_label, channel_streaming_mode_label, delete_failed, tr, TextKey,
};
#[cfg(target_arch = "wasm32")]
use crate::admin::server_fns::channels::list_active_channel_numbers;
use crate::admin::server_fns::channels::{
    count_channels, delete_channel, get_channel_watch_data, list_channel_rows,
    stop_channel_session, ChannelListRow, ChannelWatchAvailability, ChannelWatchData,
};
use crate::admin::ui::primitives::{
    dialog::{DeleteDialog, Modal},
    page_header::{PageAction, PageActionKind, PageHeader},
    resource_state::admin_result_view,
    row_actions::{RowActionButton, RowActionLink, RowActions, RowIcon},
    table::{list_style, refresh_after_delete, Column, PageParams, PagedTable, RowActionsRenderer},
    toast::{load_or_notify, use_toast, ToastSeverity},
};

stylance::import_crate_style!(style, "src/admin/pages/channels/list.module.css");

const ROWS: PageSizePreference = PageSizePreference::new("channels", "/channels");
const PAGE_SIZE: u32 = 10;

#[component]
pub fn ChannelsListPage() -> impl IntoView {
    let page_size = ROWS.initial(PAGE_SIZE, &STANDARD_SIZES);
    #[cfg(feature = "ssr")]
    let package = super::package::import_panel();
    #[cfg(not(feature = "ssr"))]
    let package = ();
    let content = Suspend::new(async move {
        let initial = async {
            let rows = list_channel_rows(false, 0, page_size).await?;
            let count = count_channels(false).await?;
            Ok::<_, ServerFnError>((rows, count))
        }
        .await;
        admin_result_view(initial, |(rows, count)| {
            view! { <ChannelsListIsland initial_page_size=page_size initial_rows=rows initial_count=count/> }.into_any()
        })
    });
    view! {
        <div class=style::page data-stitch-surface>
            <section class=format!("{} {}", style::content, list_style::overview)>
                <PageHeader title=tr(TextKey::Channels) subtitle=tr(TextKey::ChannelsDescription)>
                    <PageAction
                        href="/channels/numbers"
                        label=tr(TextKey::EditNumbers)
                        kind=PageActionKind::Secondary
                    />
                    <PageAction
                        href="/channels?package=manage#channel-package"
                        label=tr(TextKey::ChannelPackageManage)
                        kind=PageActionKind::Secondary
                        marker="manage-packages"
                    />
                    <PageAction
                        href="/channels?package=upload#channel-package"
                        label=tr(TextKey::ChannelPackageImport)
                        kind=PageActionKind::Secondary
                        marker="import-package"
                    />
                    <PageAction href="/channels/add" label=tr(TextKey::AddChannel) marker="add-channel"/>
                </PageHeader>
                {package}
                {content}
            </section>
        </div>
    }
}

#[island]
fn ChannelsListIsland(
    initial_page_size: u32,
    initial_rows: Vec<ChannelListRow>,
    initial_count: u64,
) -> impl IntoView {
    let show_disabled = RwSignal::new(false);
    let params = RwSignal::new(PageParams::new(initial_page_size));
    let load_toast = use_toast();
    let rows = RwSignal::new(Some(initial_rows));
    let count = RwSignal::new(Some(initial_count));
    let rows_resource = LocalResource::new(move || {
        let disabled = show_disabled.get();
        let p = params.get();
        async move {
            load_or_notify(
                list_channel_rows(disabled, p.page, p.page_size).await,
                load_toast,
            )
        }
    });
    let count_resource = LocalResource::new(move || {
        let disabled = show_disabled.get();
        async move { load_or_notify(count_channels(disabled).await, load_toast) }
    });
    Effect::new(move |_| {
        if let Some(updated) = rows_resource.get() {
            rows.set(Some(updated));
        }
    });
    Effect::new(move |_| {
        if let Some(updated) = count_resource.get() {
            count.set(Some(updated));
        }
    });
    let total = Signal::derive(move || count.get());

    let delete_action = Action::new(|id: &i64| delete_channel(*id));
    let delete_target: RwSignal<Option<ChannelListRow>> = RwSignal::new(None);
    let delete_open = RwSignal::new(false);
    let preview_data = RwSignal::new(ChannelWatchData::default());
    let preview_open = RwSignal::new(false);
    let preview_request_generation = RwSignal::new(0_u64);

    // Channel numbers with a live transcode session. Mirrors ErsatzTV's
    // `IFFmpegSegmenterService.IsActive` check in `Channels.razor`; ErsatzTV
    // re-renders on the `OnWorkersChanged` event, so we poll the registry the
    // same way the libraries page polls the entity locker (client-side, no
    // SignalR). The set drives the per-row stop-button visibility.
    let active_numbers: RwSignal<Vec<String>> = RwSignal::new(Vec::new());
    #[cfg(target_arch = "wasm32")]
    let active_load_failed = RwSignal::new(false);
    Effect::new(move |_| {
        #[cfg(target_arch = "wasm32")]
        {
            leptos::task::spawn_local(async move {
                loop {
                    match list_active_channel_numbers().await {
                        Ok(numbers) => {
                            active_numbers.set(numbers);
                            active_load_failed.set(false);
                        }
                        Err(error) if !active_load_failed.get_untracked() => {
                            active_load_failed.set(true);
                            load_toast.push(
                                format!("{}: {error}", tr(TextKey::ErrorOccurred)),
                                crate::admin::ui::primitives::toast::ToastSeverity::Error,
                            );
                        }
                        Err(_) => {}
                    }
                    gloo_timers::future::TimeoutFuture::new(1_500).await;
                }
            });
        }
    });

    // Stop the active transcode session for a channel number. The worker tears
    // itself down asynchronously and removes itself from the registry, so the
    // stop button disappears on the next poll tick — matching ErsatzTV, where
    // the icon clears on the `OnWorkersChanged` event after teardown.
    let stop_action = Action::new(|number: &String| {
        let number = number.clone();
        async move { stop_channel_session(number).await }
    });

    Effect::new(move |_| match delete_action.value().get() {
        Some(Ok(())) => {
            count.set(None);
            refresh_after_delete(params, rows_resource);
            count_resource.refetch();
            delete_open.set(false);
        }
        // A failed delete must stay visible: the dialog closes and the
        // localized reason is reported instead of being dropped.
        Some(Err(error)) => {
            load_toast.push(delete_failed(error), ToastSeverity::Error);
            delete_open.set(false);
        }
        None => {}
    });

    let columns: Vec<Column<ChannelListRow>> = vec![
        Column::new(tr(TextKey::Number), |ch: &ChannelListRow| {
            let n = ch.number.clone();
            let enabled = ch.is_enabled;
            let show_in_epg = ch.show_in_epg;
            let label = if !enabled {
                format!("(D) {n}")
            } else if !show_in_epg {
                format!("(H) {n}")
            } else {
                n
            };
            let title = if !enabled {
                tr(TextKey::ChannelDisabled)
            } else if !show_in_epg {
                tr(TextKey::ChannelHiddenFromEpg)
            } else {
                ""
            };
            view! {
                <span
                    class=if enabled { "" } else { style::cell_disabled }
                    title=title
                >
                    {label}
                </span>
            }
            .into_any()
        })
        .lead(),
        Column::new(tr(TextKey::Logo), |ch: &ChannelListRow| {
            let url = ch.logo_url.clone();
            let name = ch.name.clone();
            view! {
                <img
                    src=url
                    class=style::logo_img
                    alt=format!("{name} {}", tr(TextKey::Logo))
                />
            }
            .into_any()
        })
        .media(),
        Column::new(tr(TextKey::Name), |ch: &ChannelListRow| {
            let n = ch.name.clone();
            view! { <span class=style::channel_name>{n}</span> }.into_any()
        })
        .title(),
        Column::new(tr(TextKey::Language), |ch: &ChannelListRow| {
            let language = channel_language_label(&ch.preferred_audio_language_code);
            view! { <span>{language}</span> }.into_any()
        }),
        Column::new(tr(TextKey::Mode), |ch: &ChannelListRow| {
            let m = channel_streaming_mode_label(ch.streaming_mode);
            view! { <span>{m}</span> }.into_any()
        }),
        Column::new(tr(TextKey::FfmpegProfile), |ch: &ChannelListRow| {
            let p = ch.ffmpeg_profile_name.clone();
            view! { <span class=style::profile_name>{p}</span> }.into_any()
        }),
    ];

    let row_actions: RowActionsRenderer<ChannelListRow> = Box::new(move |ch| {
        let id = ch.id;
        let number = ch.number.clone();
        let ch_clone = ch.clone();
        let preview_row = ch.clone();
        let stop_number = number.clone();
        let active_number = number.clone();
        let is_active =
            move || active_numbers.with(|nums| nums.iter().any(|n| n == &active_number));
        let jukebox_enabled = ch.jukebox_enabled;
        let teletext_enabled = ch.teletext_enabled;
        let can_troubleshoot = can_troubleshoot_channel(ch);
        let name = ch.name.clone();
        let action_label = move |key| format!("{} · {name}", tr(key));
        let troubleshoot_href = if can_troubleshoot {
            format!("/system/troubleshooting/playback?channel={id}")
        } else {
            String::new()
        };
        view! {
            <RowActions>
                <RowActionButton
                    icon=RowIcon::Watch
                    label=action_label(TextKey::PreviewChannel)
                    on_click=Callback::new(move |()| {
                        let generation =
                            preview_request_generation.get_untracked().wrapping_add(1);
                        preview_request_generation.set(generation);
                        preview_data.set(watch_data_from_row(&preview_row));
                        preview_open.set(true);
                        let channel_id = preview_row.id;
                        leptos::task::spawn_local(async move {
                            if let Ok(data) = get_channel_watch_data(channel_id).await {
                                if preview_projection_is_current(
                                    preview_open.get_untracked(),
                                    channel_id,
                                    preview_data.with_untracked(|current| current.id),
                                    generation,
                                    preview_request_generation.get_untracked(),
                                ) {
                                    preview_data.set(data);
                                }
                            }
                        });
                    })
                />
                // Always rendered (stable hydration shape); it keeps its slot
                // while hidden, matching ErsatzTV's placeholder, and follows
                // the live-session poll.
                <RowActionButton
                    icon=RowIcon::Stop
                    label=action_label(TextKey::StopTranscodeSession)
                    visible=Signal::derive(is_active)
                    on_click=Callback::new(move |()| {
                        stop_action.dispatch(stop_number.clone());
                    })
                />
                <RowActionLink
                    icon=RowIcon::Edit
                    href=format!("/channels/{id}")
                    label=action_label(TextKey::EditChannel)
                />
                <RowActionLink
                    icon=RowIcon::Jukebox
                    href=format!("/channels/{id}/jukebox")
                    label=action_label(TextKey::JukeboxChannel)
                    hidden=!jukebox_enabled
                    disabled=!jukebox_enabled
                />
                <RowActionLink
                    icon=RowIcon::Teletext
                    href=format!("/channels/{id}/teletext")
                    label=action_label(TextKey::TeletextChannelTitle)
                    hidden=!teletext_enabled
                    disabled=!teletext_enabled
                />
                <RowActionLink
                    icon=RowIcon::Troubleshoot
                    href=troubleshoot_href
                    label=action_label(TextKey::TroubleshootChannel)
                    hidden=!can_troubleshoot
                />
                <RowActionButton
                    icon=RowIcon::Delete
                    label=action_label(TextKey::DeleteChannel)
                    on_click=Callback::new(move |()| {
                        delete_target.set(Some(ch_clone.clone()));
                        delete_open.set(true);
                    })
                />
            </RowActions>
        }
        .into_any()
    });

    view! {
        <div>
            <div class=format!("{} {}", style::table_panel, list_style::panel)>
                <div class=style::table_toolbar>
                    <label class=style::switch_label>
                        <input
                            type="checkbox"
                            class=style::switch_input
                            prop:checked=move || show_disabled.get()
                            on:change=move |e| {
                                // The previous total may allow navigation past the filtered results.
                                count.set(None);
                                params.update(|current| current.page = 0);
                                show_disabled.set(event_target_checked(&e));
                            }
                        />
                        <span class=style::switch_track>
                            <span class=style::switch_thumb/>
                        </span>
                        <span>{tr(TextKey::ShowDisabled)}</span>
                    </label>
                </div>

                <PagedTable
                    preference=ROWS
                    rows=rows
                    total=total
                    params=params
                    columns=columns
                    row_actions=Some(row_actions)
                />
            </div>

            // DeleteDialog is always rendered; visibility is controlled via `open`.
            // A stable DOM shape is required to avoid failed_to_cast_marker_node on hydration.
            <DeleteDialog
                dialog_id="channel-delete-dialog"
                focus_cancel=true
                open=delete_open
                entity_name=Signal::derive(move || {
                    delete_target.get().map_or_default(|ch| ch.name.clone())
                })
                on_confirm=Callback::new(move |confirmed: bool| {
                    if let Some(ch) = delete_target.get_untracked() {
                        if confirmed {
                            delete_action.dispatch(ch.id);
                        } else {
                            delete_open.set(false);
                        }
                    } else {
                        delete_open.set(false);
                    }
                })
            />
            <Modal
                dialog_id="channel-preview-dialog"
                open=preview_open
                title=tr(TextKey::ChannelPreview).to_owned()
                on_close=Callback::new(move |open_full: bool| {
                    preview_request_generation
                        .set(preview_request_generation.get_untracked().wrapping_add(1));
                    if open_full {
                        let id = preview_data.with_untracked(|data| data.id);
                        set_browser_location(&format!("/channels/{id}/watch"));
                    }
                })
                confirm_label=Some(tr(TextKey::OpenFullPlayer))
                cancel_label=Some(tr(TextKey::Close))
                wide=true
            >
                <ChannelPreviewPlayer
                    data=preview_data
                    compact=true
                    active=Signal::derive(move || preview_open.get())
                />
            </Modal>
        </div>
    }
}

fn watch_data_from_row(row: &ChannelListRow) -> ChannelWatchData {
    ChannelWatchData {
        id: row.id,
        number: row.number.clone(),
        name: row.name.clone(),
        logo_url: row.logo_url.clone(),
        ffmpeg_profile_name: row.ffmpeg_profile_name.clone(),
        streaming_mode: row.streaming_mode,
        availability: if !row.is_enabled {
            ChannelWatchAvailability::Disabled
        } else if row.playout_count == 0 {
            ChannelWatchAvailability::NoPlayout
        } else {
            ChannelWatchAvailability::NotCurrentlyAiring
        },
        ..ChannelWatchData::default()
    }
}

const fn preview_projection_is_current(
    is_open: bool,
    requested_channel_id: i64,
    current_channel_id: i64,
    request_generation: u64,
    current_generation: u64,
) -> bool {
    is_open
        && requested_channel_id == current_channel_id
        && request_generation == current_generation
}

#[cfg(target_arch = "wasm32")]
fn set_browser_location(path: &str) {
    if let Some(window) = web_sys::window() {
        let _ = window.location().set_href(path);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn set_browser_location(_path: &str) {}

fn can_troubleshoot_channel(channel: &ChannelListRow) -> bool {
    channel.is_enabled && channel.playout_count > 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(is_enabled: bool, playout_count: i64) -> ChannelListRow {
        ChannelListRow {
            is_enabled,
            playout_count,
            ..ChannelListRow::default()
        }
    }

    #[test]
    fn troubleshoot_action_matches_ersatztv_visibility_rule() {
        assert!(can_troubleshoot_channel(&row(true, 1)));
        assert!(!can_troubleshoot_channel(&row(true, 0)));
        assert!(!can_troubleshoot_channel(&row(false, 1)));
    }

    #[test]
    fn stale_or_closed_preview_projections_are_rejected() {
        assert!(preview_projection_is_current(true, 42, 42, 3, 3));
        assert!(!preview_projection_is_current(false, 42, 42, 3, 3));
        assert!(!preview_projection_is_current(true, 41, 42, 3, 3));
        assert!(!preview_projection_is_current(true, 42, 42, 2, 3));
    }
}
