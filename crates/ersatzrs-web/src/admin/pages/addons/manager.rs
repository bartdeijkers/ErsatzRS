//! A single projection of installed packages and the offers from all sources.
//! Keep search, paging and the selected package independent of catalog refreshes.

use leptos::prelude::*;

use super::{
    addon_icon, addon_matches,
    catalog::{catalog, Entry, Step},
    drawer::Request,
    localized, manager_empty_message, status_badge, style, updates_empty_message, AddonOverview,
};
use crate::admin::i18n::{tr, TextKey as T};
use crate::admin::server_fns::addons::check_official_addon_updates;
use crate::admin::ui::primitives::{
    icon::{Icon, IconName},
    pagination::PaginationControls,
    pagination_preference::PageSizePreference,
    table::{style as table, CompleteTable},
    toast::{use_toast, ToastSeverity},
};

pub(super) const PAGE_SIZE: PageSizePreference<'static> =
    PageSizePreference::new("addons", "/settings/addons");

const STATES: [(&str, T); 13] = [
    ("all", T::AllStatuses),
    ("updates", T::AddonUpdateAvailable),
    ("setup", T::AddonSetupRequired),
    ("enabled", T::Enabled),
    ("disabled", T::Disabled),
    ("installed", T::AddonInstalled),
    ("available", T::Available),
    ("compatible", T::AvailableAddons),
    ("incompatible", T::Incompatible),
    ("local", T::Local),
    ("sideloaded", T::Sideloaded),
    ("legacy", T::LegacyUnmanaged),
    ("browse", T::BrowseAddons),
];

/// Old bookmarks and the native ZIP import receipt use view and repository state.
pub(super) fn initial_filters(
    view: &str,
    state: Option<&str>,
    source: Option<String>,
) -> (String, String) {
    let state = state.unwrap_or("all");
    let source = state
        .strip_prefix("repository:")
        .map(str::to_owned)
        .or(source)
        .unwrap_or_default();
    let status = match view {
        "updates" => "updates",
        "installed" if state == "all" => "installed",
        "browse" if state == "all" || state.starts_with("repository:") => "browse",
        _ if STATES.iter().any(|(key, _)| *key == state) => state,
        _ => "all",
    };
    (status.to_owned(), source)
}

#[derive(Clone, Copy)]
pub(super) struct Filters {
    search: RwSignal<String>,
    state: RwSignal<String>,
    source: RwSignal<String>,
    page: RwSignal<u32>,
    size: RwSignal<u32>,
    ready: RwSignal<bool>,
}

impl Filters {
    pub(super) fn new(search: String, state: String, source: String, size: u32) -> Self {
        let ready = RwSignal::new(false);
        // Keep every row and the native detail links available without JavaScript.
        Effect::new(move |_| ready.set(true));
        Self {
            search: RwSignal::new(search),
            state: RwSignal::new(state),
            source: RwSignal::new(source),
            page: RwSignal::new(0),
            size: RwSignal::new(size),
            ready,
        }
    }

    fn change(self, field: RwSignal<String>, value: String, recent: RwSignal<Option<String>>) {
        field.set(value);
        self.page.set(0);
        recent.set(None);
        #[cfg(target_arch = "wasm32")]
        if let Ok(history) = window().history() {
            let url = format!(
                "/settings/addons?search={}&state={}&source={}",
                urlencoding::encode(&self.search.get_untracked()),
                urlencoding::encode(&self.state.get_untracked()),
                urlencoding::encode(&self.source.get_untracked())
            );
            let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&url));
        }
    }

    fn indices(self, entries: &[Entry]) -> Vec<usize> {
        let search = self.search.get().trim().to_lowercase();
        let state = self.state.get();
        let source = self.source.get();
        let selected = repository(&source);
        entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if !entry.matches_source(&source) || !matches_status(entry, &state, selected) {
                    return false;
                }
                if entry.installed.is_none() && selected.is_some() {
                    if let Some(offer) = entry.offer(selected) {
                        return addon_matches(&localized(&offer.addon.name), &entry.id, &search)
                            || localized(&offer.addon.summary)
                                .to_lowercase()
                                .contains(&search);
                    }
                }
                addon_matches(&entry.name, &entry.id, &search)
                    || entry.summary.to_lowercase().contains(&search)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

fn repository(source: &str) -> Option<&str> {
    (!source.is_empty() && source != "local").then_some(source)
}

fn matches_status(entry: &Entry, state: &str, source: Option<&str>) -> bool {
    match state {
        "enabled" => entry.enabled(),
        "disabled" => entry.installed.is_some() && !entry.enabled(),
        "installed" => entry.installed.is_some(),
        "available" => entry.action(source) == Step::Install,
        "updates" => entry.is_update(source),
        "setup" => entry.needs_setup(),
        "browse" => entry.offer(source).is_some() || (source.is_none() && !entry.offers.is_empty()),
        "local" | "sideloaded" | "legacy" => entry
            .installed
            .as_ref()
            .is_some_and(|item| item.trust_tier == state),
        "compatible" | "incompatible" => entry.offer(source).is_some_and(|o| {
            (o.host_compatible && o.package_available && o.review_token.is_some())
                == (state == "compatible")
        }),
        _ => true,
    }
}

type Snapshot = RwSignal<Option<AddonOverview>>;

pub(super) fn overview(
    current: Snapshot,
    filters: Filters,
    request: RwSignal<Option<Request>>,
    sources_open: RwSignal<bool>,
    recent: RwSignal<Option<String>>,
) -> impl IntoView {
    let entries =
        Memo::new(move |_| current.with(|data| data.as_ref().map_or_else(Vec::new, catalog)));
    let matching = Memo::new(move |_| entries.with(|list| filters.indices(list)));
    let visible = Memo::new(move |_| {
        matching.with(|indices| {
            let size = filters.size.get() as usize;
            if !filters.ready.get() || size == 0 {
                return indices.clone();
            }
            let page = (filters.page.get() as usize).min(indices.len().saturating_sub(1) / size);
            indices
                .iter()
                .copied()
                .skip(page * size)
                .take(size)
                .collect()
        })
    });
    let ready = move || filters.ready.get();
    let open_sources = move |ev: leptos::ev::MouseEvent| {
        if ev.button() == 0 && !ev.ctrl_key() && !ev.meta_key() && !ev.shift_key() && !ev.alt_key()
        {
            ev.prevent_default();
            sources_open.set(true);
        }
    };
    view! {
        <header class=style::manager_header>
            <div>
                <h2>{tr(T::Addons)}</h2>
                <p>{move || entries.with(|list|format!("{} {} · {} {} · {} {}",
                    tr(T::AddonInstalled), list.iter().filter(|e|e.installed.is_some()).count(),
                    tr(T::Enabled), list.iter().filter(|e|e.enabled()).count(),
                    tr(T::AddonUpdatesAvailable), list.iter().filter(|e|e.is_update(None)).count()))}</p>
            </div>
            <div class=style::manager_actions>
                <a class=style::btn_secondary href="/settings/addons?view=sources" id="addon-sources-trigger" on:click=open_sources>
                    <Icon name=IconName::Settings/>{tr(T::ManageAddonSources)}
                </a>
                {update_check(current)}
            </div>
        </header>
        {filter_form(current, filters, recent)}
        <div role="status" class=style::receipt>
            {move || recent.get().and_then(|id| entries.with(|list| {
                let (index, item) = list.iter().enumerate().find(|(_,item)| item.id == id)?;
                let outside = !visible.with(|indices|indices.contains(&index));
                let label = if item.enabled() { T::Enabled } else { T::Disabled };
                Some(view! {
                    <div data-testid="addon-recent">
                        <span>{format!("{} · {} · {}",tr(T::AddonJustChanged),item.name,tr(label))}</span>
                        {outside.then(|| action_button(item, None, request))}
                        <button class=style::more type="button" aria-label=tr(T::Close) on:click=move |_| recent.set(None)><Icon name=IconName::Close/></button>
                    </div>
                })
            }))}
        </div>
        <div class=style::listing data-asset-list>
            <div class=table::wrapper>
                {move || visible.with(|indices| entries.with(|list| {
                    let source = filters.source.get();
                    if indices.is_empty() {
                        return empty_message(list, filters);
                    }
                    let rows = indices.iter().map(|&i| row(&list[i], repository(&source), request, filters.ready)).collect_view();
                    view! {<CompleteTable headers=vec![T::Addon,T::Status,T::Version]>{rows}</CompleteTable>}.into_any()
                }))}
            </div>
            <div class=table::pagination_footer hidden=move || !ready() || matching.with(Vec::is_empty)>
                <PaginationControls page=filters.page.into() page_size=filters.size.into()
                    total=Signal::derive(move || Some(matching.with(Vec::len) as u64))
                    on_previous=Callback::new(move |()| filters.page.update(|p| *p=p.saturating_sub(1)))
                    on_next=Callback::new(move |()| filters.page.update(|p| *p=p.saturating_add(1)))
                    on_page_size_change=Callback::new(move |size| {
                        filters.page.set(0);
                        filters.size.set(size);
                        PAGE_SIZE.save(size);
                    })/>
            </div>
        </div>
    }
}

fn filter_form(
    current: Snapshot,
    filters: Filters,
    recent: RwSignal<Option<String>>,
) -> impl IntoView {
    let initial = filters.state.get_untracked();
    view! {
        <form class=style::filters method="get" action="/settings/addons" on:submit=move |ev| ev.prevent_default()>
            <div>
                <label for="addon-search">{tr(T::SearchAddons)}</label>
                <span>
                    <input id="addon-search" class=style::search type="search" name="search"
                        value=filters.search.get_untracked()
                        on:input=move |ev|filters.change(filters.search,event_target_value(&ev),recent)/>
                    <button aria-label=tr(T::Search) type="submit"><Icon name=IconName::Search/></button>
                </span>
            </div>
            <label for="addon-state">{tr(T::Status)}
                <select id="addon-state" class=style::select name="state"
                    on:change=move |ev|filters.change(filters.state,event_target_value(&ev),recent)>
                    {STATES.into_iter().map(|(id,label)|view! {
                        <option value=id selected=initial==id>{tr(label)}</option>
                    }).collect_view()}
                </select>
            </label>
            <label for="addon-source">{tr(T::Source)}
                <select id="addon-source" class=style::select name="source"
                    on:change=move |ev|filters.change(filters.source,event_target_value(&ev),recent)>
                    <option value="" selected=filters.source.get_untracked().is_empty()>{tr(T::AllAddonSources)}</option>
                    <option value="local" selected=filters.source.get_untracked()=="local">{tr(T::AddonLocalFile)}</option>
                    {move || current.with(|snapshot| snapshot.as_ref().map(|data| {
                        let source = filters.source.get_untracked();
                        data.repositories.iter().map(|repo|view! {
                            <option value=repo.id.clone() selected=repo.id==source>{repo.name.clone()}</option>
                        }).collect_view()
                    }))}
                </select>
            </label>
        </form>
    }
}

fn empty_message(entries: &[Entry], filters: Filters) -> AnyView {
    let state = filters.state.get();
    let source = filters.source.get();
    let search = filters.search.get();
    let message = match state.as_str() {
        "updates" => {
            updates_empty_message(&search, if source.is_empty() { "all" } else { "filtered" })
        }
        "installed" => manager_empty_message(
            entries.iter().filter(|e| e.installed.is_some()).count(),
            T::AddonsNoneInstalled,
        ),
        _ => manager_empty_message(entries.len(), T::AddonsNoneAvailable),
    };
    view! {
        <div class=style::empty>
            <p>{message}</p>
            <a href="/settings/addons" hidden=state=="all" && search.is_empty() && source.is_empty()>{tr(T::ClearFilters)}</a>
            <a href="/settings/addons?view=sources#install-from-file" hidden=!entries.is_empty()>{tr(T::InstallFromFile)}</a>
        </div>
    }.into_any()
}

fn action_button(
    item: &Entry,
    source: Option<&str>,
    request: RwSignal<Option<Request>>,
) -> impl IntoView + use<> {
    let step = item.action(source);
    let label = tr(match step {
        Step::Install => T::Install,
        Step::Update => T::UpdateAddon,
        Step::Setup => T::ConfigureAddon,
        Step::Enable => T::Enable,
        Step::Manage => T::ManageAddon,
    });
    let selected = Request {
        entry: item.clone(),
        step,
        source: source.map(str::to_owned),
    };
    view! {
        <button type="button" class=style::action id=format!("addon-action-{}",item.id)
            data-update=(step == Step::Update).then_some("true")
            aria-label=format!("{label} · {}",item.name)
            on:click=move |_|request.set(Some(selected.clone()))>{label}</button>
    }
}

fn row(
    item: &Entry,
    source: Option<&str>,
    request: RwSignal<Option<Request>>,
    ready: RwSignal<bool>,
) -> impl IntoView + use<> {
    let offer = item.offer(source);
    let installed = item.installed.as_ref();
    let update = item.is_update(source);
    let status = match installed {
        Some(i) if i.enabled => T::Enabled,
        Some(_) => T::Disabled,
        None if offer.is_some_and(|o| !o.host_compatible) => T::Incompatible,
        None if offer.is_none_or(|o| !o.package_available || o.review_token.is_none()) => {
            T::PackageUnavailable
        }
        None => T::Available,
    };
    let href = format!("/settings/addons/{}", item.id);
    let target = if installed.is_some() && source.is_none() {
        href
    } else {
        offer.map_or_else(
            || href.clone(),
            |o| format!("{href}?source={}", urlencoding::encode(&o.repository_id)),
        )
    };
    let selected = offer.filter(|_| installed.is_none());
    let name = selected.map_or_else(|| item.name.clone(), |o| localized(&o.addon.name));
    let summary = selected.map_or_else(|| item.summary.clone(), |o| localized(&o.addon.summary));
    let icon = selected.map_or_else(|| item.icon_url.clone(), |o| o.icon_url.clone());
    let version = installed
        .map(|i| i.version.clone())
        .or_else(|| offer.map(|o| o.addon.version.to_string()));
    let proposed = offer
        .filter(|_| update)
        .map(|o| format!(" → {}", o.addon.version));
    let note = if update {
        Some(T::AddonUpdateAvailable)
    } else if item.needs_setup() {
        Some(T::AddonSetupRequired)
    } else if installed.is_some_and(|i| i.requires_source_adoption) {
        Some(T::LegacyUnmanaged)
    } else if item.unmet_dependency.is_some() {
        Some(T::Dependencies)
    } else {
        None
    };
    let warning = installed
        .and_then(|i| i.last_check_code.as_deref())
        .filter(|code| !matches!(*code, "ready" | "ok" | "success" | "verified"));
    let more = format!("{} {name}", tr(T::AddonMoreOptionsFor));
    let test_id = if installed.is_some() {
        "installed-addon-row"
    } else {
        "available-addon-row"
    };
    view! {
        <tr class=table::tr data-testid=test_id>
            <td class=table::td_title>
                <div class=style::identity>
                    {addon_icon(icon,&name)}
                    <div><strong>{name}</strong><p>{summary}</p></div>
                </div>
            </td>
            <td class=table::td data-label=tr(T::Status)>
                <div class=style::status>
                    <span data-enabled=installed.map(|i| i.enabled.to_string())>{tr(status)}</span>
                    {note.map(|n|view!{<span class=format!("{} {}",style::badge,style::badge_warn)>{tr(n)}</span>})}
                    {warning.map(status_badge)}
                </div>
            </td>
            <td class=table::td data-label=tr(T::Version)><span class=style::version>{version}{proposed}</span></td>
            <td class=table::td_actions>
                <div class=style::row_actions>
                    <div hidden=move || !ready.get()>{action_button(item, source, request)}</div>
                    <a class=style::more href=target title=more.clone() aria-description=more aria-label=tr(T::Settings)>
                        <Icon name=IconName::MoreVert/>
                        <span hidden=move || ready.get()>{tr(T::Settings)}</span>
                    </a>
                </div>
            </td>
        </tr>
    }
}

fn update_check(current: Snapshot) -> impl IntoView {
    let toast = use_toast();
    let check = Action::new(move |owner: &String| check_official_addon_updates(owner.clone()));
    let source = Memo::new(move |_| {
        current.with(|data| data.as_ref().map_or_default(|d| d.official_source.clone()))
    });
    let pending = Memo::new(move |_| source.with(|s| s.checking || s.manual_pending));
    let interrupted = RwSignal::new(false);
    let busy = move || check.pending().get() || (pending.get() && !interrupted.get());
    Effect::new(move |_| match check.value().get() {
        Some(Ok(())) => {
            toast.push(tr(T::OfficialCheckRequested), ToastSeverity::Success);
            current.update(|snapshot| {
                if let Some(data) = snapshot {
                    data.official_source.manual_pending = true;
                }
            });
        }
        Some(Err(error)) => toast.push(error.to_string(), ToastSeverity::Error),
        None => {}
    });
    #[cfg(target_arch = "wasm32")]
    Effect::new(move |_| {
        if !pending.get() || interrupted.get() {
            return;
        }
        leptos::task::spawn_local(async move {
            for _ in 0..30 {
                gloo_timers::future::TimeoutFuture::new(2000).await;
                if pending.try_get_untracked() != Some(true) {
                    return;
                }
                let Ok(fresh) = super::load_addon_overview().await else {
                    continue;
                };
                if fresh.official_source.checking || fresh.official_source.manual_pending {
                    continue;
                }
                // Do not overwrite a package or preference saved while the check was in flight.
                current.try_update(|snapshot| {
                    if let Some(data) = snapshot {
                        data.available = fresh.available;
                        data.repositories = fresh.repositories;
                        data.official_source = fresh.official_source;
                    }
                });
                return;
            }
            // Retry observes the existing job rather than submitting it again.
            interrupted.try_set(true);
        });
    });
    view! {
        <form method="post" action="/admin-api/addons/official-source" autocomplete="off" on:submit=move |ev| {
            ev.prevent_default();
            if interrupted.get_untracked() {interrupted.set(false);}
            else if !busy() {check.dispatch(source.get_untracked().owner_token);}
        }>
            <input type="hidden" name="expected_owner" value=move || source.get().owner_token/>
            <button type="submit" class=style::btn_primary name="action" value="check_now"
                disabled=move || busy() || !source.with(|s|s.enabled)
                title=tr(T::OfficialSource)>
                <Icon name=IconName::Refresh/>
                {move || tr(if busy(){T::OfficialChecking}else if interrupted.get(){T::Retry}else{T::CheckForUpdates})}
            </button>
        </form>
        <span class=style::check_warning role="status" hidden=move || busy() || (!interrupted.get() && source.with(|s|s.refresh_error.is_none()))>
            {move || tr(if interrupted.get(){T::RequestFailed}else{T::OfficialCheckFailed})}
        </span>
    }
}
