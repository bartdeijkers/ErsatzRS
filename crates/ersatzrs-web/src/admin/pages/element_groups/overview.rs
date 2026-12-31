use leptos::prelude::*;

use super::{count, group_icon, style, State, Step};
use crate::admin::i18n::{tr, TextKey as T};
use crate::admin::server_fns::element_groups::{GroupCatalog, GroupDraft, GroupReview};
use crate::admin::ui::primitives::{
    icon::{Icon, IconName},
    page_header::PageHeader,
    table::{list_style, style as table, CompleteTable},
};

#[derive(Clone, Copy)]
struct Filters {
    ready: RwSignal<bool>,
    query: RwSignal<String>,
    kind: RwSignal<String>,
    channel: RwSignal<String>,
}

impl Filters {
    fn matches(self, group: &GroupDraft, catalog: &GroupCatalog) -> bool {
        let kind = match self.kind.get().as_str() {
            "text" => !group.teletext.is_empty(),
            "graphics" => !group.graphics.is_empty(),
            "both" => !group.teletext.is_empty() && !group.graphics.is_empty(),
            _ => true,
        };
        let channel = match self.channel.get().as_str() {
            "" => true,
            "none" => group.channels.is_empty(),
            value => value.parse().is_ok_and(|id| group.channels.contains(&id)),
        };
        let query = self.query.get().trim().to_lowercase();
        let found = |name: &str| name.to_lowercase().contains(&query);
        kind && channel
            && (query.is_empty()
                || found(&group.name)
                || catalog.channels.iter().any(|c| {
                    group.channels.contains(&c.id) && (found(&c.name) || found(&c.number))
                })
                || catalog.teletext.iter().any(|t| {
                    group.teletext.contains(&t.id)
                        && (found(&t.name) || found(&format!("{:03X}", t.page)))
                })
                || catalog
                    .graphics
                    .iter()
                    .any(|g| group.graphics.contains(&g.id) && found(&g.name)))
    }

    fn reset(self) {
        self.query.set(String::new());
        self.kind.set(String::new());
        self.channel.set(String::new());
        super::drawer::focus("gquery");
    }
}

pub(super) fn library(state: State) -> impl IntoView {
    let ready = RwSignal::new(false);
    Effect::new(move |_| ready.set(true));
    let filters = Filters {
        ready,
        query: RwSignal::new(String::new()),
        kind: RwSignal::new(String::new()),
        channel: RwSignal::new(String::new()),
    };
    let matches = Memo::new(move |_| {
        state.catalog.with(|catalog| {
            catalog
                .groups
                .iter()
                .filter(|g| filters.matches(g, catalog))
                .map(|g| g.id)
                .collect::<Vec<_>>()
        })
    });
    let empty = move || matches.with(Vec::is_empty);
    view! {
        <PageHeader title=tr(T::ElementGroups) subtitle=tr(T::ElementGroupDescription)>
            <button type="button" class=list_style::primary data-action="new" hidden=move || !ready.get()
                on:click=move |_| state.open(0, Step::Edit)>
                <Icon name=IconName::Add/>{tr(T::ElementGroupAdd)}
            </button>
        </PageHeader>
        <p hidden=move || ready.get() class=style::fallback>
            {tr(T::ElementGroupJs)}
            <a href="/teletext-elements">{tr(T::TeletextElements)}</a>
            <a href="/graphics-elements">{tr(T::GraphicsElements)}</a>
        </p>
        {search(filters, state)}
        {feedback(state)}
        {pending(state)}
        <section class=style::listing aria-label=tr(T::ElementGroups) hidden=empty>
            <div class=table::wrapper>
                <CompleteTable headers=vec![T::Group,T::Content,T::ElementGroupLinkedTo]>
                    {move || state.catalog.with(|catalog| {
                        matches.with(|ids| catalog.groups.iter()
                            .filter(|group| ids.contains(&group.id))
                            .map(|group| row(state, ready, catalog, group)).collect_view())
                    })}
                </CompleteTable>
            </div>
            <div class=style::total role="status">
                {move || count(matches.with(Vec::len), T::ElementGroupOne, T::ElementGroupMany)}
            </div>
        </section>
        <div class=style::empty hidden=move || !empty()>
            <p role="status">{tr(T::ElementGroupEmpty)}</p>
            <button type="button" class=style::button data-action="reset"
                hidden=move || !ready.get() || state.catalog.with(|c| c.groups.is_empty())
                on:click=move |_| filters.reset()>{tr(T::ClearFilters)}</button>
        </div>
    }
}

fn search(filters: Filters, state: State) -> impl IntoView {
    view! {
        <div class=style::filters hidden=move || !filters.ready.get()>
            <label class=style::field for="gquery">{tr(T::Search)}
                <span class=style::search>
                    <Icon name=IconName::Search/>
                    <input type="search" id="gquery" placeholder=tr(T::ElementGroupSearch)
                        prop:value=move || filters.query.get()
                        on:input=move |ev| filters.query.set(event_target_value(&ev))/>
                </span>
            </label>
            <label class=style::field for="type">{tr(T::Content)}
                <select id="type" prop:value=move || filters.kind.get()
                    on:change=move |ev| filters.kind.set(event_target_value(&ev))>
                    <option value="">{tr(T::ElementGroupAllTypes)}</option>
                    <option value="text">{tr(T::ElementGroupWithText)}</option>
                    <option value="graphics">{tr(T::ElementGroupWithGraphics)}</option>
                    <option value="both">{tr(T::ElementGroupWithBoth)}</option>
                </select>
            </label>
            <label class=style::field for="station">{tr(T::Channel)}
                <select id="station" prop:value=move || filters.channel.get()
                    on:change=move |ev| filters.channel.set(event_target_value(&ev))>
                    <option value="">{tr(T::ElementGroupAllChannels)}</option>
                    <option value="none">{tr(T::ElementGroupUnlinked)}</option>
                    {move || state.catalog.with(|c| c.channels.iter().map(|channel| {
                        let id = channel.id.to_string();
                        view! {
                            <option value=id.clone() selected=filters.channel.get_untracked()==id>
                                {format!("{} · {}", channel.number, channel.name)}
                            </option>
                        }
                    }).collect_view())}
                </select>
            </label>
        </div>
    }
}

fn row(
    state: State,
    ready: RwSignal<bool>,
    catalog: &GroupCatalog,
    group: &GroupDraft,
) -> impl IntoView {
    let id = group.id;
    let channels = catalog
        .channels
        .iter()
        .filter(|c| group.channels.contains(&c.id))
        .map(|c| format!("{} · {}", c.number, c.name))
        .collect::<Vec<_>>()
        .join(", ");
    let pages = group.teletext.len();
    let graphics = group.graphics.len();
    let linked = group.channels.len();
    let missing = catalog
        .graphics
        .iter()
        .any(|g| g.missing && group.graphics.contains(&g.id));
    let link_label = format!("{} · {}", tr(T::ElementGroupLinkChannels), group.name);
    let export_label = format!("{} · {}", tr(T::ElementGroupExport), group.name);
    let blocked = !group.exportable;
    view! {
        <tr class=table::tr data-group-id=id>
            <td class=table::td_title>
                <div class=style::identity>
                    {group_icon()}
                    <div>
                        <button class=style::name type="button" data-action="edit" hidden=move || !ready.get()
                            on:click=move |_| state.open(id, Step::Edit)>
                            <span>{group.name.clone()}</span><Icon name=IconName::ChevronRight/>
                        </button>
                        <strong hidden=move || ready.get()>{group.name.clone()}</strong>
                        <p>{count(pages+graphics,T::ElementGroupItem,T::ElementGroupItems)}</p>
                        <small class=style::missing hidden=!blocked>
                            {tr(if missing { T::ElementGroupMissing } else { T::ElementGroupBlocked })}
                        </small>
                    </div>
                </div>
            </td>
            <td class=table::td data-label=tr(T::Content)>
                <div class=style::stack>
                    <span hidden=pages==0><Icon name=IconName::Teletext/>{count(pages,T::ElementGroupPage,T::ElementGroupPages)}</span>
                    <span hidden=graphics==0><Icon name=IconName::Image/>{count(graphics,T::ElementGroupGraphic,T::ElementGroupGraphics)}</span>
                </div>
            </td>
            <td class=table::td data-label=tr(T::ElementGroupLinkedTo)>
                <div class=style::stack>
                    <strong hidden=linked==0>{count(linked,T::ElementGroupChannel,T::ElementGroupChannels)}</strong>
                    <p>{if linked == 0 {tr(T::ElementGroupUnlinked).to_owned()} else {channels}}</p>
                </div>
            </td>
            <td class=table::td_actions>
                <div class=style::actions>
                    <button class=if linked==0 {style::accent} else {style::button}
                        type="button" data-action="link" aria-label=link_label hidden=move || !ready.get()
                        on:click=move |_| state.open(id, Step::Link)>{tr(T::ElementGroupLink)}</button>
                    <button class=style::clear type="button" data-action="export" hidden=move || !ready.get()
                        aria-label=export_label on:click=move |_| state.open(id, Step::Export)>
                        <Icon name=IconName::Download/>{tr(T::ElementGroupExport)}
                    </button>
                    <span hidden=move || ready.get() || !blocked>{tr(T::ElementGroupBlocked)}</span>
                </div>
            </td>
        </tr>
    }
}

fn feedback(state: State) -> impl IntoView {
    view! {
        <div role="status" id="feedback" tabindex="-1">
            {move || state.receipt.with(|receipt| receipt.as_ref().map(|(id, review)| {
                let id = *id;
                let message = state.catalog.with(|c| saved_message(c, id, review));
                view! {
                    <div class=style::feedback>
                        <Icon name=IconName::Check/>
                        <span>{message}</span>
                        <button class=style::accent type="button" data-action="link-recent"
                            hidden=state.origin.get_value()!=Step::Edit
                            on:click=move |_| state.open(id, Step::Link)>{tr(T::ElementGroupLinkChannels)}</button>
                        <button class=style::clear type="button" data-action="dismiss" aria-label=tr(T::Close)
                            on:click=move |_| { state.receipt.set(None); super::drawer::focus("gquery"); }>
                            <Icon name=IconName::Close/>
                        </button>
                    </div>
                }
            }))}
        </div>
    }
}

fn saved_message(catalog: &GroupCatalog, id: i64, review: &GroupReview) -> String {
    let Some(group) = catalog.groups.iter().find(|g| g.id == id) else {
        return tr(T::ItemSavedValue).to_owned();
    };
    let mut parts = vec![
        group.name.clone(),
        tr(T::ItemSavedValue).to_owned(),
        count(
            group.channels.len(),
            T::ElementGroupChannel,
            T::ElementGroupChannels,
        ),
    ];
    for key in [
        T::ElementGroupSkipped,
        T::ElementGroupStream,
        T::ElementGroupPending,
    ] {
        let channels = catalog
            .channels
            .iter()
            .filter(|c| {
                review.impacts.iter().any(|i| {
                    i.channel_id == c.id
                        && match key {
                            T::ElementGroupSkipped => i.skipped,
                            T::ElementGroupStream => i.graphics_changed,
                            _ => c.pending && !i.skipped,
                        }
                })
            })
            .map(|c| format!("{} · {}", c.number, c.name))
            .collect::<Vec<_>>();
        if !channels.is_empty() {
            parts.push(format!("{} · {}", tr(key), channels.join(", ")));
        }
    }
    parts.join(" · ")
}

fn pending(state: State) -> impl IntoView {
    view! {
        <section class=style::pending hidden=move || !state.catalog.with(|c| c.channels.iter().any(|c| c.pending))>
            <h2>{tr(T::ElementGroupPending)}</h2>
            <p>{tr(T::ElementGroupPendingHelp)}</p>
            {move || state.catalog.with(|c| c.channels.iter().filter(|c| c.pending).map(|channel| {
                view! {
                    <div class=style::split>
                        <div>
                            <strong>{format!("{} · {}",channel.number,channel.name)}</strong>
                            <a class=style::settings hidden=channel.teletext_enabled href=format!("/channels/{}",channel.id)>
                                {tr(T::ElementGroupOutputOff)}
                            </a>
                        </div>
                        <a class=style::accent href=format!("/channels/{}/teletext",channel.id)
                            data-action="publish" aria-label=format!("{} · {} · {}",tr(T::ElementGroupPublish),channel.number,channel.name)>
                            <Icon name=IconName::ChevronRight/>{tr(T::ElementGroupPublish)}
                        </a>
                    </div>
                }
            }).collect_view())}
        </section>
    }
}
