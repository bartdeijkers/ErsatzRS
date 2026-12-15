//! Collection publication, channel assignment and viewer-request moderation.
use leptos::prelude::*;
use leptos_router::hooks::{use_params_map, use_query_map};

use crate::admin::i18n::{tr, TextKey};
use crate::admin::ui::primitives::button::{btn_class, ButtonVariant};
use crate::admin::ui::primitives::resource_state::admin_result_view;
use ersatzrs_domain::jukebox::RequestState;

use super::editor::style;

pub(crate) mod codes;
pub(crate) mod cooldowns;
mod draft;
mod grid;
#[cfg(feature = "ssr")]
use crate::host::jukebox::admin_data as load;

#[derive(Default)]
pub(crate) struct Workspace {
    pub(crate) collections: Vec<(i64, String)>,
    pub(crate) channels: Vec<(i64, String)>,
    pub(crate) addons: Vec<(String, String)>,
    pub(crate) published: Vec<Published>,
    pub(crate) repertoire: ResultPreview,
    pub(crate) candidates: Vec<(i64, String, String)>,
    pub(crate) prepared: Vec<i64>,
    pub(crate) edition: Option<codes::Edition>,
}
pub(crate) type ResultPreview = Option<Vec<(i64, String, String)>>;
pub(crate) struct Published {
    pub(crate) id: i64,
    pub(crate) addon: String,
    pub(crate) count: i64,
    pub(crate) channels: Vec<i64>,
}

pub(crate) struct ChannelDesk {
    pub(crate) alerts: Vec<(i64, String)>,
    pub(crate) request_graphic_id: Option<i64>,
    pub(crate) show_request_qr: bool,
    /// Request-page themes as (`addon_id:key`, label); empty value keeps the built-in design.
    pub(crate) themes: Vec<(String, String)>,
    pub(crate) theme: Option<String>,
    pub(crate) graphics: Vec<(i64, String)>,
    pub(crate) graphic_id: Option<i64>,
    pub(crate) name: String,
    pub(crate) collections: Vec<(i64, String)>,
    pub(crate) current: Option<i64>,
    pub(crate) automatic: bool,
    pub(crate) viewer_url: Option<String>,
    pub(crate) requests: RequestRows,
    pub(crate) recent: RequestRows,
}

fn feedback(result: &str) -> AnyView {
    let key = match result {
        "saved" => TextKey::Saved,
        "full" => TextKey::JukeboxFull,
        "stale" => TextKey::JukeboxStale,
        "worker" => TextKey::JukeboxWorker,
        "occupied" => TextKey::JukeboxOccupied,
        "range" => TextKey::JukeboxRange,
        "invalid" => TextKey::JukeboxInvalid,
        "invalid-moves" => TextKey::JukeboxRearrangeInvalid,
        "changed" => TextKey::JukeboxChanged,
        "encoding" => TextKey::JukeboxEncoding,
        "unavailable" => TextKey::JukeboxUnavailable,
        _ => return ().into_any(),
    };
    if result == "saved" {
        view! { <p role="status">{tr(key)}</p> }.into_any()
    } else {
        view! { <p class=style::form_error role="alert">{tr(key)}</p> }.into_any()
    }
}

#[component]
#[allow(
    clippy::too_many_lines,
    reason = "One SSR view lays out the collection sections in their navigation order"
)]
pub fn JukeboxCollectionsPage() -> impl IntoView {
    let q = use_query_map().get_untracked();
    let selected = q.get("collection_id").and_then(|v| v.parse::<i64>().ok());
    let result = q.get("result").unwrap_or_default();
    let edit_clip = q.get("clip").and_then(|v| v.parse::<i64>().ok());
    let tab = q.get("tab").unwrap_or_default();
    let select_all = q.get("select").as_deref() == Some("all");
    let cooldown_result = q.get("cooldown_result").unwrap_or_default();
    #[cfg(feature = "ssr")]
    let data = load::workspace(selected, q.get("search"));
    #[cfg(not(feature = "ssr"))]
    let data = Ok::<_, String>(Workspace::default());
    admin_result_view(data, move |data| {
        let chosen = selected.and_then(|id| data.published.iter().find(|c| c.id == id));
        let current_addon = chosen.map(|c| c.addon.clone());
        let no_addon = data.addons.is_empty();
        let no_collection = data.collections.is_empty();
        let has_details = chosen.is_some();
        let show_cooldown_feedback_at_top = !has_details
            || data.edition.as_ref().is_none_or(|edition| {
                edit_clip.is_some_and(|id| !edition.clips.iter().any(|clip| clip.0 == id))
            });
        let regular = selected.filter(|id| data.collections.iter().any(|(i, _)| i == id));
        let id = regular.unwrap_or_default();
        let base = format!("/collections/jukebox?collection_id={id}");
        let active = if regular.is_none() {
            "home"
        } else if !has_details || tab == "content" {
            "content"
        } else if tab == "channels" {
            "channels"
        } else if tab == "wait" {
            "wait"
        } else {
            "clips"
        };
        let channel_links=chosen.map(|c|c.channels.iter().map(|ch|view!{<a href=format!("/channels/{ch}/jukebox")>{name_for(&data.channels,*ch)}</a>}).collect_view());
        let title = if regular.is_some() {
            name_for(&data.collections, id)
        } else {
            tr(TextKey::JukeboxCollections).to_owned()
        };
        let published_count = chosen.map(|c| c.count);
        let edition = data.edition;
        let published_ids = edition
            .as_ref()
            .map_or_else(std::collections::BTreeSet::new, |e| {
                e.clips
                    .iter()
                    .map(|r| r.0)
                    .collect::<std::collections::BTreeSet<_>>()
            });
        let added = data.repertoire.as_ref().map_or(0, |rows| {
            rows.iter()
                .filter(|r| !published_ids.contains(&r.0))
                .count()
        });
        let nav = |section: &'static str, key: TextKey| {
            let label = if section == "content" && added > 0 {
                format!("{} ({added})", tr(key))
            } else {
                tr(key).to_owned()
            };
            view! {<a href=format!("{base}&tab={section}") aria-current=(active==section).then_some("page")>{label}</a>}
        };
        view!{
            <link rel="stylesheet" href="/public/jukebox.css"/>
            <div class="jb-workspace">
            {regular.map(|_|view!{<a href="/collections/jukebox">"‹ "{tr(TextKey::JukeboxCollections)}</a>})}
            <header><h1>{title}</h1>
            <div class="jb-meta">{published_count.map(|n|format!("{n} {}",tr(TextKey::JukeboxCodes)))} {channel_links}</div></header>
            {feedback(&result)}
            {(show_cooldown_feedback_at_top && !cooldown_result.is_empty()).then(||cooldowns::feedback(&cooldown_result))}
            {has_details.then(||view!{<nav>
                {nav("clips",TextKey::JukeboxDeskClips)}
                {nav("content",TextKey::JukeboxDeskContent)}
                {nav("wait",TextKey::JukeboxDeskIntervals)}
                {nav("channels",TextKey::Channels)}
            </nav>})}
            {(active=="home").then(||view!{<section><h2>{tr(TextKey::Published)}</h2>
            {data.published.is_empty().then(||view!{<p>{tr(TextKey::NoCollections)}</p>})}
            <ul class="jb-collections">{data.published.iter().map(|c| {
                let id=c.id;
                let name=name_for(&data.collections,id);
                view!{<li><a href=format!("/collections/jukebox?collection_id={id}")>{name}</a>
                    " · "{tr(TextKey::JukeboxCodes)}" "{c.count}
                    <ul>{c.channels.iter().map(|ch|view!{<li><a href=format!("/channels/{ch}/jukebox")>{name_for(&data.channels,*ch)}</a></li>}).collect_view()}</ul>
                </li>}
            }).collect_view()}</ul>
            {(!data.prepared.is_empty()).then(||view!{
                <h2>{tr(TextKey::JukeboxDeskReady)}</h2>
                <ul class="jb-collections">{data.prepared.iter().map(|&id|view!{<li><a href=format!("/collections/jukebox?collection_id={id}&tab=content")>{name_for(&data.collections,id)}</a></li>}).collect_view()}</ul>
            })}

            </section>})}
            {(active=="home"||active=="content").then(||view!{
            <section class="jb-publication">
            <div>
            {regular.map(|id|{
                let source=data.repertoire;
                let upcoming=source.as_ref().map(|r|r.iter().map(|t|t.0).collect::<std::collections::BTreeSet<_>>());
                let removed=edition.as_ref().map_or_else(Vec::new,|e|e.clips.iter().filter(|r|upcoming.as_ref().is_some_and(|ids|!ids.contains(&r.0))).map(|r|view!{<li>{r.1.clone()}" · "{r.3.clone()}" — "{r.2.clone()}</li>}).collect::<Vec<_>>());
                let candidates=data.candidates.into_iter().filter(|r|upcoming.as_ref().is_some_and(|ids|!ids.contains(&r.0))).map(|r|membership(id,r,true)).collect_view();
                view!{
                    <h2>{tr(TextKey::JukeboxDeskSource)}</h2>
                    <a href=format!("/media/collections/{id}")>{tr(TextKey::EditCollection)}" ›"</a>
                    <details open=q.get("search").is_some()>
                      <summary>{tr(TextKey::AddToCollection)}</summary>
                      <form class="jb-search" method="get" action="/collections/jukebox">
                        <input type="hidden" name="collection_id" value=id.to_string()/>
                        <input type="hidden" name="tab" value="content"/>
                        <input type="search" name="search" aria-label=tr(TextKey::MusicVideos) placeholder=tr(TextKey::MusicVideos) value=q.get("search").unwrap_or_default()/>
                        <button>{tr(TextKey::Search)}</button>
                      </form>
                      <ul>{candidates}</ul>
                    </details>
                    {source.is_none().then(||view!{<p role="alert">{tr(TextKey::JukeboxFull)}</p>})}
                    <h3>{tr(TextKey::JukeboxDeskReady)}" · "{added}</h3>
                    <ul>{source.unwrap_or_default().into_iter().filter(|r|!published_ids.contains(&r.0)).map(|r|membership(id,r,false)).collect_view()}</ul>
                    {(!removed.is_empty()).then(||view!{<h3>{tr(TextKey::JukeboxDeskWithdraw)}</h3><ul>{removed}</ul>})}
                }
            })}
            {regular.is_none().then(||view!{
                <details><summary>{tr(TextKey::AddCollection)}</summary>
                    <form method="post" action="/admin-api/collections/jukebox/create">
                        <label class=style::field><span class=style::label>{tr(TextKey::NewCollectionName)}</span>
                            <input name="name" required maxlength="50"/>
                        </label>
                        <button class=style::btn_primary type="submit">{tr(TextKey::AddCollection)}</button>
                    </form>
                </details>

            })}
            </div>
            <aside>
                <h2>{tr(TextKey::JukeboxPublish)}</h2>
                <p>{tr(TextKey::JukeboxPublishHint)}</p>
                {no_collection.then(||view!{<p>{tr(TextKey::NoCollections)}</p>})}
                {no_addon.then(||view!{<p>{tr(TextKey::JukeboxNoAddon)}" "<a href="/settings/addons">{tr(TextKey::Addons)}</a></p>})}
                {(!no_collection).then(||view!{
                    <form method="post" action="/admin-api/collections/jukebox/publish">
                        <label hidden=regular.is_some()><span>{tr(TextKey::Collection)}</span>
                        <select name="collection_id" class=style::select required>
                            <option value="" selected=regular.is_none()>{tr(TextKey::SelectCollection)}</option>
                            {data.collections.iter().map(|(id,name)|view!{<option value=id.to_string() selected={Some(*id)==regular}>{name.clone()}</option>}).collect_view()}
                        </select></label>
                        <button hidden=regular.is_some() type="submit" formaction="/admin-api/collections/jukebox/prepare">{tr(TextKey::JukeboxPrepareCollection)}</button>
                        {(!no_addon).then(||view!{
                        <label class=style::field><span class=style::label>{tr(TextKey::Addon)}</span>
                        <select name="addon_id" class=style::select required>
                            {data.addons.into_iter().map(|(id,name)|{let active=current_addon.as_ref()==Some(&id);view!{<option value=id selected=active>{name}</option>}}).collect_view()}
                        </select></label>
                        <button class=style::btn_primary type="submit">{tr(TextKey::JukeboxPublish)}</button>
                        })}

                    </form>
                })}

            </aside>
            </section>})}
            {(active=="channels").then(||view!{<section>
                <h3>{tr(TextKey::JukeboxAttach)}</h3>
                <form method="get" action="/admin-api/collections/jukebox/channel">
                    <input type="hidden" name="collection_id" value=id.to_string()/>
                    <label class=style::field><span class=style::label>{tr(TextKey::Channel)}</span>
                    <select class=style::select name="channel_id" required>
                        <option value="">{tr(TextKey::Select)}</option>
                        {data.channels.iter().map(|(ch,name)|view!{<option value=ch.to_string()>{name.clone()}</option>}).collect_view()}
                    </select></label>
                    <button class=style::btn_primary type="submit">{tr(TextKey::JukeboxAttach)}</button>
                </form>

            </section>})}
            {edition.map(|edition|if active=="wait"{
                view!{<section>{cooldowns::collection_form(id,&edition.generation,&edition.cooldowns,&cooldown_result,true)}</section>}.into_any()
            }else if active=="clips"{
                codes::editor(id,edition,edit_clip,select_all,&cooldown_result,q.get("focus").and_then(|v|v.parse().ok()).unwrap_or_default())
            }else{().into_any()})}
            </div>
        }.into_any()
    })
}

fn membership(id: i64, (media, title, artist): (i64, String, String), add: bool) -> impl IntoView {
    let label = tr(if add { TextKey::Add } else { TextKey::Remove });
    view! {
        <li><form method="post" class="jb-member" action="/admin-api/collections/jukebox/member">
            <input type="hidden" name="collection_id" value=id.to_string()/>
            <input type="hidden" name="media_id" value=media.to_string()/>
            <div>{title.clone()}<small>{artist}</small></div>
            <button name="operation" value=if add{"add"}else{"remove"} aria-label=format!("{label} · {title}")>{label}</button>
        </form></li>
    }
}

fn name_for(options: &[(i64, String)], id: i64) -> String {
    options
        .iter()
        .find(|(i, _)| *i == id)
        .map_or_else(|| format!("#{id}"), |(_, name)| name.clone())
}

#[component]
pub fn ChannelJukeboxPage() -> impl IntoView {
    let id = use_params_map()
        .get_untracked()
        .get("id")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or_default();
    let q = use_query_map().get_untracked();
    let settings = q.get("tab").as_deref() == Some("settings");
    let selected = q.get("collection_id").and_then(|v| v.parse::<i64>().ok());
    let after = q
        .get("after")
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or_default()
        .max(0);
    let result = q.get("result").unwrap_or_default();
    #[cfg(feature = "ssr")]
    let data = load::channel(id, after);
    #[cfg(not(feature = "ssr"))]
    let data = Ok::<Option<ChannelDesk>, String>(None);
    admin_result_view(data, move |desk| {
        let Some(desk) = desk else {
            return view! {<p>{tr(TextKey::NotFound)}</p>}.into_any();
        };
        let settings =
            settings || selected.is_some() || (desk.current.is_none() && q.get("tab").is_none());
        let selected = selected.or(desk.current);
        let next = desk
            .requests
            .last()
            .filter(|_| desk.requests.len() == 100)
            .map(|r| r.0);
        view!{<link rel="stylesheet" href="/public/jukebox.css"/><div class="jb-workspace">
            <a href="/collections/jukebox">{tr(TextKey::JukeboxCollections)}</a>
            <h1 >{tr(TextKey::JukeboxChannel)}" · "{desk.name}</h1>
            {feedback(&result)}
            <div class="jb-meta">
            {desk.current.map(|cid|view!{<a href=format!("/collections/jukebox?collection_id={cid}")>{tr(TextKey::JukeboxDeskClips)}" · "{name_for(&desk.collections,cid)}</a>})}
            {desk.viewer_url.map(|url|view!{<a href=url target="_blank" rel="noopener">{tr(TextKey::JukeboxOpenViewer)}" ↗"</a>})}
            </div>
            <nav>
                <a href=format!("/channels/{id}/jukebox?tab=requests") aria-current=(!settings).then_some("page")>{tr(TextKey::JukeboxRequests)}</a>
                <a href=format!("/channels/{id}/jukebox?tab=settings") aria-current=settings.then_some("page")>{tr(TextKey::Settings)}</a>
            </nav>
            <section hidden=!settings>
                <p>{tr(TextKey::JukeboxEnableHint)}</p>
                {(!desk.collections.is_empty()).then(||view!{<form method="post" action=format!("/admin-api/channels/{id}/jukebox/save")>
                    <label class=style::field><span class=style::label>{tr(TextKey::Collection)}</span>
                    <select class=style::select required name="collection_id">
                        <option value="" selected=selected.is_none()>{tr(TextKey::SelectCollection)}</option>
                        {desk.collections.into_iter().map(|(c,name)|view!{<option value=c.to_string() selected={Some(c)==selected}>{name}</option>}).collect_view()}
                    </select></label>
                    <label class=style::field><span class=style::label>{tr(TextKey::GraphicsElement)}</span>
                        <select class=style::select name="catalogue_graphic_id">
                            <option value="0" selected=desk.graphic_id.is_none()>{tr(TextKey::ItemPackageDefault)}</option>
                            {desk.graphics.into_iter().map(|(g,name)|view!{<option value=g.to_string() selected={Some(g)==desk.graphic_id}>{name}</option>}).collect_view()}
                        </select>
                    </label>
                    <label class=style::field><span class=style::label>{tr(TextKey::JukeboxRequestGraphic)}</span>
                        <select class=style::select name="request_graphic_id">
                            <option value="0" selected=desk.request_graphic_id.is_none()>{tr(TextKey::ItemPackageDefault)}</option>
                            {desk.alerts.into_iter().map(|(g,name)|view!{<option value=g.to_string() selected={Some(g)==desk.request_graphic_id}>{name}</option>}).collect_view()}
                        </select>
                    </label>
                    // Legacy standalone QR: only shown so it can be turned off. Attach the
                    // request QR graphic through the channel's decoration instead.
                    {desk.show_request_qr.then(|| view!{<label class=style::checkbox_label><input type="checkbox" name="show_request_qr" value="true" checked=true/>" "{tr(TextKey::JukeboxShowRequestQr)}</label>})}
                    <label class=style::field><span class=style::label>{tr(TextKey::JukeboxRequestPageTheme)}</span>
                        <select class=style::select name="request_theme">
                            <option value="" selected=desk.theme.is_none()>{tr(TextKey::JukeboxRequestPageThemeDefault)}</option>
                            {desk.themes.into_iter().map(|(value,name)|{let chosen=desk.theme.as_deref()==Some(value.as_str());view!{<option value=value selected=chosen>{name}</option>}}).collect_view()}
                        </select>
                    </label>
                    <label class=style::checkbox_label><input type="checkbox" name="automatic_approval" value="true" checked=desk.automatic/>" "{tr(TextKey::JukeboxAutoApproval)}</label>
                    <p><button class=style::btn_primary type="submit">{tr(TextKey::Save)}</button></p>
                </form>})}
                {desk.current.map(|_|view!{<details><summary>{tr(TextKey::Disable)}</summary><form method="post" action=format!("/admin-api/channels/{id}/jukebox/disable")>
                    <button class=btn_class(ButtonVariant::Secondary) type="submit">{tr(TextKey::Disable)}</button></form></details>
                })}
            </section>
            <section hidden=settings>
                {desk.requests.is_empty().then(||view!{<p>{tr(TextKey::JukeboxEmptyQueue)}</p>})}
                <ul class="jb-requests">
                {desk.requests.into_iter().map(|(request,title,state)|view!{<li><strong>{title}</strong>" · "{tr(state_text(state))}
                    {matches!(state,RequestState::Pending|RequestState::Accepted).then(||view!{
                        <form method="post" action=format!("/admin-api/channels/{id}/jukebox/moderate")>
                        <input type="hidden" name="request_id" value=request.to_string()/>
                        <input type="hidden" name="after" value=after.to_string()/>
                        {if state==RequestState::Pending {view!{<button class=btn_class(ButtonVariant::Primary) name="decision" value="approve">{tr(TextKey::JukeboxApprove)}</button>" "<button class=btn_class(ButtonVariant::Secondary) name="decision" value="reject">{tr(TextKey::JukeboxReject)}</button>}.into_any()}
                        else {view!{<button class=btn_class(ButtonVariant::Secondary) name="decision" value="cancel">{tr(TextKey::Cancel)}</button>}.into_any()}}
                        </form>
                    })}</li>}).collect_view()}</ul>
                {(after>0).then(||view!{<a href=format!("/channels/{id}/jukebox")>{tr(TextKey::FirstPage)}</a>})}
                {next.map(|last|view!{<a href=format!("/channels/{id}/jukebox?after={last}")>{tr(TextKey::NextPage)}</a>})}
                {recent_results(desk.recent)}
            </section>
        </div>}.into_any()
    })
}

pub(crate) type RequestRows = Vec<(i64, String, RequestState)>;

fn recent_results(recent: RequestRows) -> impl IntoView {
    (!recent.is_empty()).then(|| {
        view! {
            <details>
                <summary>{tr(TextKey::JukeboxRecentFinished)}" ("{recent.len()}")"</summary>
                <ul class="jb-requests">
                    {recent.into_iter().map(|(_,title,state)|view!{
                        <li>{title}" · "{tr(state_text(state))}</li>
                    }).collect_view()}
                </ul>
            </details>
        }
    })
}

fn state_text(state: RequestState) -> TextKey {
    match state {
        RequestState::Pending => TextKey::JukeboxPending,
        RequestState::Accepted => TextKey::JukeboxAccepted,
        RequestState::Rejected => TextKey::JukeboxRejected,
        RequestState::Queued => TextKey::JukeboxQueued,
        RequestState::Playing => TextKey::NowPlaying,
        RequestState::Played => TextKey::JukeboxPlayed,
        RequestState::Cancelled => TextKey::JukeboxCancelled,
        RequestState::Expired => TextKey::PublicationExpired,
        RequestState::Failed => TextKey::Failed,
    }
}
