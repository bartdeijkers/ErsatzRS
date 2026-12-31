use ersatzrs_time::Timelike;
use leptos::html;
use leptos::prelude::*;

use crate::admin::i18n::{tr, TextKey};
use crate::admin::server_fns::channels::ChannelWatchProgramme;

use super::preview::{programme_time, programme_title};

stylance::import_crate_style!(style, "src/admin/pages/channels/guide.module.css");

const BASE_PIXELS_PER_MINUTE: i64 = 6;
const DEFAULT_VIEWPORT_MINUTES: i64 = 3 * 60;
const DEFAULT_ZOOM_PERCENT: i64 = 100;
const ZOOM_STEP: i64 = 10;

#[derive(Clone, Debug, Default)]
pub struct GuideChannel {
    pub id: i64,
    pub number: String,
    pub name: String,
    pub logo_url: String,
    pub is_active: bool,
    pub programmes: Vec<ChannelWatchProgramme>,
    pub block_programmes: Vec<ChannelWatchProgramme>,
}

#[derive(Clone, Debug, Default)]
pub struct GuideSnapshot {
    pub generated_at: String,
    pub window_start: String,
    pub window_finish: String,
    pub channels: Vec<GuideChannel>,
}

#[component]
#[allow(clippy::too_many_lines)]
pub fn EpgGuideGrid(snapshot: RwSignal<GuideSnapshot>) -> impl IntoView {
    let scroll_ref = NodeRef::<html::Div>::new();
    let zoom_percent = RwSignal::new(DEFAULT_ZOOM_PERCENT);
    let positioned = RwSignal::new(false);
    // Keep choices across the 30-second data refresh even when storage is disabled.
    let preferences = StoredValue::new(std::collections::HashMap::<i64, bool>::new());
    let move_now = move || {
        scroll_to_now(scroll_ref, snapshot, zoom_percent.get_untracked());
    };
    Effect::new(move |_| {
        if !positioned.get() && snapshot.with(|data| !data.window_start.is_empty()) {
            positioned.set(true);
            move_now();
        }
    });
    let move_viewport = move |delta: i64| {
        step_timeline(scroll_ref, delta, zoom_percent.get_untracked());
    };
    let zoom_by = move |delta: i64| {
        let next = (zoom_percent.get_untracked() + delta).clamp(50, 200);
        update_zoom(scroll_ref, zoom_percent, next);
    };
    let hour = tr(TextKey::EpgHourUnit);

    view! {
        <section class=style::guide data-epg-grid>
            <div class=style::controls>
                <div class=style::zoom_controls>
                    <span class=style::visible_label>{tr(TextKey::EpgZoom)}</span>
                    <button type="button" aria-label=tr(TextKey::EpgZoomOut)
                        disabled=move || { zoom_percent.get() <= 50 }
                        on:click=move |_| zoom_by(-ZOOM_STEP)>"−"</button>
                    <input
                        class=style::scrubber
                        type="range"
                        min="50"
                        max="200"
                        step=ZOOM_STEP
                        prop:value=move || zoom_percent.get()
                        aria-label=tr(TextKey::EpgZoom)
                        on:input=move |event| {
                            if let Ok(value) = event_target_value(&event).parse::<i64>() {
                                update_zoom(scroll_ref, zoom_percent, value.clamp(50, 200));
                            }
                        }
                    />
                    <span class=style::visible_time data-zoom-value>
                        {move || format!("{}%", zoom_percent.get())}
                    </span>
                    <button type="button" aria-label=tr(TextKey::EpgZoomIn)
                        disabled=move || { zoom_percent.get() >= 200 }
                        on:click=move |_| zoom_by(ZOOM_STEP)>"+"</button>
                </div>
                <div class=style::step_controls>
                    <button type="button" on:click=move |_| move_viewport(-120)>{format!("-2{hour}")}</button>
                    <button type="button" on:click=move |_| move_viewport(-60)>{format!("-1{hour}")}</button>
                    <button class=style::now_button type="button" on:click=move |_| move_now()>
                        {tr(TextKey::EpgNow)}
                    </button>
                    <button type="button" on:click=move |_| move_viewport(120)>{format!("+2{hour}")}</button>
                    <button type="button" on:click=move |_| move_viewport(240)>{format!("+4{hour}")}</button>
                </div>
            </div>

            <div
                node_ref=scroll_ref
                class=style::scroll
                role="grid"
                tabindex="0"
                aria-label=tr(TextKey::ProgrammeGuide)
                on:keydown=move |event| {
                    match event.key().as_str() {
                        "ArrowLeft" => move_viewport(-15),
                        "ArrowRight" => move_viewport(15),
                        "PageUp" => move_viewport(-DEFAULT_VIEWPORT_MINUTES),
                        "PageDown" => move_viewport(DEFAULT_VIEWPORT_MINUTES),
                        "Home" => move_viewport(-snapshot.with(window_minutes)),
                        "End" => move_viewport(snapshot.with(window_minutes)),
                        _ => return,
                    }
                    event.prevent_default();
                }
            >
                <div class=style::track>
                    <div class=style::ruler role="row">
                        <div class=style::corner role="columnheader">{tr(TextKey::Channels)}</div>
                        <div
                            class=style::time_track
                            data-epg-time-track
                            style=move || format!(
                                "--quarter-hour-width:{}px;width:{}px",
                                scaled_minutes(15, zoom_percent.get()),
                                scaled_minutes(snapshot.with(window_minutes), zoom_percent.get())
                            )
                        >
                            {move || snapshot.with(|data| hour_ticks(data, zoom_percent.get()))
                                .into_iter().map(|(left, label)| {
                                view! {
                                    <span class=style::hour_tick style=format!("left:{left}px")>
                                        {label}
                                    </span>
                                }
                            }).collect_view()}
                            <span
                                class=style::now_line data-epg-now-line
                                style=move || format!(
                                    "left:{}px",
                                    snapshot.with(|data| {
                                        now_line_left_pixels(data, zoom_percent.get())
                                    })
                                )
                                aria-hidden="true"
                            ></span>
                        </div>
                    </div>

                    <div
                        class=style::empty
                        style:display=move || {
                            if snapshot.with(|data| !data.generated_at.is_empty() && data.channels.is_empty()) { "" } else { "none" }
                        }
                    >
                        {tr(TextKey::NoEpgChannels)}
                    </div>

                    {move || snapshot.with(|data| data.channels.clone()).into_iter().map(
                        |channel| {
                            let channel_href = format!("/channels/{}/watch", channel.id);
                            let mut channel_label = format!("{} · {}", channel.number, channel.name);
                            if channel.is_active {
                                channel_label.push_str(" · ");
                                channel_label.push_str(tr(TextKey::ContentVariantLive));
                            }
                            let id = channel.id;
                            let can_switch = !channel.block_programmes.is_empty();
                            let show_blocks = RwSignal::new(can_switch && preferences.with_value(|m| {
                                m.get(&id).copied().unwrap_or_else(|| read_block_preference(id))
                            }));
                            let switch_label = format!("{} · {}", tr(TextKey::EpgBlockNames), channel.name);
                            let programmes = channel.programmes;
                            let blocks = channel.block_programmes;
                            view! {
                                <div class=style::lane role="row" data-channel-id=channel.id>
                                    <div class=style::channel>
                                        <a
                                            class=style::channel_link
                                            href=channel_href.clone()
                                            role="rowheader"
                                            aria-label=channel_label.clone() title=channel_label
                                        >
                                            <span class=style::number>{channel.number}</span>
                                            <img src=(!channel.logo_url.is_empty()).then_some(channel.logo_url) alt=""/>
                                            <span class=style::channel_identity>
                                                <strong>{channel.name}</strong>
                                                <small
                                                    class=style::active
                                                    style:display={if channel.is_active { "" } else { "none" }}
                                                >
                                                    {tr(TextKey::ContentVariantLive)}
                                                </small>
                                            </span>
                                        </a>
                                        {can_switch.then(|| view! {
                                            <label class=style::mode>
                                                <input type="checkbox" role="switch" aria-label=switch_label
                                                    prop:checked=move || show_blocks.get()
                                                    on:change=move |event| {
                                                        let enabled = event_target_checked(&event);
                                                        preferences.update_value(|m| { m.insert(id, enabled); });
                                                        show_blocks.set(enabled);
                                                        save_block_preference(id, enabled);
                                                    }
                                                />
                                                {tr(TextKey::EpgBlockNames)}
                                            </label>
                                        })}
                                    </div>
                                    <div
                                        class=style::lane_track
                                        style=move || {
                                            let zoom = zoom_percent.get();
                                            format!(
                                                "--quarter-hour-width:{}px;width:{}px",
                                                scaled_minutes(15, zoom),
                                                scaled_minutes(snapshot.with(window_minutes), zoom),
                                            )
                                        }
                                    >
                                        {move || {
                                            let items = if show_blocks.get() { &blocks } else { &programmes };
                                            items.iter().map(|item| {
                                                programme_cell(item, &channel_href, snapshot, zoom_percent)
                                            }).collect_view()
                                        }}
                                        <span
                                            class=style::now_line
                                            style=move || format!(
                                                "left:{}px",
                                                snapshot.with(|data| {
                                                    now_line_left_pixels(data, zoom_percent.get())
                                                })
                                            )
                                            aria-hidden="true"
                                        ></span>
                                    </div>
                                </div>
                            }
                        }
                    ).collect_view()}
                </div>
            </div>
        </section>
    }
}

fn programme_cell(
    programme: &ChannelWatchProgramme,
    channel_href: &str,
    snapshot: RwSignal<GuideSnapshot>,
    zoom_percent: RwSignal<i64>,
) -> impl IntoView + use<> {
    let geometry_programme = StoredValue::new(programme.clone());
    let title = programme_title(programme);
    let time = format!(
        "{}–{}",
        programme_time(&programme.start),
        programme_time(&programme.finish)
    );
    let label = filler_label(programme.filler_kind);
    let programme_href = channel_href.to_owned();
    let tooltip = format!("{title} · {time}");
    view! {
        <a
            class=style::programme
            href=programme_href
            role="gridcell"
            data-gap=programme.is_gap.to_string()
            data-filler-kind=programme.filler_kind
            data-current=programme.is_current.to_string()
            aria-current=programme.is_current.then_some("time")
            style=move || {
                let geometry = snapshot.with(|data| {
                    geometry_programme.with_value(|programme| {
                        programme_geometry(
                            data,
                            programme,
                            zoom_percent.get(),
                        )
                    })
                });
                format!(
                    "left:{}px;width:{}px;display:{}",
                    geometry.0,
                    geometry.1,
                    if geometry.1 == 0 { "none" } else { "grid" }
                )
            }
            title=tooltip
        >
            <span class=style::details>
                <span
                    class=style::filler_label
                    style:display=move || {
                        let width = snapshot.with(|data| {
                            geometry_programme.with_value(|programme| {
                                programme_geometry(
                                    data,
                                    programme,
                                    zoom_percent.get(),
                                ).1
                            })
                        });
                        if !label.is_empty() && width >= 48 {
                            ""
                        } else {
                            "none"
                        }
                    }
                >
                    {label}
                </span>
                <strong>{title}</strong>
                <small>{time}</small>
            </span>
        </a>
    }
}

fn read_block_preference(id: i64) -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|window| window.local_storage().ok().flatten())
            .and_then(|storage| {
                storage
                    .get_item(&format!("ersatzrs.epg.blocks.{id}"))
                    .ok()
                    .flatten()
            })
            .as_deref()
            == Some("true")
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = id;
        false
    }
}

fn save_block_preference(id: i64, enabled: bool) {
    #[cfg(target_arch = "wasm32")]
    if let Some(storage) =
        web_sys::window().and_then(|window| window.local_storage().ok().flatten())
    {
        let _ = storage.set_item(&format!("ersatzrs.epg.blocks.{id}"), &enabled.to_string());
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (id, enabled);
}

pub(super) fn parse_time(
    value: &str,
) -> Option<ersatzrs_time::DateTime<ersatzrs_time::FixedOffset>> {
    ersatzrs_time::DateTime::parse_from_rfc3339(value).ok()
}

fn window_minutes(snapshot: &GuideSnapshot) -> i64 {
    let (Some(start), Some(finish)) = (
        parse_time(&snapshot.window_start),
        parse_time(&snapshot.window_finish),
    ) else {
        return 26 * 60;
    };
    (finish - start).num_minutes().max(DEFAULT_VIEWPORT_MINUTES)
}

#[cfg(any(target_arch = "wasm32", test))]
fn max_visible_start_minutes(snapshot: &GuideSnapshot) -> i64 {
    window_minutes(snapshot).saturating_sub(DEFAULT_VIEWPORT_MINUTES)
}

#[cfg(any(target_arch = "wasm32", test))]
fn default_visible_start_minutes(snapshot: &GuideSnapshot) -> i64 {
    let (Some(start), Some(now)) = (
        parse_time(&snapshot.window_start),
        parse_time(&snapshot.generated_at),
    ) else {
        return 60;
    };
    ((now - start).num_minutes() - 60).clamp(0, max_visible_start_minutes(snapshot))
}

#[cfg(test)]
fn visible_time_in_timezone<Tz>(
    snapshot: &GuideSnapshot,
    offset_minutes: i64,
    timezone: &Tz,
) -> String
where
    Tz: ersatzrs_time::TimeZone,
    Tz::Offset: std::fmt::Display,
{
    parse_time(&snapshot.window_start).map_or_else(String::new, |start| {
        (start + ersatzrs_time::Duration::minutes(offset_minutes))
            .with_timezone(timezone)
            .format("%H:%M")
            .to_string()
    })
}

fn hour_ticks(snapshot: &GuideSnapshot, zoom_percent: i64) -> Vec<(i64, String)> {
    hour_ticks_in_timezone(snapshot, zoom_percent, &ersatzrs_time::Local)
}

fn hour_ticks_in_timezone<Tz>(
    snapshot: &GuideSnapshot,
    zoom_percent: i64,
    timezone: &Tz,
) -> Vec<(i64, String)>
where
    Tz: ersatzrs_time::TimeZone,
    Tz::Offset: std::fmt::Display,
{
    let Some(start) = parse_time(&snapshot.window_start) else {
        return Vec::new();
    };
    let total = window_minutes(snapshot);
    let first = 60 - i64::from(start.with_timezone(timezone).time().minute());
    (first..=total)
        .step_by(60)
        .map(|minute| {
            (
                scaled_duration(
                    ersatzrs_time::Duration::minutes(minute)
                        - ersatzrs_time::Duration::seconds(i64::from(start.time().second())),
                    zoom_percent,
                ),
                (start + ersatzrs_time::Duration::minutes(minute))
                    .with_timezone(timezone)
                    .format("%H:%M")
                    .to_string(),
            )
        })
        .collect()
}

fn now_line_left_pixels(snapshot: &GuideSnapshot, zoom_percent: i64) -> i64 {
    let (Some(start), Some(now)) = (
        parse_time(&snapshot.window_start),
        parse_time(&snapshot.generated_at),
    ) else {
        return 0;
    };
    scaled_duration(now - start, zoom_percent)
}

fn programme_geometry(
    snapshot: &GuideSnapshot,
    programme: &ChannelWatchProgramme,
    zoom_percent: i64,
) -> (i64, i64) {
    let (Some(window_start), Some(window_finish), Some(start), Some(finish)) = (
        parse_time(&snapshot.window_start),
        parse_time(&snapshot.window_finish),
        parse_time(&programme.start),
        parse_time(&programme.finish),
    ) else {
        return (0, pixels_per_minute(zoom_percent));
    };
    let clipped_start = start.max(window_start);
    let clipped_finish = finish.min(window_finish);
    if clipped_finish <= clipped_start {
        return (0, 0);
    }
    // Project both boundaries independently so adjacent short items share an edge.
    let left = scaled_duration(clipped_start - window_start, zoom_percent);
    let right = scaled_duration(clipped_finish - window_start, zoom_percent);
    (left, (right - left).max(1))
}

fn scaled_duration(duration: ersatzrs_time::Duration, zoom_percent: i64) -> i64 {
    duration.num_milliseconds().max(0) * BASE_PIXELS_PER_MINUTE * zoom_percent / 6_000_000
}

const fn pixels_per_minute(zoom_percent: i64) -> i64 {
    BASE_PIXELS_PER_MINUTE * zoom_percent / 100
}

const fn scaled_minutes(minutes: i64, zoom_percent: i64) -> i64 {
    minutes * BASE_PIXELS_PER_MINUTE * zoom_percent / 100
}

const fn filler_label(kind: i32) -> &'static str {
    match kind {
        1 => "PRE",
        2 => "MID",
        3 => "POST",
        4 => "TAIL",
        5 => "FALLBACK",
        99 => "GUIDE",
        100 => "DECO",
        _ => "",
    }
}

#[cfg(target_arch = "wasm32")]
fn timeline_width(element: &web_sys::HtmlDivElement) -> i64 {
    let labels = element
        .query_selector("[role=columnheader]")
        .ok()
        .flatten()
        .map_or(0, |column| column.client_width());
    i64::from((element.client_width() - labels).max(0))
}

fn scroll_to_now(node_ref: NodeRef<html::Div>, snapshot: RwSignal<GuideSnapshot>, zoom: i64) {
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = node_ref.get() {
        // Keep one hour of history when it fits, and the marker in view on phones.
        let left = snapshot.with_untracked(|data| {
            let default = scaled_minutes(default_visible_start_minutes(data), zoom);
            default.max(now_line_left_pixels(data, zoom) - timeline_width(&element) / 3)
        });
        element.set_scroll_left(i32::try_from(left).unwrap_or(i32::MAX));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (node_ref, snapshot, zoom);
}

fn step_timeline(node_ref: NodeRef<html::Div>, delta: i64, zoom: i64) {
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = node_ref.get() {
        let left = i64::from(element.scroll_left()) + scaled_minutes(delta, zoom);
        let max = i64::from(element.scroll_width() - element.client_width()).max(0);
        element.set_scroll_left(i32::try_from(left.clamp(0, max)).unwrap_or(i32::MAX));
    }
    #[cfg(not(target_arch = "wasm32"))]
    let _ = (node_ref, delta, zoom);
}

fn update_zoom(node_ref: NodeRef<html::Div>, zoom: RwSignal<i64>, next_zoom: i64) {
    #[cfg(target_arch = "wasm32")]
    if let Some(element) = node_ref.get() {
        let old_zoom = zoom.get_untracked();
        let timeline_viewport = timeline_width(&element);
        let next_scroll = zoomed_scroll_left(
            i64::from(element.scroll_left()),
            timeline_viewport,
            old_zoom,
            next_zoom,
        );
        zoom.set(next_zoom);
        leptos::leptos_dom::helpers::request_animation_frame(move || {
            let max_scroll =
                i64::from(element.scroll_width()).saturating_sub(i64::from(element.client_width()));
            let next_scroll = next_scroll.clamp(0, max_scroll.max(0));
            element.set_scroll_left(i32::try_from(next_scroll).unwrap_or(i32::MAX));
        });
    } else {
        zoom.set(next_zoom);
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = node_ref;
        zoom.set(next_zoom);
    }
}

#[cfg(any(target_arch = "wasm32", test))]
fn zoomed_scroll_left(
    scroll_left: i64,
    timeline_viewport: i64,
    old_zoom: i64,
    new_zoom: i64,
) -> i64 {
    let viewport = timeline_viewport.max(0);
    let old_zoom = old_zoom.max(1);
    let center_pixels = scroll_left.max(0).saturating_add(viewport / 2);
    center_pixels
        .saturating_mul(new_zoom.max(1))
        .saturating_div(old_zoom)
        .saturating_sub(viewport / 2)
        .max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> GuideSnapshot {
        GuideSnapshot {
            generated_at: "2026-07-26T10:00:00+00:00".to_owned(),
            window_start: "2026-07-26T08:00:00+00:00".to_owned(),
            window_finish: "2026-07-27T10:00:00+00:00".to_owned(),
            channels: Vec::new(),
        }
    }

    #[test]
    fn three_hour_default_viewport_starts_one_hour_before_now_and_clamps() {
        let data = snapshot();
        assert_eq!(window_minutes(&data), 1_560);
        assert_eq!(default_visible_start_minutes(&data), 60);
        assert_eq!(max_visible_start_minutes(&data), 1_380);
    }

    #[test]
    fn programme_geometry_scales_with_zoom() {
        let programme = ChannelWatchProgramme {
            start: "2026-07-26T07:30:00+00:00".to_owned(),
            finish: "2026-07-26T09:00:00+00:00".to_owned(),
            ..ChannelWatchProgramme::default()
        };
        assert_eq!(
            programme_geometry(&snapshot(), &programme, DEFAULT_ZOOM_PERCENT),
            (0, 360)
        );
        assert_eq!(programme_geometry(&snapshot(), &programme, 50), (0, 180));
    }

    #[test]
    fn adjacent_subminute_programmes_share_a_boundary_at_every_zoom() {
        let data = snapshot();
        let mut programme = ChannelWatchProgramme {
            start: "2026-07-26T08:00:15Z".to_owned(),
            finish: "2026-07-26T08:00:50Z".to_owned(),
            ..ChannelWatchProgramme::default()
        };
        for zoom in (50..=200).step_by(10) {
            let (left, width) = programme_geometry(&data, &programme, zoom);
            let next = ChannelWatchProgramme {
                start: programme.finish.clone(),
                finish: "2026-07-26T08:01:40Z".to_owned(),
                ..ChannelWatchProgramme::default()
            };
            assert_eq!(left + width, programme_geometry(&data, &next, zoom).0);
        }
        programme.finish.clone_from(&data.window_start);
        assert_eq!(programme_geometry(&data, &programme, 100), (0, 0));
    }

    #[test]
    fn zoom_preserves_the_temporal_viewport_center() {
        assert_eq!(zoomed_scroll_left(360, 720, 100, 150), 720);
        assert_eq!(zoomed_scroll_left(720, 720, 150, 50), 0);
        assert_eq!(zoomed_scroll_left(1_800, 720, 200, 50), 180);
    }

    #[test]
    fn zoom_at_the_start_clamps_negative_scroll_to_zero() {
        assert_eq!(zoomed_scroll_left(0, 720, 100, 50), 0);
    }

    #[test]
    fn hour_ticks_and_now_line_use_loaded_window() {
        let data = snapshot();
        assert_eq!(
            hour_ticks_in_timezone(&data, DEFAULT_ZOOM_PERCENT, &ersatzrs_time::Utc)[0],
            (360, "09:00".to_owned())
        );
        assert_eq!(now_line_left_pixels(&data, DEFAULT_ZOOM_PERCENT), 720);
    }

    #[test]
    fn visible_window_and_ruler_use_local_time_including_fractional_offsets() {
        let data = snapshot();
        let timezone = ersatzrs_time::FixedOffset::east_opt(5 * 60 * 60 + 30 * 60).unwrap();

        assert_eq!(visible_time_in_timezone(&data, 60, &timezone), "14:30");
        assert_eq!(
            hour_ticks_in_timezone(&data, DEFAULT_ZOOM_PERCENT, &timezone)[0],
            (180, "14:00".to_owned())
        );
    }

    #[test]
    fn every_filler_kind_has_a_semantic_label() {
        assert_eq!(
            [1, 2, 3, 4, 5, 99, 100]
                .into_iter()
                .map(filler_label)
                .collect::<Vec<_>>(),
            ["PRE", "MID", "POST", "TAIL", "FALLBACK", "GUIDE", "DECO"]
        );
    }
}
