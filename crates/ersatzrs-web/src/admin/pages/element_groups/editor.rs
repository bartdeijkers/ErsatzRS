use std::collections::BTreeSet;

use leptos::prelude::*;

use super::{count, page_label, style, State, Step};
use crate::admin::i18n::{tr, TextKey as T};
use crate::admin::server_fns::element_groups::{group_filename, GroupDraft, GroupGraphic};
use crate::admin::ui::primitives::icon::{Icon, IconName};

pub(super) fn summary(group: &GroupDraft) -> String {
    format!(
        "{} · {}",
        count(
            group.teletext.len(),
            T::ElementGroupPage,
            T::ElementGroupPages
        ),
        count(
            group.graphics.len(),
            T::ElementGroupGraphic,
            T::ElementGroupGraphics
        )
    )
}

fn graphic_kind(graphic: &GroupGraphic) -> &'static str {
    tr(match graphic.kind {
        0 => T::GraphicsElementKindImage,
        1 => T::GraphicsElementKindText,
        2 => T::GraphicsElementKindSubtitle,
        3 => T::GraphicsElementKindMotion,
        4 => T::GraphicsElementKindScript,
        _ => T::Unavailable,
    })
}

pub(super) fn missing_files(state: State) -> impl IntoView {
    let names = Memo::new(move |_| {
        state.catalog.with(|catalog| {
            state.draft.with(|group| {
                catalog
                    .graphics
                    .iter()
                    .filter(|g| g.missing && group.graphics.contains(&g.id))
                    .map(|g| g.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            })
        })
    });
    view! {
        <div class=style::warning hidden=move || names.with(String::is_empty)
            && !(state.step.get()==Step::Review && state.review.with(|review|review.blocked))>
            <Icon name=IconName::Warning/>
            <div>
                <strong>{tr(T::ElementGroupMissing)}<span hidden=move || names.with(String::is_empty)>" · "{move || names.get()}</span></strong>
                <p>{tr(T::ElementGroupMissingHelp)}</p>
            </div>
        </div>
    }
}

fn search(query: RwSignal<String>, id: &'static str, label: T, example: T) -> impl IntoView {
    view! {
        <label class=style::field for=id>{tr(label)}
            <span class=style::search>
                <Icon name=IconName::Search/>
                <input type="search" id=id placeholder=tr(example)
                    on:input=move |ev| query.set(event_target_value(&ev).trim().to_lowercase())/>
            </span>
        </label>
    }
}

fn toggle(ids: &mut Vec<i64>, id: i64, checked: bool) {
    if checked && !ids.contains(&id) {
        ids.push(id);
    } else if !checked {
        ids.retain(|&key| key != id);
    }
}

pub(super) fn elements(state: State) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let pages = state.catalog.with_untracked(|c| {
        c.teletext
            .iter()
            .map(|page| {
                element(
                    state,
                    query,
                    page.id,
                    &page.name,
                    page_label(page.page),
                    true,
                )
            })
            .collect_view()
    });
    let graphics = state.catalog.with_untracked(|c| {
        c.graphics
            .iter()
            .map(|graphic| {
                let mut detail = graphic_kind(graphic).to_owned();
                if graphic.missing || !graphic.portable {
                    detail.push_str(" · ");
                    detail.push_str(tr(if graphic.missing {
                        T::ElementGroupMissing
                    } else {
                        T::ElementGroupLocal
                    }));
                }
                element(state, query, graphic.id, &graphic.name, detail, false)
            })
            .collect_view()
    });
    view! {
        <div class=style::sections>
            <label class=style::field for="groupName">{tr(T::ElementGroupName)}
                <input type="text" id="groupName" maxlength="80" required
                    value=state.original.with_untracked(|g|g.name.clone())
                    on:input=move |ev| state.draft.update(|g|g.name=event_target_value(&ev))/>
            </label>
            <div>
                <div class=style::split>
                    <h3>{tr(T::ElementGroupElements)}</h3>
                    <span role="status">{tr(T::Selected)}" · "
                        {move || state.draft.with(|g|g.teletext.len()+g.graphics.len())}
                    </span>
                </div>
                {search(query,"elementQuery",T::ElementGroupFind,T::ElementGroupByName)}
            </div>
            <div role="group" aria-labelledby="group-pages">
                <h4 id="group-pages">{tr(T::AtlasSection)}</h4>
                <div class=style::options>
                    {pages}
                    <p>{tr(T::NoMatchingRecordsFound)}</p>
                    <a hidden=state.catalog.with_untracked(|c|!c.teletext.is_empty())
                        href="/teletext-elements/add">{tr(T::UploadTeletextPage)}</a>
                </div>
            </div>
            <div role="group" aria-labelledby="group-graphics">
                <h4 id="group-graphics">{tr(T::GraphicsElements)}</h4>
                <div class=style::options>
                    {graphics}
                    <p>{tr(T::NoMatchingRecordsFound)}</p>
                    <a hidden=state.catalog.with_untracked(|c|!c.graphics.is_empty())
                        href="/graphics-elements/add">{tr(T::AddGraphicsElement)}</a>
                </div>
            </div>
            <button type="button" class=style::danger data-action="delete"
                hidden=state.original.with_untracked(|g| g.id==0 || !g.channels.is_empty())
                on:click=move |_| state.leave(Step::Delete)>
                {tr(T::Delete)}
            </button>
        </div>
    }
}

fn element(
    state: State,
    query: RwSignal<String>,
    id: i64,
    name: &str,
    detail: String,
    teletext: bool,
) -> impl IntoView {
    let key = format!("{name} {detail}").to_lowercase();
    let kind = if teletext { "teletext" } else { "graphics" };
    view! {
        <label class=style::option hidden=move || !key.contains(&query.get())>
            <input type="checkbox" name="element" value=id data-kind=kind
                prop:checked=move || state.draft.with(|g|
                    (if teletext { &g.teletext } else { &g.graphics }).contains(&id))
                on:change=move |ev| state.draft.update(|g| {
                    toggle(if teletext { &mut g.teletext } else { &mut g.graphics }, id, event_target_checked(&ev));
                    g.choices.clear();
                })/>
            <Icon name=if teletext { IconName::Teletext } else {IconName::Image}/>
            <span>{name.to_owned()}<small>{detail}</small></span>
        </label>
    }
}

pub(super) fn channels(state: State) -> impl IntoView {
    let query = RwSignal::new(String::new());
    let rows = state.catalog.with_untracked(|c| c.channels.iter().map(|channel| {
        let id = channel.id;
        let key = format!("{} {}",channel.number,channel.name).to_lowercase();
        let linked = state.original.with_untracked(|g|g.channels.contains(&id));
        view! {
            <label class=style::option hidden=move || !key.contains(&query.get())>
                <input type="checkbox" name="channel" value=id
                    prop:checked=move || state.draft.with(|g|g.channels.contains(&id))
                    on:change=move |ev| state.draft.update(|g| {
                        toggle(&mut g.channels,id,event_target_checked(&ev));
                        g.choices.retain(|choice|choice.channel_id!=id);
                    })/>
                <span class=style::number>{channel.number.clone()}</span>
                <span>{channel.name.clone()}<small hidden=!linked>{tr(T::ElementGroupAlreadyLinked)}</small></span>
            </label>
        }
    }).collect_view());
    view! {
        <div class=style::split>
            <h3>{tr(T::Channels)}</h3>
            <span role="status">{tr(T::Selected)}" · "{move || state.draft.with(|g|g.channels.len())}</span>
        </div>
        {search(query,"channelQuery",T::ElementGroupFindChannel,T::ElementGroupByNumber)}
        <div class=style::options>
            {rows}
            <p>{tr(T::NoMatchingRecordsFound)}</p>
        </div>
        <p>{tr(T::ElementGroupLinkHelp)}</p>
    }
}

pub(super) fn export(state: State) -> impl IntoView {
    let group = state.original.get_untracked();
    let catalog = state.catalog.get_untracked();
    let graphics: Vec<_> = catalog
        .graphics
        .iter()
        .filter(|g| group.graphics.contains(&g.id))
        .collect();
    let fonts: BTreeSet<_> = graphics
        .iter()
        .flat_map(|g| g.fonts.iter().map(String::as_str))
        .collect();
    let images: usize = graphics
        .iter()
        .filter(|g| g.portable && !g.missing)
        .map(|g| g.images)
        .sum();
    let blocked = !group.exportable;
    let pages = catalog
        .teletext
        .iter()
        .filter(|p| group.teletext.contains(&p.id))
        .map(|page| entry(IconName::Teletext, &page.name, page_label(page.page)))
        .collect_view();
    let items = graphics
        .iter()
        .map(|g| entry(IconName::Image, &g.name, graphic_kind(g).to_owned()))
        .collect_view();
    let local = graphics
        .iter()
        .filter(|g| !g.portable || g.missing)
        .map(|g| {
            let reason = if g.missing {
                T::ElementGroupMissing
            } else {
                T::ElementGroupLocal
            };
            entry(IconName::Warning, &g.name, tr(reason).to_owned())
        })
        .collect_view();
    view! {
        <div class=style::sections>
            <section>
                <h3>{tr(T::ElementGroupInFile)}</h3>
                <div class=style::options>{pages}{items}</div>
            </section>
            <section>
                <h3>{tr(T::ElementGroupFiles)}</h3>
                <div class=style::options>
                    <div class=style::option hidden=group.teletext.is_empty()>
                        <Icon name=IconName::Check/>{tr(T::ElementGroupIncludes)}
                    </div>
                    <div class=style::option hidden=images==0>
                        <Icon name=IconName::Check/>{tr(T::ElementGroupImages)}" · "{images}
                    </div>
                    <div class=style::option hidden=fonts.is_empty()>
                        <Icon name=IconName::Info/>
                        <span>{tr(T::ElementGroupFonts)}<small>{fonts.iter().copied().collect::<Vec<_>>().join(", ")}</small></span>
                    </div>
                    {local}
                    <p>{tr(T::None)}</p>
                </div>
            </section>
            <p hidden=!group.rename_for_export>{tr(T::ElementGroupRename)}</p>
            <strong class=style::warning hidden=!blocked><Icon name=IconName::Warning/>{tr(T::ElementGroupBlocked)}</strong>
            <div>
                <h4>{tr(T::ElementGroupExcluded)}</h4>
                <p>{tr(T::ElementGroupExportHelp)}</p>
            </div>
            <p hidden=blocked>{tr(T::TeletextElementFile)}" · "<code>{group_filename(&group)}</code></p>
        </div>
    }
}

fn entry(icon: IconName, name: &str, detail: String) -> impl IntoView {
    view! {
        <div class=style::option>
            <Icon name=icon/><span>{name.to_owned()}<small>{detail}</small></span>
        </div>
    }
}
