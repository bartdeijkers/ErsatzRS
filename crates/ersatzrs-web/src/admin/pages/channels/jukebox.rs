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
#[cfg(feature = "ssr")]
use crate::host::jukebox::admin_data as load;

#[derive(Default)]
pub(crate) struct Workspace {
    pub(crate) collections: Vec<(i64, String)>,
    pub(crate) channels: Vec<(i64, String)>,
    pub(crate) addons: Vec<(String, String)>,
    pub(crate) published: Vec<Published>,
    pub(crate) edition: Option<codes::Edition>,
}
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
    pub(crate) requests: Vec<(i64, String, RequestState)>,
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
pub fn JukeboxCollectionsPage() -> impl IntoView {
    let q = use_query_map().get_untracked();
    let selected = q.get("collection_id").and_then(|v| v.parse::<i64>().ok());
    let result = q.get("result").unwrap_or_default();
    let edit_clip = q.get("clip").and_then(|v| v.parse::<i64>().ok());
    let select_all = q.get("select").as_deref() == Some("all");
    let cooldown_result = q.get("cooldown_result").unwrap_or_default();
    #[cfg(feature = "ssr")]
    let data = load::workspace(selected);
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
        view!{
            <div class=style::page>
            <h1 class=style::page_title>{tr(TextKey::JukeboxCollections)}</h1>
            {feedback(&result)}
            {(show_cooldown_feedback_at_top && !cooldown_result.is_empty()).then(||cooldowns::feedback(&cooldown_result))}
            <section class=style::card>
                <h2>{tr(TextKey::JukeboxPublish)}</h2>
                <p>{tr(TextKey::JukeboxPublishHint)}</p>
                <details><summary>{tr(TextKey::AddCollection)}</summary>
                    <form method="post" action="/admin-api/collections/jukebox/create">
                        <label class=style::field><span class=style::label>{tr(TextKey::NewCollectionName)}</span>
                            <input name="name" required maxlength="50"/>
                        </label>
                        <button class=style::btn_primary type="submit">{tr(TextKey::AddCollection)}</button>
                    </form>
                </details>
                {no_collection.then(||view!{<p>{tr(TextKey::NoCollections)}</p>})}
                {no_addon.then(||view!{<p>{tr(TextKey::JukeboxNoAddon)}" "<a href="/settings/addons">{tr(TextKey::Addons)}</a></p>})}
                {(!no_collection).then(||view!{
                    <form method="post" action="/admin-api/collections/jukebox/publish">
                        <label class=style::field><span class=style::label>{tr(TextKey::Collection)}</span>
                        <select name="collection_id" class=style::select required>
                            <option value="" selected=regular.is_none()>{tr(TextKey::SelectCollection)}</option>
                            {data.collections.iter().map(|(id,name)|view!{<option value=id.to_string() selected={Some(*id)==regular}>{name.clone()}</option>}).collect_view()}
                        </select></label>
                        <button type="submit" formaction="/admin-api/collections/jukebox/prepare">{tr(TextKey::JukeboxPrepareCollection)}</button>
                        {(!no_addon).then(||view!{
                        <label class=style::field><span class=style::label>{tr(TextKey::Addon)}</span>
                        <select name="addon_id" class=style::select required>
                            {data.addons.into_iter().map(|(id,name)|{let active=current_addon.as_ref()==Some(&id);view!{<option value=id selected=active>{name}</option>}}).collect_view()}
                        </select></label>
                        <button class=style::btn_primary type="submit">{tr(TextKey::JukeboxPublish)}</button>
                        })}

                    </form>
                })}
                {regular.map(|id|view!{<p><a href=format!("/media/collections/{id}")>{tr(TextKey::EditCollection)}</a></p>})}
            </section>
            <section class=style::card><h2>{tr(TextKey::Published)}</h2>
            {data.published.is_empty().then(||view!{<p>{tr(TextKey::NoCollections)}</p>})}
            <ul>{data.published.iter().map(|c| {
                let id=c.id;
                let name=name_for(&data.collections,id);
                view!{<li><a href=format!("/collections/jukebox?collection_id={id}")>{name}</a>
                    " · "{tr(TextKey::JukeboxCodes)}" "{c.count}
                    <ul>{c.channels.iter().map(|ch|view!{<li><a href=format!("/channels/{ch}/jukebox")>{name_for(&data.channels,*ch)}</a></li>}).collect_view()}</ul>
                </li>}
            }).collect_view()}</ul>
            </section>
            {selected.filter(|_|has_details).map(|id|view!{
                <section class=style::card><h2>{name_for(&data.collections,id)}</h2>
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
                {data.edition.map(|edition|codes::editor(id,edition,edit_clip,select_all,&cooldown_result))}
                </section>
            })}
            </div>
        }.into_any()
    })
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
        let selected = selected.or(desk.current);
        let next = desk
            .requests
            .last()
            .filter(|_| desk.requests.len() == 100)
            .map(|r| r.0);
        view!{<div class=style::page>
            <a href="/collections/jukebox">{tr(TextKey::JukeboxCollections)}</a>
            <h1 class=style::page_title>{tr(TextKey::JukeboxChannel)}" · "{desk.name}</h1>
            {feedback(&result)}
            <section class=style::card>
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
                {desk.current.map(|_|view!{<form method="post" action=format!("/admin-api/channels/{id}/jukebox/disable")>
                    <button class=btn_class(ButtonVariant::Secondary) type="submit">{tr(TextKey::Disable)}</button></form>
                    {desk.viewer_url.map_or_else(||view!{<p>{tr(TextKey::JukeboxUnavailable)}</p>}.into_any(), |url|view!{<p><a href=url>{tr(TextKey::JukeboxOpenViewer)}</a></p>}.into_any())}
                })}
            </section>
            <section class=style::card><h2>{tr(TextKey::JukeboxRequests)}</h2>
                {desk.requests.is_empty().then(||view!{<p>{tr(TextKey::NoItems)}</p>})}
                <ul>{desk.requests.into_iter().map(|(request,title,state)|view!{<li><strong>{title}</strong>" · "{tr(state_text(state))}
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
            </section>
        </div>}.into_any()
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
