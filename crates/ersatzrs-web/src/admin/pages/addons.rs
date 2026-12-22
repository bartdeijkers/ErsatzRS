#![allow(clippy::too_many_lines)]

mod official_source;
mod sources;

use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_addon_contract::{
    AddonDependency, AddonPanel, AddonPanelBlock, AddonPermissions, AddonSettingDefinition,
    AddonSettingKind, CAPABILITY_MEDIA_LIST_IMPORT_V1, CAPABILITY_MEDIA_LIST_LIST_V1,
    CAPABILITY_MEDIA_LIST_LIST_V2, CAPABILITY_MEDIA_LIST_LIST_V3, CAPABILITY_MEDIA_LIST_LIST_V4,
    CAPABILITY_MEDIA_LIST_LIST_V5, CAPABILITY_MEDIA_LIST_LIST_V6,
};
use leptos::prelude::*;
use leptos_router::hooks::{use_params_map, use_query_map};

use crate::admin::i18n::{provide_i18n_context, tr, use_i18n, TextKey};
use crate::admin::server_fns::addons::load_addon_detail;
use crate::admin::server_fns::addons::{
    check_addon_package, disable_addon_package, enable_addon_package, install_addon_package,
    load_addon_overview, save_addon_configuration, save_addon_detail_wait_settings,
    set_default_remote_stream_addon, uninstall_addon_package, AddonDetail,
    AddonDetailWaitSettingsForm, AddonOverview, AddonRepositoryRow, AddonSettingEditor,
    AddonSettingRow, AddonToolMaintenanceRow, AvailableAddonRow, InstalledAddonRow,
};
use crate::admin::ui::primitives::dialog::Modal;
use crate::admin::ui::primitives::help_disclosure::HelpDisclosure;
use crate::admin::ui::primitives::resource_state::AdminErrorState;
use crate::admin::ui::primitives::settings_navigation::{
    SettingsPageLayout, SettingsPageLayoutForPath,
};
use crate::admin::ui::primitives::table::{list_style, style as table_style, CompleteTable};
use crate::admin::ui::primitives::toast::{load_or_notify, use_toast, ToastSeverity, ToastStore};

stylance::import_crate_style!(style, "src/admin/pages/addons.module.css");
#[component]
pub fn AddonsSettingsPage() -> impl IntoView {
    let query = use_query_map();
    let (initial_view, initial_search, initial_filter) = query.with_untracked(|params| {
        (
            params
                .get("view")
                .filter(|value| {
                    matches!(
                        value.as_str(),
                        "installed" | "browse" | "updates" | "sources"
                    )
                })
                .unwrap_or_else(|| "installed".to_owned()),
            params.get("search").unwrap_or_default(),
            params.get("state").unwrap_or_else(|| "all".to_owned()),
        )
    });
    match load_addon_overview_initial() {
        Ok(Some(overview)) if initial_view == "sources" => {
            let route = query.with_untracked(|params| sources::SourceRoute {
                official: params.get("official").unwrap_or_default(),
                result: params.get("sources_result").unwrap_or_default(),
                review: params.get("review"),
                repository: params.get("repository"),
                remove: params.get("remove"),
                confirm_trust: params.get("trust").as_deref() == Some("enable"),
                advanced: params.get("advanced").as_deref() == Some("1"),
            });
            view! { <SettingsPageLayout>{sources::page(overview, &route)}</SettingsPageLayout> }
                .into_any()
        }
        Ok(initial_overview) => view! {
            <SettingsPageLayout>
                <AddonsSettingsIsland
                    initial_view
                    initial_search
                    initial_filter
                    initial_overview
                />
            </SettingsPageLayout>
        }
        .into_any(),
        Err(error) => view! {
            <SettingsPageLayout><AdminErrorState error/></SettingsPageLayout>
        }
        .into_any(),
    }
}

fn load_addon_overview_initial() -> Result<Option<AddonOverview>, String> {
    #[cfg(feature = "ssr")]
    {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(load_addon_overview())
                .map(Some)
                .map_err(|error| error.to_string())
        })
    }
    #[cfg(not(feature = "ssr"))]
    {
        Ok(None)
    }
}

#[component]
pub fn AddonDetailPage() -> impl IntoView {
    let params = use_params_map();
    let query = use_query_map();
    let addon_id = params.with_untracked(|params| params.get("addon_id").unwrap_or_default());
    let source = query.with_untracked(|params| params.get("source"));
    match load_addon_detail_initial(addon_id) {
        Ok(Some(detail)) => {
            let installed_from_file = detail.installed.is_some()
                && query.with_untracked(|params| {
                    params.get("sources_result").as_deref() == Some("package-installed")
                });
            view! { <AddonDetailIsland detail source installed_from_file/> }.into_any()
        }
        Ok(None) => view! {
            <SettingsPageLayout>
                <div class=style::not_found>
                    <h1>{tr(TextKey::AddonNotFound)}</h1>
                    <a href="/settings/addons">{tr(TextKey::BackToAddons)}</a>
                </div>
            </SettingsPageLayout>
        }
        .into_any(),
        Err(error) => view! {
            <SettingsPageLayout><AdminErrorState error/></SettingsPageLayout>
        }
        .into_any(),
    }
}

fn load_addon_detail_initial(addon_id: String) -> Result<Option<AddonDetail>, String> {
    #[cfg(feature = "ssr")]
    {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(load_addon_detail(addon_id))
                .map_err(|error| error.to_string())
        })
    }
    #[cfg(not(feature = "ssr"))]
    {
        let _ = addon_id;
        Ok(None)
    }
}

#[island]
fn AddonsSettingsIsland(
    initial_view: String,
    initial_search: String,
    initial_filter: String,
    initial_overview: Option<AddonOverview>,
) -> impl IntoView {
    provide_i18n_context();
    let toast = use_toast();
    let overview: LocalResource<AddonOverview> =
        LocalResource::new(
            move || async move { load_or_notify(load_addon_overview().await, toast) },
        );
    let wait = initial_overview
        .as_ref()
        .map_or_else(AddonDetailWaitSettingsForm::default, |data| {
            data.detail_wait
        });
    let current = RwSignal::new(initial_overview);
    let detail_wait = DetailWaitEditor {
        minimum: RwSignal::new(wait.minimum_seconds.to_string()),
        maximum: RwSignal::new(wait.maximum_seconds.to_string()),
        save: Action::new(move |form: &AddonDetailWaitSettingsForm| {
            save_addon_detail_wait_settings(*form)
        }),
    };
    Effect::new(move |_| {
        if let Some(value) = overview.get() {
            // Keep the focused filter and unsaved pacing values during a late refresh.
            if current.with_untracked(|previous| previous.as_ref() == Some(&value)) {
                return;
            }
            if current.with_untracked(Option::is_none) {
                detail_wait
                    .minimum
                    .set(value.detail_wait.minimum_seconds.to_string());
                detail_wait
                    .maximum
                    .set(value.detail_wait.maximum_seconds.to_string());
            }
            current.set(Some(value));
        }
    });

    let default_remote_stream_action =
        Action::new(move |addon_id: &String| set_default_remote_stream_addon(addon_id.clone()));
    Effect::new(move |_| {
        action_result(default_remote_stream_action.value().get(), overview, toast);
    });
    Effect::new(move |_| match detail_wait.save.value().get() {
        Some(Ok(())) => {
            toast.push(tr(TextKey::Saved).to_owned(), ToastSeverity::Success);
            overview.refetch();
        }
        Some(Err(error)) => toast.push(error.to_string(), ToastSeverity::Error),
        None => {}
    });

    let view_name = initial_view.clone();
    let search_value = initial_search.clone();
    let filter_value = initial_filter.clone();
    view! {
        <section class=style::page data-stitch-surface data-testid="addons-settings-page">
            <header class=style::page_header>
                <div>
                    <h1>{tr(TextKey::Addons)}</h1>
                </div>
            </header>

            {move || current.with(|snapshot| {
                snapshot.as_ref().map(|data| manager_body(
                    data,
                    &view_name,
                    &search_value,
                    &filter_value,
                    detail_wait,
                    toast,
                    default_remote_stream_action,
                ))
            })}

        </section>
    }
}

#[derive(Clone, Copy)]
struct DetailWaitEditor {
    minimum: RwSignal<String>,
    maximum: RwSignal<String>,
    save: Action<AddonDetailWaitSettingsForm, Result<(), ServerFnError>>,
}

fn manager_body(
    data: &AddonOverview,
    view_name: &str,
    search_value: &str,
    filter_value: &str,
    detail_wait: DetailWaitEditor,
    toast: ToastStore,
    default_remote_stream_action: Action<String, Result<(), ServerFnError>>,
) -> AnyView {
    let installed_count = data.installed.len();
    let installed_by_id = data
        .installed
        .iter()
        .map(|item| (item.addon_id.as_str(), item))
        .collect::<BTreeMap<_, _>>();
    let is_update = |offer: &AvailableAddonRow| {
        installed_by_id
            .get(offer.addon.id.as_str())
            .is_some_and(|item| can_update_from_offer(item, offer))
    };
    let available_count = data.available.len();
    let query = search_value.trim().to_lowercase();
    let repository_tiers = data
        .repositories
        .iter()
        .map(|repository| (repository.id.clone(), repository.kind.clone()))
        .collect::<BTreeMap<_, _>>();
    let installed_rows = data
        .installed
        .iter()
        .filter(|item| addon_matches(&localized(&item.manifest.name), &item.addon_id, &query))
        .filter(|item| match filter_value {
            "enabled" => item.enabled,
            "disabled" => !item.enabled,
            "local" | "sideloaded" | "legacy" => item.trust_tier == filter_value,
            _ => true,
        })
        .cloned()
        .collect::<Vec<_>>();
    let repository_filter = filter_value.strip_prefix("repository:");
    let repository_label = repository_filter
        .and_then(|id| {
            data.repositories
                .iter()
                .find(|repository| repository.id == id)
        })
        .map_or_default(|repository| repository.name.clone());
    let browse_rows = data
        .available
        .iter()
        .filter(|item| repository_filter.is_none_or(|id| item.repository_id == id))
        .filter(|item| addon_matches(&localized(&item.addon.name), &item.addon.id, &query))
        .filter(|item| match filter_value {
            "compatible" => item.host_compatible && item.package_available,
            "incompatible" => !item.host_compatible || !item.package_available,
            _ => true,
        })
        .cloned()
        .collect::<Vec<_>>();
    let update_rows = browse_rows
        .iter()
        .filter(|offer| is_update(offer))
        .cloned()
        .collect::<Vec<_>>();
    // Only an enabled package that can actually play a remote stream may be the
    // fallback, mirroring the check the save path enforces server-side.
    let remote_stream_addons = data
        .installed
        .iter()
        .filter(|item| item.enabled && item.manifest.has_remote_stream_play_capability())
        .map(|item| (item.addon_id.clone(), localized(&item.manifest.name)))
        .collect::<Vec<_>>();
    let default_remote_stream_addon = data.default_remote_stream_addon.clone().unwrap_or_default();

    view! {
        {manager_tabs(data, view_name)}

        <form class=style::filters method="get" style:display=if view_name == "sources" { "none" } else { "" }>
            <input type="hidden" name="view" value=view_name.to_owned()/>
            <label for="addon-search">{tr(TextKey::SearchAddons)}
                <input id="addon-search" class=style::search type="search" name="search" value=search_value.to_owned()/>
            </label>
            <label for="addon-state">{tr(TextKey::Status)}
                <select id="addon-state" class=style::select name="state">
                    <option value="all" selected=filter_value == "all">{tr(TextKey::AllStatuses)}</option>
                    <option value=filter_value.to_owned() disabled=repository_filter.is_none() hidden=repository_filter.is_none() selected=repository_filter.is_some()>{repository_label}</option>
                    {filter_options(view_name, filter_value)}
                </select>
            </label>
            <button class=style::btn_primary type="submit">{tr(TextKey::Search)}</button>
        </form>

        <section style:display=if view_name == "installed" { "" } else { "none" }>
            <p class=style::empty_setup hidden=installed_count != 0>
                {tr(TextKey::AddonsSetupHelp)}" "<a href="/settings/addons?view=sources#install-from-file">{tr(TextKey::InstallFromFile)}</a>
            </p>
            {addon_table(installed_rows.into_iter().map(installed_row).collect(), manager_empty_message(installed_count, TextKey::AddonsNoneInstalled))}
            <form
                class=style::pacing
                aria-labelledby="addon-detail-wait-title"
                data-testid="addon-detail-wait-settings"
                on:submit=move |event| {
                    event.prevent_default();
                    let minimum = detail_wait.minimum.get_untracked().trim().parse::<i32>();
                    let maximum = detail_wait.maximum.get_untracked().trim().parse::<i32>();
                    match (minimum, maximum) {
                        (Ok(minimum_seconds), Ok(maximum_seconds))
                            if minimum_seconds > 0
                                && maximum_seconds > 0
                                && minimum_seconds <= maximum_seconds =>
                        {
                            detail_wait.save.dispatch(AddonDetailWaitSettingsForm {
                                minimum_seconds,
                                maximum_seconds,
                            });
                        }
                        _ => toast.push(
                            tr(TextKey::AddonDetailWaitInvalid).to_owned(),
                            ToastSeverity::Error,
                        ),
                    }
                }
            >
                <div>
                    <h2 id="addon-detail-wait-title">{tr(TextKey::AddonDetailWait)}</h2>
                    <p id="addon-detail-wait-help" class=style::section_help>
                        {tr(TextKey::AddonDetailWaitHelp)}
                    </p>
                </div>
                <div class=style::detail_wait_fields>
                    <label for="addon-detail-wait-minimum">
                        {format!("{} ({})", tr(TextKey::MinimumDetailWait), tr(TextKey::Seconds))}
                        <input
                            id="addon-detail-wait-minimum"
                            data-testid="addon-detail-wait-minimum"
                            type="number"
                            min="1"
                            max="2147483647"
                            step="1"
                            required
                            aria-describedby="addon-detail-wait-help"
                            value=detail_wait.minimum.get_untracked()
                            prop:value=move || detail_wait.minimum.get()
                            on:input=move |event| detail_wait.minimum.set(event_target_value(&event))
                        />
                    </label>
                    <label for="addon-detail-wait-maximum">
                        {format!("{} ({})", tr(TextKey::MaximumDetailWait), tr(TextKey::Seconds))}
                        <input
                            id="addon-detail-wait-maximum"
                            data-testid="addon-detail-wait-maximum"
                            type="number"
                            min="1"
                            max="2147483647"
                            step="1"
                            required
                            aria-describedby="addon-detail-wait-help"
                            value=detail_wait.maximum.get_untracked()
                            prop:value=move || detail_wait.maximum.get()
                            on:input=move |event| detail_wait.maximum.set(event_target_value(&event))
                        />
                    </label>
                    <button
                        type="submit"
                        class=style::btn_primary
                        disabled=move || detail_wait.save.pending().get()
                    >{tr(TextKey::Save)}</button>
                </div>
            </form>
            // A routing preference over installed add-ons, so it lives with
            // the add-ons it chooses between rather than with source trust.
            <div class=style::section data-testid="default-remote-stream-addon">
                <div class=style::section_header>
                    <h2>{tr(TextKey::DefaultRemoteStreamAddon)}</h2>
                    <select
                        class=style::select
                        aria-label=tr(TextKey::DefaultRemoteStreamAddon)
                        on:change=move |event| {
                            default_remote_stream_action.dispatch(event_target_value(&event));
                        }
                    >
                        <option value="" selected=default_remote_stream_addon.is_empty()>{tr(TextKey::NoneOption)}</option>
                        {remote_stream_addons.into_iter().map(|(addon_id, name)| {
                            let selected = addon_id == default_remote_stream_addon;
                            view! { <option value=addon_id selected=selected>{name}</option> }
                        }).collect_view()}
                    </select>
                </div>
                <div class=style::section_divider></div>
                <p class=style::section_help>{tr(TextKey::DefaultRemoteStreamAddonHelp)}</p>
            </div>
        </section>
        <section style:display=if view_name == "browse" { "" } else { "none" }>
            {addon_table(browse_rows.into_iter().map(|item| {
                let trust = repository_tiers.get(&item.repository_id).cloned();
                available_row(item, trust)
            }).collect(), manager_empty_message(available_count, TextKey::AddonsNoneAvailable))}
            <p class=style::empty_setup hidden=available_count != 0>
                {tr(TextKey::AddonsSetupHelp)}" "<a href="/settings/addons?view=sources#install-from-file">{tr(TextKey::InstallFromFile)}</a>
            </p>
        </section>
        <section style:display=if view_name == "updates" { "" } else { "none" }>
            {addon_table(update_rows.into_iter().map(|item| {
                let trust = repository_tiers.get(&item.repository_id).cloned();
                available_row(item, trust)
            }).collect(), updates_empty_message(search_value, filter_value))}
        </section>

    }
    .into_any()
}

/// Render a stored RFC 3339 scan time as a plain local-looking stamp.
fn refresh_timestamp(value: Option<&str>) -> String {
    value
        .and_then(|value| ersatzrs_time::DateTime::parse_from_rfc3339(value).ok())
        .map_or_else(
            || tr(TextKey::NeverRefreshed).to_owned(),
            |stamp| {
                stamp
                    .with_timezone(&ersatzrs_time::Local)
                    .format("%Y-%m-%d %H:%M")
                    .to_string()
            },
        )
}

fn manager_tabs(data: &AddonOverview, view_name: &str) -> AnyView {
    let installed: BTreeMap<_, _> = data
        .installed
        .iter()
        .map(|item| (&item.addon_id, item))
        .collect();
    let updates: BTreeSet<_> = data
        .available
        .iter()
        .filter(|offer| {
            installed
                .get(&offer.addon.id)
                .is_some_and(|item| can_update_from_offer(item, offer))
        })
        .map(|offer| &offer.addon.id)
        .collect();
    let enabled = data.installed.iter().filter(|item| item.enabled).count();
    view! {
        <nav class=style::tabs aria-label=tr(TextKey::Addons)>
            {manager_tab("installed", tr(TextKey::InstalledAddons), Some(format!("{enabled}/{}", installed.len())), view_name)}
            {manager_tab("browse", tr(TextKey::BrowseAddons), None, view_name)}
            {manager_tab("updates", tr(TextKey::AddonUpdates), Some(updates.len().to_string()), view_name)}
            {manager_tab("sources", tr(TextKey::AddonSources), Some(data.repositories.len().to_string()), view_name)}
        </nav>
    }.into_any()
}

/// One manager tab, optionally carrying the count of what it holds.
///
/// The counts used to sit in a four-card summary band above the tabs, which
/// spent a quarter of the viewport restating what the tab strip already names.
/// `Installed add-ons` carries both of its numbers as `enabled/installed`;
/// `Browse add-ons` carries none, because an offer total says nothing about
/// this server.
fn manager_tab(
    view: &'static str,
    label: &'static str,
    count: Option<String>,
    selected: &str,
) -> AnyView {
    let href = format!("/settings/addons?view={view}");
    let label = match count {
        Some(count) => format!("{label} ({count})"),
        None => label.to_owned(),
    };
    view! { <a href=href aria-current=(selected == view).then_some("page") class=if selected == view { style::tab_active } else { style::tab }>{label}</a> }.into_any()
}

fn filter_options(view_name: &str, selected: &str) -> AnyView {
    if view_name == "installed" {
        view! {
            <option value="enabled" selected=selected == "enabled">{tr(TextKey::Enabled)}</option>
            <option value="disabled" selected=selected == "disabled">{tr(TextKey::Disabled)}</option>
            <option value="local" selected=selected == "local">{tr(TextKey::Local)}</option>
            <option value="sideloaded" selected=selected == "sideloaded">{tr(TextKey::Sideloaded)}</option>
            <option value="legacy" selected=selected == "legacy">{tr(TextKey::LegacyUnmanaged)}</option>
        }
        .into_any()
    } else {
        view! {
            <option value="compatible" selected=selected == "compatible">{tr(TextKey::AvailableAddons)}</option>
            <option value="incompatible" selected=selected == "incompatible">{tr(TextKey::Incompatible)}</option>
        }
        .into_any()
    }
}

/// Empty-state text for the Updates view.
///
/// An empty Updates list means two different things. With a search or state
/// filter applied it means the filter excluded everything, which is what
/// `NoAddonsMatch` says. Unfiltered it means there is genuinely nothing to
/// update — reporting that as a filter miss reads like the view is broken, so
/// say so plainly instead. The other views have no such second meaning: an
/// unfiltered empty Installed or Browse list is not good news to report.
fn updates_empty_message(search_value: &str, filter_value: &str) -> &'static str {
    if search_value.trim().is_empty() && filter_value == "all" {
        tr(TextKey::AddonsUpToDate)
    } else {
        tr(TextKey::NoAddonsMatch)
    }
}

fn manager_empty_message(total: usize, empty: TextKey) -> &'static str {
    tr(if total == 0 {
        empty
    } else {
        TextKey::NoAddonsMatch
    })
}

fn addon_table(rows: Vec<AnyView>, empty: &'static str) -> AnyView {
    if rows.is_empty() {
        return view! { <p class=style::empty>{empty}</p> }.into_any();
    }
    view! {
        <div class=list_style::panel data-asset-list>
            <div class=table_style::wrapper>
                <div class=table_style::scroll>
                    <CompleteTable headers=vec![TextKey::Addon, TextKey::Summary, TextKey::Source, TextKey::Version, TextKey::Status]>
                        {rows}
                    </CompleteTable>
                </div>
            </div>
        </div>
    }
    .into_any()
}

fn addon_title(name: &str, id: String, icon: Option<String>) -> AnyView {
    view! {
        <td class=table_style::td_title>
            <div class=style::identity>
                {addon_icon(icon, name)}
                <div><strong>{name.to_owned()}</strong><div class=style::identifier>{id}</div></div>
            </div>
        </td>
    }
    .into_any()
}

fn installed_row(item: InstalledAddonRow) -> AnyView {
    let name = localized(&item.manifest.name);
    let summary = localized(&item.manifest.summary);
    let href = format!("/settings/addons/{}", item.addon_id);
    view! {
        <tr class=table_style::tr data-testid="installed-addon-row">
            {addon_title(&name, item.addon_id, item.icon_url)}
            <td class=table_style::td data-label=tr(TextKey::Summary)>{summary}</td>
            <td class=table_style::td data-label=tr(TextKey::Source)><div>{status_badge(&item.trust_tier)}</div></td>
            <td class=table_style::td data-label=tr(TextKey::Version)><span class=style::version>{item.version}</span></td>
            <td class=table_style::td data-label=tr(TextKey::Status)>
                <div class=style::badges>
                    {status_badge(if item.enabled { "enabled" } else { "disabled" })}
                    {item.last_check_code.map(|code| status_badge(&code))}
                </div>
            </td>
            <td class=table_style::td_actions>
                <div data-row-actions><a class=style::row_link href=href aria-description=name>{tr(TextKey::Settings)}</a></div>
            </td>
        </tr>
    }
    .into_any()
}

fn available_row(item: AvailableAddonRow, trust: Option<String>) -> AnyView {
    let name = localized(&item.addon.name);
    let summary = localized(&item.addon.summary);
    let href = format!(
        "/settings/addons/{}?source={}",
        item.addon.id, item.repository_id
    );
    view! {
        <tr class=table_style::tr data-testid="available-addon-row">
            {addon_title(&name, item.addon.id, item.icon_url)}
            <td class=table_style::td data-label=tr(TextKey::Summary)>{summary}</td>
            <td class=table_style::td data-label=tr(TextKey::Source)>
                <div>
                    {trust.map(|trust| status_badge(&trust))}
                    <div class=style::identifier>{item.repository_id}</div>
                </div>
            </td>
            <td class=table_style::td data-label=tr(TextKey::Version)><span class=style::version>{item.addon.version.to_string()}</span></td>
            <td class=table_style::td data-label=tr(TextKey::Status)>
                <div class=style::badges>
                    {(item.host_compatible && item.package_available).then(|| status_badge("ready"))}
                    {(!item.host_compatible).then(|| status_badge("incompatible"))}
                    {(!item.package_available).then(|| status_badge("unavailable"))}
                </div>
            </td>
            <td class=table_style::td_actions>
                <div data-row-actions><a class=style::row_link href=href aria-description=name>{tr(TextKey::AddonOverview)}</a></div>
            </td>
        </tr>
    }
    .into_any()
}

fn addon_icon(url: Option<String>, name: &str) -> AnyView {
    let placeholder = name
        .chars()
        .next()
        .unwrap_or('#')
        .to_uppercase()
        .to_string();
    match url {
        Some(url) => view! { <img class=style::icon src=url alt="" loading="lazy"/> }.into_any(),
        None => view! { <div class=style::icon_placeholder aria-hidden="true">{placeholder}</div> }
            .into_any(),
    }
}

fn status_badge(code: &str) -> AnyView {
    let normalized = code.to_ascii_lowercase();
    let class = if matches!(
        normalized.as_str(),
        "ready" | "enabled" | "verified" | "official"
    ) {
        style::badge_good
    } else if matches!(
        normalized.as_str(),
        "unverified" | "sideloaded" | "warning" | "disabled"
    ) {
        style::badge_warn
    } else {
        style::badge_neutral
    };
    let label = match normalized.as_str() {
        "verified" => tr(TextKey::Verified).to_owned(),
        "unverified" => tr(TextKey::Unverified).to_owned(),
        "sideloaded" => tr(TextKey::Sideloaded).to_owned(),
        "enabled" => tr(TextKey::Enabled).to_owned(),
        "disabled" => tr(TextKey::Disabled).to_owned(),
        "official" => tr(TextKey::Official).to_owned(),
        "local" => tr(TextKey::Local).to_owned(),
        "checkout" => tr(TextKey::GitCheckout).to_owned(),
        "bundle" => tr(TextKey::OfflineBundle).to_owned(),
        "legacy" => tr(TextKey::LegacyUnmanaged).to_owned(),
        "ready" => tr(TextKey::Available).to_owned(),
        "warning" => tr(TextKey::Warning).to_owned(),
        "incompatible" => tr(TextKey::Incompatible).to_owned(),
        "unavailable" => tr(TextKey::PackageUnavailable).to_owned(),
        _ => code.to_owned(),
    };
    view! { <span class=format!("{} {}", style::badge, class)>{label}</span> }.into_any()
}

fn addon_matches(name: &str, id: &str, query: &str) -> bool {
    query.is_empty()
        || name.to_lowercase().contains(query)
        || id.to_ascii_lowercase().contains(query)
}

#[island]
fn AddonDetailIsland(
    detail: AddonDetail,
    source: Option<String>,
    installed_from_file: bool,
) -> impl IntoView {
    provide_i18n_context();
    let toast = use_toast();
    let install_confirm = RwSignal::new(false);
    let toggle_confirm = RwSignal::new(false);
    let uninstall_confirm = RwSignal::new(false);
    let selected_offer = select_offer(&detail, source.as_deref());
    let installed = detail.installed.clone();
    let addon_id = detail.addon_id.clone();
    let adopt_source = installed
        .as_ref()
        .is_some_and(|item| item.requires_source_adoption);
    let install_target = selected_offer.as_ref().and_then(|offer| {
        Some(InstallOffer {
            repository_id: offer.repository_id.clone(),
            addon_id: offer.addon.id.clone(),
            adopt_source,
            review_token: offer.review_token.clone()?,
        })
    });

    let install_action = Action::new(move |offer: &InstallOffer| {
        install_addon_package(
            offer.repository_id.clone(),
            offer.addon_id.clone(),
            offer.adopt_source,
            offer.review_token.clone(),
        )
    });
    let feedback = AddonDetailFeedback {
        enabled: RwSignal::new(installed.as_ref().is_some_and(|item| item.enabled)),
        unavailable_tool: RwSignal::new(None),
        saving: RwSignal::new(false),
        status: RwSignal::new(
            installed
                .as_ref()
                .map_or_else(|| "—".to_owned(), installed_check_message),
        ),
        checked_at: RwSignal::new(
            installed
                .as_ref()
                .and_then(|item| item.last_check_at.as_deref())
                .map_or_default(format_check_timestamp),
        ),
    };
    let check_action = Action::new(move |id: &String| {
        let id = id.clone();
        async move {
            check_addon_package(id.clone()).await?;
            load_addon_detail(id)
                .await?
                .and_then(|detail| detail.installed)
                .ok_or_else(|| ServerFnError::new(tr(TextKey::RequestFailed)))
        }
    });
    let enable_action = Action::new(move |id: &String| enable_addon_package(id.clone()));
    let disable_action = Action::new(move |id: &String| disable_addon_package(id.clone()));
    let uninstall_action =
        Action::new(move |id: &String| uninstall_addon_package(id.clone(), false));
    action_reload_effect(install_action.value().into(), toast);
    action_reload_effect(disable_action.value().into(), toast);
    action_reload_effect(uninstall_action.value().into(), toast);
    let executable_keys: Vec<_> = installed
        .iter()
        .flat_map(|item| &item.manifest.settings)
        .filter(|definition| definition.kind == AddonSettingKind::Executable)
        .map(|definition| definition.key.clone())
        .collect();
    let check_keys = executable_keys.clone();
    Effect::new(move |_| match check_action.value().get() {
        Some(Ok(installed)) => {
            feedback.unavailable_tool.set(None);
            feedback.status.set(installed_check_message(&installed));
            feedback.checked_at.set(
                installed
                    .last_check_at
                    .as_deref()
                    .map_or_default(format_check_timestamp),
            );
            feedback.enabled.set(installed.enabled);
        }
        Some(Err(error)) => {
            feedback.check_failed(&error, &check_keys);
        }
        None => {}
    });
    Effect::new(move |_| match enable_action.value().get() {
        Some(Ok(message)) => {
            toast.push(message, ToastSeverity::Success);
            reload_page();
        }
        Some(Err(error)) => {
            feedback.check_failed(&error, &executable_keys);
            toast.push(feedback.status.get_untracked(), ToastSeverity::Error);
        }
        None => {}
    });

    let (
        name,
        summary,
        icon_url,
        version,
        trust,
        source_id,
        _compatible,
        permissions,
        dependencies,
        license,
        source_url,
    ) = detail_identity(&detail, selected_offer.as_ref());
    let is_installed = installed.is_some();
    let update_available = match (&installed, &selected_offer) {
        (Some(installed), Some(offer)) => can_update_from_offer(installed, offer),
        (None, Some(_)) => true,
        _ => false,
    };
    let offer_status = match selected_offer.as_ref() {
        Some(offer) if !offer.host_compatible => "incompatible",
        Some(offer) if offer.package_available => "ready",
        _ => "unavailable",
    };
    let can_install = offer_status == "ready" && update_available && install_target.is_some();
    let supports_import = supports_media_list_import(&permissions.0);
    let import_list_href = format!("/media/addon-lists/add?addon_id={addon_id}");
    let selected_offer_note = is_installed
        .then(|| {
            selected_offer.as_ref().map(|offer| {
                format!(
                    "{} {} · {} {}",
                    tr(TextKey::AvailableVersion),
                    offer.addon.version,
                    tr(TextKey::Source),
                    offer.repository_id
                )
            })
        })
        .flatten();
    let stored = installed.as_ref().map_or_default(|item| {
        item.settings
            .iter()
            .cloned()
            .map(|setting| (setting.key.clone(), setting))
            .collect::<BTreeMap<_, _>>()
    });
    let setting_definitions = installed
        .as_ref()
        .map_or_default(|item| item.manifest.settings.clone());
    let panels = installed
        .as_ref()
        .map_or_default(|item| item.manifest.panels.clone());
    let addon_id_for_check = addon_id.clone();
    let addon_id_for_settings = addon_id.clone();
    let addon_id_for_toggle = addon_id.clone();
    let addon_id_for_uninstall = addon_id.clone();
    let summary_for_modal = summary.clone();
    let modal_name = selected_offer
        .as_ref()
        .map_or_else(|| name.clone(), |offer| localized(&offer.addon.name));
    let modal_version = selected_offer
        .as_ref()
        .map_or_else(|| version.clone(), |offer| offer.addon.version.to_string());
    let modal_source = selected_offer
        .as_ref()
        .map_or_else(|| source_id.clone(), |offer| offer.repository_id.clone());
    let modal_trust = detail
        .repositories
        .iter()
        .find(|repository| repository.id == modal_source)
        .map_or_else(|| trust.clone(), |repository| repository.kind.clone());
    let official_offer = modal_trust == "official";
    let install_permissions =
        selected_offer.map(|offer| (offer.addon.capabilities, offer.addon.permissions));
    let toggle_permissions = permissions.clone();
    let install_label = if adopt_source {
        TextKey::AdoptAddonSource
    } else if is_installed {
        TextKey::UpdateAddon
    } else {
        TextKey::Install
    };

    view! {
        <SettingsPageLayoutForPath current_path="/settings/addons">
            <section class=style::detail data-stitch-surface data-testid="addon-detail-page">
                <p role="status" hidden=!installed_from_file>{tr(TextKey::FilePackageInstalled)}</p>
            <a class=style::back href="/settings/addons">{"← "}{tr(TextKey::BackToAddons)}</a>
            <header class=style::detail_hero>
                {addon_icon(icon_url, &name)}
                <div class=style::detail_heading>
                    <h1>{name}</h1>
                    <p>{summary.clone()}</p>
                    <div class=style::badges>{status_badge(&trust)}{move || status_badge(if feedback.enabled.get() { "enabled" } else if is_installed { "disabled" } else { offer_status })}</div>
                    <p class=style::muted>{format!("{} · {} {} · {} {}", addon_id, tr(TextKey::Version), version, tr(TextKey::Source), source_id)}</p>
                    {selected_offer_note.map(|note| view! { <p class=style::muted>{note}</p> })}
                </div>
                <div class=style::hero_actions>
                    <a
                        class=style::btn_primary
                        href=import_list_href
                        style:display=move || if feedback.enabled.get() && supports_import { "inline-flex" } else { "none" }
                    >{tr(TextKey::ImportAList)}</a>
                    <button type="button" class=style::btn_primary disabled=!can_install on:click=move |_| install_confirm.set(true)>
                        {tr(install_label)}
                    </button>
                    <button type="button" class=style::btn_secondary disabled=move || !is_installed || feedback.saving.get() || check_action.pending().get() on:click=move |_| toggle_confirm.set(true)>
                        {move || if feedback.enabled.get() { tr(TextKey::Disable) } else { tr(TextKey::Enable) }}
                    </button>
                    <button type="button" class=style::btn_secondary disabled=move || !is_installed || feedback.saving.get() || check_action.pending().get() on:click=move |_| { check_action.dispatch(addon_id_for_check.clone()); }>{move || if check_action.pending().get() { tr(TextKey::AddonCheckPending) } else { tr(TextKey::Check) }}</button>
                    <button type="button" class=style::btn_danger disabled=!is_installed on:click=move |_| uninstall_confirm.set(true)>{tr(TextKey::Uninstall)}</button>
                </div>
            </header>

            <nav class=style::detail_tabs aria-label=tr(TextKey::Addon)>
                <a href="#overview">{tr(TextKey::AddonOverview)}</a>
                <a href="#configuration">{tr(TextKey::Configuration)}</a>
                <a href="#status">{tr(TextKey::Status)}</a>
            </nav>

            <section id="overview" class=style::detail_section>
                <h2>{tr(TextKey::AddonOverview)}</h2>
                <dl class=style::facts>
                    <dt>{tr(TextKey::Version)}</dt><dd>{version}</dd>
                    <dt>{tr(TextKey::Source)}</dt><dd>{source_id}</dd>
                    <dt>{tr(TextKey::License)}</dt><dd>{license}</dd>
                    <dt>{tr(TextKey::Capabilities)}</dt><dd>{permissions.0.join(", ")}</dd>
                </dl>
                // Distinct from the `Source` fact above, which names the
                // repository this add-on came from; this points at the
                // manifest's public source-code URL.
                <a
                    class=style::source_link
                    href=source_url
                    target="_blank"
                    rel="noopener noreferrer"
                >{tr(TextKey::ViewSourceCode)}</a>
                {permissions_view(&permissions.0, &permissions.1)}
                {dependencies_view(&dependencies)}
                <div class=style::offer_list>
                    {detail.offers.into_iter().map(|offer| {
                        let href = format!("/settings/addons/{}?source={}", offer.addon.id, offer.repository_id);
                        view! { <a href=href>{format!("{} · {}", offer.repository_id, offer.addon.version)}</a> }
                    }).collect_view()}
                </div>
            </section>

            <section id="configuration" class=style::detail_section>
                <h2>{tr(TextKey::Configuration)}</h2>
                <div class=style::settings_grid>
                    {setting_definitions.into_iter().map(|definition| setting_editor(
                        addon_id_for_settings.clone(),
                        installed.as_ref().is_some_and(|item| {
                            item.manifest.is_jukebox_cooldown_setting(&definition.key)
                                || item.manifest.is_jukebox_graphics_setting(&definition.key)
                        }),
                        definition.clone(),
                        stored.get(&definition.key).cloned(),
                        feedback,
                        check_action.pending().into(),
                    )).collect_view()}
                </div>
            </section>

            <section id="status" class=style::detail_section>
                <h2>{tr(TextKey::Status)}</h2>
                <p role="status" aria-busy=move || check_action.pending().get()>{move || if check_action.pending().get() { tr(TextKey::AddonCheckPending).to_owned() } else { feedback.status.get() }}</p>
                <p class=style::muted>{move || feedback.checked_at.get()}</p>
                <div data-testid="addon-tool-maintenance" hidden=permissions.1.tool_update.is_empty()>
                    <h3>{tr(TextKey::AddonToolMaintenance)}</h3>
                    <p hidden=installed.as_ref().is_some_and(|item| !item.tool_maintenance.is_empty())>{tr(TextKey::AddonToolMaintenanceNone)}</p>
                    {installed.as_ref().into_iter().flat_map(|item| &item.tool_maintenance).map(|attempt| {
                        let status = addon_tool_maintenance_status(attempt);
                        let remediation = crate::admin::i18n::addon_tool_maintenance_diagnostic(attempt.diagnostic_code.as_deref());
                        view! {
                            <article data-tool-key=attempt.tool_key.clone()>
                                <h4>{attempt.tool_key.clone()}</h4>
                                <p data-testid="addon-tool-maintenance-status">{tr(status)}</p>
                                <p>{format!("{}: {} → {}", tr(TextKey::Version), attempt.before_version.as_deref().unwrap_or("—"), attempt.after_version.as_deref().unwrap_or("—"))}</p>
                                <p class=style::muted>{attempt.updated_at.clone()}</p>
                                <p data-testid="addon-tool-maintenance-remediation" hidden=remediation.is_none()>{remediation.map_or_default(tr)}</p>
                                <p hidden=attempt.diagnostic_code.as_deref().ne(&Some("tool-cleanup-required"))>
                                    <code data-testid="addon-tool-offline-recovery-command">{crate::admin::i18n::ADDON_TOOL_OFFLINE_RECOVERY_COMMAND}</code>
                                </p>
                            </article>
                        }
                    }).collect_view()}
                </div>
            </section>

            {panels.into_iter().map(panel_view).collect_view()}

            <Modal dialog_id="addon-install-dialog" open=install_confirm title=format!("{} · {} {}", tr(install_label), modal_name, modal_version) on_close=Callback::new(move |confirmed| {
                if confirmed {
                    if let Some(target) = install_target.clone() { install_action.dispatch(target); }
                }
            })>
                <p>{format!("{}: {} · {}: {}", tr(TextKey::Source), modal_source, tr(TextKey::Status), modal_trust)}</p>
                <p style:display=if adopt_source { "block" } else { "none" }>{tr(TextKey::LegacyAdoptionHelp)}</p>
                <p hidden=is_installed>{tr(TextKey::InstallLeavesDisabled)}</p>
                <p hidden=official_offer>{tr(TextKey::ThirdPartyRepositoryWarning)}</p>
                {install_permissions.as_ref().map(|(capabilities, permissions)| permissions_view(capabilities, permissions))}
            </Modal>
            <Modal dialog_id="addon-toggle-dialog" open=toggle_confirm title=Signal::derive(move || if feedback.enabled.get() { tr(TextKey::Disable).to_owned() } else { tr(TextKey::Enable).to_owned() }) on_close=Callback::new(move |confirmed| {
                if confirmed {
                    if feedback.enabled.get_untracked() { disable_action.dispatch(addon_id_for_toggle.clone()); } else { enable_action.dispatch(addon_id_for_toggle.clone()); }
                }
            })>
                <p>{summary_for_modal.clone()}</p>
                <p style:display=move || if feedback.enabled.get() { "none" } else { "block" }>{tr(TextKey::EnableActivatesPermissions)}</p>
                {permissions_view(&toggle_permissions.0, &toggle_permissions.1)}
            </Modal>
            <Modal dialog_id="addon-uninstall-dialog" open=uninstall_confirm title=tr(TextKey::Uninstall).to_owned() destructive=true on_close=Callback::new(move |confirmed| {
                if confirmed { uninstall_action.dispatch(addon_id_for_uninstall.clone()); }
            })><p>{tr(TextKey::ThisActionCannotBeUndone)}</p></Modal>
            </section>
        </SettingsPageLayoutForPath>
    }
}

fn supports_media_list_import(capabilities: &[String]) -> bool {
    capabilities.iter().any(|capability| {
        matches!(
            capability.as_str(),
            CAPABILITY_MEDIA_LIST_IMPORT_V1
                | CAPABILITY_MEDIA_LIST_LIST_V1
                | CAPABILITY_MEDIA_LIST_LIST_V2
                | CAPABILITY_MEDIA_LIST_LIST_V3
                | CAPABILITY_MEDIA_LIST_LIST_V4
                | CAPABILITY_MEDIA_LIST_LIST_V5
                | CAPABILITY_MEDIA_LIST_LIST_V6
        )
    })
}

#[derive(Clone)]
struct InstallOffer {
    repository_id: String,
    addon_id: String,
    adopt_source: bool,
    review_token: String,
}

fn can_update_from_offer(installed: &InstalledAddonRow, offer: &AvailableAddonRow) -> bool {
    if !installed.requires_source_adoption
        && installed.repository_id.as_deref() != Some(&offer.repository_id)
    {
        return false;
    }
    semver::Version::parse(&installed.version).is_ok_and(|version| {
        offer.addon.version > version
            || (installed.requires_source_adoption && offer.addon.version == version)
    })
}

fn select_offer(detail: &AddonDetail, source: Option<&str>) -> Option<AvailableAddonRow> {
    if let Some(source) = source {
        return detail
            .offers
            .iter()
            .find(|offer| offer.repository_id == source)
            .cloned();
    }
    detail
        .installed
        .as_ref()
        .and_then(|installed| installed.repository_id.as_deref())
        .and_then(|source| {
            detail
                .offers
                .iter()
                .find(|offer| offer.repository_id == source)
        })
        .or_else(|| {
            detail
                .offers
                .iter()
                .find(|offer| offer.host_compatible && offer.package_available)
        })
        .or_else(|| detail.offers.first())
        .cloned()
}

#[allow(clippy::type_complexity)]
fn detail_identity(
    detail: &AddonDetail,
    offer: Option<&AvailableAddonRow>,
) -> (
    String,
    String,
    Option<String>,
    String,
    String,
    String,
    bool,
    (Vec<String>, AddonPermissions),
    Vec<AddonDependency>,
    String,
    String,
) {
    if let Some(installed) = &detail.installed {
        return (
            localized(&installed.manifest.name),
            localized(&installed.manifest.summary),
            installed.icon_url.clone(),
            installed.version.clone(),
            installed.trust_tier.clone(),
            installed.repository_id.clone().unwrap_or_else(|| {
                tr(if installed.requires_source_adoption {
                    TextKey::Removed
                } else {
                    TextKey::Sideloaded
                })
                .to_owned()
            }),
            true,
            (
                installed
                    .manifest
                    .capabilities
                    .iter()
                    .map(|item| item.id.clone())
                    .collect(),
                installed.manifest.permissions.clone(),
            ),
            installed.manifest.dependencies.clone(),
            installed.manifest.license.clone(),
            installed.manifest.source_url.clone(),
        );
    }
    let Some(offer) = offer else {
        return (
            detail.addon_id.clone(),
            String::new(),
            None,
            String::new(),
            "unverified".to_owned(),
            String::new(),
            false,
            (Vec::new(), AddonPermissions::default()),
            Vec::new(),
            String::new(),
            String::new(),
        );
    };
    let trust = detail
        .repositories
        .iter()
        .find(|repository| repository.id == offer.repository_id)
        .map_or_else(|| "local".to_owned(), |repository| repository.kind.clone());
    (
        localized(&offer.addon.name),
        localized(&offer.addon.summary),
        offer.icon_url.clone(),
        offer.addon.version.to_string(),
        trust,
        offer.repository_id.clone(),
        offer.host_compatible && offer.package_available,
        (
            offer.addon.capabilities.clone(),
            offer.addon.permissions.clone(),
        ),
        offer.addon.dependencies.clone(),
        offer.addon.license.clone(),
        offer.addon.source_url.clone(),
    )
}

fn action_result(
    result: Option<Result<(), ServerFnError>>,
    overview: LocalResource<AddonOverview>,
    toast: ToastStore,
) {
    match result {
        Some(Ok(())) => overview.refetch(),
        Some(Err(error)) => toast.push(error.to_string(), ToastSeverity::Error),
        None => {}
    }
}

fn action_reload_effect(value: Signal<Option<Result<(), ServerFnError>>>, toast: ToastStore) {
    Effect::new(move |_| match value.get() {
        Some(Ok(())) => reload_page(),
        Some(Err(error)) => toast.push(error.to_string(), ToastSeverity::Error),
        None => {}
    });
}

#[derive(Clone, Copy)]
struct AddonDetailFeedback {
    enabled: RwSignal<bool>,
    unavailable_tool: RwSignal<Option<String>>,
    saving: RwSignal<bool>,
    status: RwSignal<String>,
    checked_at: RwSignal<String>,
}

impl AddonDetailFeedback {
    fn check_failed(self, error: &ServerFnError, executables: &[String]) {
        let (message, key) =
            crate::admin::i18n::addon_check_error_text(use_i18n(), &error.to_string(), executables);
        self.unavailable_tool.set(key);
        self.status.set(message);
        // A preflight failure has no persisted check timestamp.
        self.checked_at.set(String::new());
    }
}

fn installed_check_message(item: &InstalledAddonRow) -> String {
    crate::admin::i18n::addon_check_message(
        item.last_check_code.as_deref(),
        item.last_check_message.as_deref().unwrap_or("—"),
        item.last_check_tool_update.as_ref(),
    )
}

fn format_check_timestamp(value: &str) -> String {
    ersatzrs_time::DateTime::parse_from_rfc3339(value).map_or_else(
        |_| String::new(),
        |timestamp| {
            timestamp
                .with_timezone(&ersatzrs_time::Utc)
                .format("%Y-%m-%d %H:%M:%S UTC")
                .to_string()
        },
    )
}

fn setting_editor(
    addon_id: String,
    host_setting: bool,
    definition: AddonSettingDefinition,
    stored: Option<AddonSettingRow>,
    feedback: AddonDetailFeedback,
    checking: Signal<bool>,
) -> AnyView {
    let message = RwSignal::new(String::new());
    let action =
        Action::new(move |setting: &AddonSettingEditor| save_addon_configuration(setting.clone()));
    Effect::new(move |_| match action.value().get() {
        Some(Ok(())) => {
            feedback.saving.set(false);
            if host_setting {
                message.set(tr(TextKey::Saved).to_owned());
                return;
            }
            feedback.enabled.set(false);
            feedback.unavailable_tool.set(None);
            feedback
                .status
                .set(tr(TextKey::AddonCheckRequired).to_owned());
            feedback.checked_at.set(String::new());
            message.set(tr(TextKey::AddonConfigurationSavedRecheck).to_owned());
        }
        Some(Err(error)) => {
            feedback.saving.set(false);
            message.set(error.to_string());
        }
        None => {}
    });
    let value = RwSignal::new(
        stored
            .as_ref()
            .and_then(|item| item.value.clone())
            .or_else(|| definition.default.clone())
            .unwrap_or_default(),
    );
    let suggested = definition.suggested_reference.as_ref();
    let reference_kind = RwSignal::new(
        stored
            .as_ref()
            .and_then(|item| item.reference_kind.clone())
            .or_else(|| {
                suggested.map(|item| match item.kind {
                    ersatzrs_addon_contract::AddonSuggestedSecretReferenceKind::Environment => {
                        "environment".to_owned()
                    }
                    ersatzrs_addon_contract::AddonSuggestedSecretReferenceKind::File => {
                        "file".to_owned()
                    }
                })
            })
            .unwrap_or_else(|| "environment".to_owned()),
    );
    let reference = RwSignal::new(
        stored
            .and_then(|item| item.reference)
            .or_else(|| suggested.map(|item| item.reference.clone()))
            .unwrap_or_default(),
    );
    let label = localized(&definition.label);
    let key = definition.key.clone();
    let host_cooldown = host_setting && ersatzrs_addon_contract::is_jukebox_cooldown_key(&key);
    let input_id = format!("addon-setting-{key}");
    let feedback_id = format!("{input_id}-feedback");
    let tool_key = key.clone();
    let unavailable = Signal::derive(move || {
        feedback
            .unavailable_tool
            .with(|missing| missing.as_ref() == Some(&tool_key))
    });
    let label_for = input_id.clone();
    let kind_id = format!("{input_id}-kind");
    let kind_label = format!("{} ({})", label, tr(TextKey::Type));
    let input = match definition.kind {
        AddonSettingKind::Boolean => view! {
            <select id=input_id disabled=move || feedback.saving.get() || checking.get() prop:value=move || value.get() on:change=move |event| { value.set(event_target_value(&event)); message.set(String::new()); }>
                <option value="false">{tr(TextKey::No)}</option><option value="true">{tr(TextKey::Yes)}</option>
            </select>
        }.into_any(),
        AddonSettingKind::Enum => view! {
            <select id=input_id disabled=move || feedback.saving.get() || checking.get() prop:value=move || value.get() on:change=move |event| { value.set(event_target_value(&event)); message.set(String::new()); }>
                {definition.options.into_iter().map(|option| {
                    let label = option.clone();
                    view! { <option value=option>{label}</option> }
                }).collect_view()}
            </select>
        }.into_any(),
        AddonSettingKind::SecretReference => view! {
            <div class=style::setting_secret>
                <label for=kind_id.clone()>{kind_label}</label>
                <select id=kind_id disabled=move || feedback.saving.get() || checking.get() prop:value=move || reference_kind.get() on:change=move |event| { reference_kind.set(event_target_value(&event)); message.set(String::new()); }>
                    <option value="environment">{tr(TextKey::EnvironmentVariable)}</option><option value="file">{tr(TextKey::SecretFile)}</option>
                </select>
                <input id=input_id disabled=move || feedback.saving.get() || checking.get() prop:value=move || reference.get() on:input=move |event| { reference.set(event_target_value(&event)); message.set(String::new()); }/>
            </div>
        }.into_any(),
        AddonSettingKind::Integer if host_cooldown => view! {
            <input id=input_id type="number" min="0" max=ersatzrs_addon_contract::MAX_JUKEBOX_COOLDOWN_MINUTES
                step="1" disabled=move || feedback.saving.get() || checking.get()
                prop:value=move || value.get() on:input=move |event| { value.set(event_target_value(&event)); message.set(String::new()); }/>
        }.into_any(),
        _ => view! {
            <input id=input_id aria-describedby=feedback_id.clone()
                aria-invalid=move || unavailable.get().to_string()
                disabled=move || feedback.saving.get() || checking.get()
                prop:value=move || value.get() on:input=move |event| {
                    value.set(event_target_value(&event));
                    if unavailable.get_untracked() {
                        feedback.unavailable_tool.set(None);
                    }
                    message.set(String::new());
                }/>
        }.into_any(),
    };
    let is_secret = definition.kind == AddonSettingKind::SecretReference;
    view! {
        <div class=style::setting data-testid="addon-setting-row">
            <label for=label_for>{label}<span class=style::muted>{key.clone()}</span></label>
            {input}
            <button type="button" class=style::btn_secondary disabled=move || feedback.saving.get() || checking.get() on:click=move |_| {
                if host_cooldown && ersatzrs_addon_contract::parse_jukebox_cooldown_minutes(&value.get_untracked()).is_none() {
                    message.set(tr(TextKey::JukeboxCooldownInvalid).replace("{max}", &ersatzrs_addon_contract::MAX_JUKEBOX_COOLDOWN_MINUTES.to_string()));
                    return;
                }
                feedback.saving.set(true);
                message.set(String::new());
                action.dispatch(AddonSettingEditor {
                    addon_id: addon_id.clone(), key: key.clone(),
                    value: (!is_secret).then(|| value.get_untracked()),
                    reference_kind: is_secret.then(|| reference_kind.get_untracked()),
                    reference: is_secret.then(|| reference.get_untracked()),
                });
            }>{move || if action.pending().get() { tr(TextKey::Saving) } else { tr(TextKey::Save) }}</button>
            <p id=feedback_id class=style::setting_feedback role="status">{move || {
                if unavailable.get() {
                    tr(TextKey::AddonToolUnavailableHelp).to_owned()
                } else {
                    message.get()
                }
            }}</p>
        </div>
    }
    .into_any()
}

fn localized(values: &BTreeMap<String, String>) -> String {
    crate::admin::i18n::manifest_text(values, use_i18n())
        .unwrap_or_default()
        .to_owned()
}

fn permissions_view(capabilities: &[String], permissions: &AddonPermissions) -> AnyView {
    let capabilities = format!("{}: {}", tr(TextKey::Capabilities), capabilities.join(", "));
    let access = yes_no(permissions.media_read);
    let media = if permissions.sidecar_suffixes.is_empty() {
        access.to_owned()
    } else {
        format!("{access} ({})", permissions.sidecar_suffixes.join(", "))
    };
    view! {
        <div class=style::permissions data-testid="addon-permissions">
            <h3>{tr(TextKey::Permissions)}</h3>
            <HelpDisclosure title=tr(TextKey::TechnicalDetails)><p>{capabilities}</p></HelpDisclosure>
            <p>{format!("{}: {}", tr(TextKey::AddonPermissionNetworkHelp), value_or_no(&permissions.network_hosts))}</p>
            <p>{format!("{}: {}", tr(TextKey::AddonPermissionMediaHelp), media)}</p>
            <p>{format!("{}: {}", tr(TextKey::AddonPermissionFfmpegHelp), yes_no(permissions.managed_ffmpeg))}</p>
            <p>{format!("{}: {}", tr(TextKey::AddonPermissionCommandHelp), value_or_no(&permissions.external_commands))}</p>
            <p data-testid="addon-tool-update-permission">{format!("{}: {}", tr(TextKey::AddonToolUpdatePermission), value_or_no(&permissions.tool_update))}</p>
        </div>
    }.into_any()
}

fn addon_tool_maintenance_status(attempt: &AddonToolMaintenanceRow) -> TextKey {
    use ersatzrs_domain::{
        AddonToolMaintenanceOutcome as Outcome, AddonToolMaintenanceState as State,
    };
    match attempt.state {
        State::Queued => TextKey::AddonToolMaintenanceQueued,
        State::Running => TextKey::AddonToolMaintenanceRunning,
        State::WaitingToRetry => TextKey::AddonToolMaintenanceWaiting,
        State::Failed => TextKey::Failed,
        State::Completed => match attempt.outcome {
            Some(Outcome::Updated) => TextKey::AddonToolUpdated,
            Some(Outcome::AlreadyCurrent) => TextKey::AddonToolAlreadyCurrent,
            Some(Outcome::ManualUpdateRequired) => TextKey::AddonToolManualUpdate,
            Some(Outcome::Failed | Outcome::RolledBack) => TextKey::Failed,
            None => TextKey::Completed,
        },
    }
}

fn value_or_no(values: &[String]) -> String {
    if values.is_empty() {
        tr(TextKey::No).to_owned()
    } else {
        values.join(", ")
    }
}

fn yes_no(value: bool) -> &'static str {
    if value {
        tr(TextKey::Yes)
    } else {
        tr(TextKey::No)
    }
}

fn dependencies_view(dependencies: &[AddonDependency]) -> AnyView {
    if dependencies.is_empty() {
        return ().into_any();
    }
    view! {
        <div class=style::permissions>
            <h3>{tr(TextKey::Dependencies)}</h3>
            {dependencies.iter().map(|dependency| view! {
                <p>{format!("{} {}{}", dependency.id, dependency.version, if dependency.optional { format!(" ({})", tr(TextKey::Optional)) } else { String::new() })}</p>
            }).collect_view()}
        </div>
    }.into_any()
}

fn panel_view(panel: AddonPanel) -> AnyView {
    view! {
        <section class=style::detail_section data-testid="addon-declarative-panel">
            <h2>{localized(&panel.title)}</h2>
            {panel.blocks.into_iter().map(|block| match block {
                AddonPanelBlock::Text { text } => view! { <p>{localized(&text)}</p> }.into_any(),
                AddonPanelBlock::Status { label, code } => view! { <p><strong>{localized(&label)}</strong>{format!(": {code}")}</p> }.into_any(),
                AddonPanelBlock::KeyValue { label, value } => view! { <p><strong>{localized(&label)}</strong>{format!(": {value}")}</p> }.into_any(),
                AddonPanelBlock::Link { label, url } => view! { <p><a href=url target="_blank" rel="noopener noreferrer">{localized(&label)}</a></p> }.into_any(),
            }).collect_view()}
        </section>
    }.into_any()
}

fn reload_page() {
    #[cfg(target_arch = "wasm32")]
    if let Some(window) = web_sys::window() {
        let _ = window.location().reload();
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_check_timestamp, manager_empty_message, supports_media_list_import,
        updates_empty_message,
    };
    use crate::admin::i18n::{tr, TextKey};
    use ersatzrs_addon_contract::{
        CAPABILITY_MEDIA_LIST_IMPORT_V1, CAPABILITY_MEDIA_LIST_LIST_V1,
        CAPABILITY_MEDIA_LIST_LIST_V5,
    };
    use std::collections::BTreeMap;

    #[test]
    fn unavailable_explicit_source_never_selects_another_offer() {
        let local = super::AvailableAddonRow {
            review_token: Some("reviewed".into()),
            repository_id: "org.example.repository.local".into(),
            addon: ersatzrs_addon_contract::CatalogAddon {
                id: "org.example.addon.shared".into(),
                version: semver::Version::new(1, 0, 0),
                name: BTreeMap::new(),
                summary: BTreeMap::new(),
                icon: None,
                license: "MIT".into(),
                source_url: "https://example.test/addon".into(),
                host_version: semver::VersionReq::STAR,
                capabilities: Vec::new(),
                dependencies: Vec::new(),
                permissions: ersatzrs_addon_contract::AddonPermissions::default(),
                packages: BTreeMap::new(),
            },
            host_compatible: true,
            package_available: true,
            icon_url: None,
        };
        let detail = super::AddonDetail {
            addon_id: local.addon.id.clone(),
            installed: None,
            offers: vec![local.clone()],
            repositories: Vec::new(),
        };

        assert!(super::select_offer(&detail, Some("org.ersatzrs.repository.official")).is_none());
        assert_eq!(
            super::select_offer(&detail, Some(&local.repository_id)),
            Some(local.clone())
        );
        assert_eq!(super::select_offer(&detail, None), Some(local));
    }

    #[test]
    fn manager_empty_states_distinguish_setup_from_filtered_results() {
        for key in [TextKey::AddonsNoneInstalled, TextKey::AddonsNoneAvailable] {
            assert_eq!(manager_empty_message(0, key), tr(key));
            assert_eq!(manager_empty_message(1, key), tr(TextKey::NoAddonsMatch));
        }
    }

    #[test]
    fn check_timestamp_uses_readable_seconds_and_an_explicit_timezone() {
        assert_eq!(
            format_check_timestamp("2026-09-12T13:07:53.264665576+02:00"),
            "2026-09-12 11:07:53 UTC"
        );
        assert!(format_check_timestamp("invalid timestamp").is_empty());
    }

    #[test]
    fn updates_empty_state_only_claims_up_to_date_when_nothing_is_filtered() {
        assert_eq!(
            updates_empty_message("", "all"),
            tr(TextKey::AddonsUpToDate),
            "an unfiltered empty Updates list means there is nothing to update"
        );
        assert_eq!(
            updates_empty_message("   ", "all"),
            tr(TextKey::AddonsUpToDate)
        );

        // A search or a state filter can hide a pending update, so the list
        // being empty no longer proves anything is up to date.
        assert_eq!(
            updates_empty_message("yt-dlp", "all"),
            tr(TextKey::NoAddonsMatch)
        );
        assert_eq!(
            updates_empty_message("", "verified"),
            tr(TextKey::NoAddonsMatch)
        );
        assert_eq!(
            updates_empty_message("yt-dlp", "verified"),
            tr(TextKey::NoAddonsMatch)
        );
    }

    #[test]
    fn list_import_entry_point_accepts_every_supported_contract_generation() {
        for capability in [
            CAPABILITY_MEDIA_LIST_LIST_V1,
            CAPABILITY_MEDIA_LIST_LIST_V5,
            CAPABILITY_MEDIA_LIST_IMPORT_V1,
        ] {
            assert!(supports_media_list_import(&[capability.to_owned()]));
        }
        assert!(!supports_media_list_import(&[
            "remote-stream.play.v1".to_owned()
        ]));
    }
}
