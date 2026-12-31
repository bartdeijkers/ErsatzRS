//! Conflict controls are keyed by identity. A server review replaces only
//! consequences and readiness, keeping keyboard focus on the active choice.
use leptos::prelude::*;

use super::{page_label, style, State, Work};
use crate::admin::i18n::{tr, TextKey as T};
use crate::admin::server_fns::element_groups::{
    GroupCatalog, GroupChoice, GroupConflict, GroupDraft, GroupImpact,
};
use crate::admin::ui::primitives::icon::{Icon, IconName};

pub(super) fn contents(state: State) -> impl IntoView {
    view! {
        <For
            each=move || state.review.with(|review| review.conflicts.clone())
            key=|item| (item.channel_id, item.element_id, item.page, item.proposal, item.reuse)
            children=move |item| conflict(state, &item)
        />
        <section id="impact" tabindex="0" aria-labelledby="impact-title" aria-live="polite"
            aria-busy=move || (state.work.get()==Work::Reviewing).to_string()>
            <h3 id="impact-title">{tr(T::ElementGroupImpact)}</h3>
            {move || state.review.with(|review| {
                let draft = state.draft.get_untracked();
                let original = state.original.get_untracked();
                state.catalog.with_untracked(|catalog| {
                    let added = difference(catalog, &draft, &original);
                    let removed = difference(catalog, &original, &draft);
                    let mut impacts = review.impacts.iter().collect::<Vec<_>>();
                    impacts.sort_by_key(|i| (!i.added, i.removed));
                    let rows = impacts.into_iter().map(|impact| {
                        let unresolved = !impact.skipped && review.conflicts.iter().any(|c| {
                            c.channel_id == impact.channel_id && !draft.choices.iter().any(|choice|
                                choice.channel_id == c.channel_id && choice.element_id == c.element_id
                                    && choice.page == Some(c.proposal))
                        });
                        impact_row(catalog, &original, &draft, impact, unresolved)
                    }).collect_view();
                    view! {
                        <p hidden=added.is_empty()>{tr(T::Add)}" · "{added.clone()}</p>
                        <p hidden=removed.is_empty()>{tr(T::ElementGroupRemoved)}" · "{removed.clone()}</p>
                        <div class=style::options>
                            {rows}
                            <p>{tr(T::ElementGroupUnlinked)}</p>
                        </div>
                        <p>{tr(T::ElementGroupUnchanged)}</p>
                    }
                })
            })}
        </section>
    }
}

fn conflict(state: State, item: &GroupConflict) -> impl IntoView {
    let GroupConflict {
        channel_id,
        element_id,
        page,
        proposal,
        reuse,
    } = *item;
    let (channel, element) = state.catalog.with_untracked(|catalog| {
        let channel = catalog.channels.iter().find(|c| c.id == channel_id);
        let element = catalog.teletext.iter().find(|p| p.id == element_id);
        (
            channel.map_or_else(String::new, |c| format!("{} · {}", c.number, c.name)),
            element.map_or_else(String::new, |e| e.name.clone()),
        )
    });
    let adding = state
        .original
        .with_untracked(|g| !g.channels.contains(&channel_id));
    let select_id = format!("collision-{channel_id}-{element_id}");
    let description = format!("{select_id}-help");
    let choice = move || {
        state.draft.with(|g| {
            g.choices
                .iter()
                .find(|v| v.channel_id == channel_id && v.element_id == element_id)
                .map(|v| v.page)
        })
    };
    let disabled = move || {
        state.work.get() == Work::Saving
            || state.draft.with(|g| {
                g.choices.iter().any(|v| {
                    v.channel_id == channel_id && v.element_id != element_id && v.page.is_none()
                })
            })
    };
    let choose = move |value: &str| {
        state.draft.update(|g| {
            g.choices
                .retain(|v| v.channel_id != channel_id || v.element_id != element_id);
            if !value.is_empty() {
                g.choices.push(GroupChoice {
                    channel_id,
                    element_id,
                    page: (value != "skip").then_some(proposal),
                });
            }
        });
        state.review();
    };
    view! {
        <div>
            <div class=if reuse {style::note} else {style::warning} id=description.clone()>
                <Icon name=if reuse { IconName::Info } else {IconName::Warning}/>
                <div>
                    <strong>{format!("{} · {channel}",page_label(if reuse {proposal} else {page}))}</strong>
                    <p>{tr(if reuse {T::ElementGroupShared} else {T::ElementGroupUsed})}</p>
                </div>
            </div>
            <label class=style::field for=select_id.clone()>{format!("{element} · {channel}")}
                <select id=select_id.clone() data-channel=channel_id data-element=element_id aria-describedby=description
                    disabled=disabled on:change=move |ev| choose(&event_target_value(&ev))>
                    <option value="" prop:selected=move || choice().is_none()>{tr(T::ElementGroupResolve)}</option>
                    <option value=format!("{proposal:03X}") prop:selected=move || choice()==Some(Some(proposal))>
                        {format!("{} {proposal:03X}",tr(if reuse {T::ElementGroupReuse} else {T::ElementGroupUse}))}
                    </option>
                    <option value="skip" hidden=!adding disabled=!adding prop:selected=move || choice()==Some(None)>
                        {tr(T::ElementGroupSkip)}
                    </option>
                </select>
            </label>
        </div>
    }
}

fn difference(catalog: &GroupCatalog, before: &GroupDraft, after: &GroupDraft) -> String {
    let pages = catalog
        .teletext
        .iter()
        .filter(|p| before.teletext.contains(&p.id) && !after.teletext.contains(&p.id))
        .map(|p| p.name.as_str());
    let graphics = catalog
        .graphics
        .iter()
        .filter(|g| before.graphics.contains(&g.id) && !after.graphics.contains(&g.id))
        .map(|g| g.name.as_str());
    pages.chain(graphics).collect::<Vec<_>>().join(", ")
}

fn impact_row(
    catalog: &GroupCatalog,
    original: &GroupDraft,
    draft: &GroupDraft,
    impact: &GroupImpact,
    unresolved: bool,
) -> impl IntoView {
    let channel = catalog.channels.iter().find(|c| c.id == impact.channel_id);
    let name = channel.map_or_else(String::new, |c| format!("{} · {}", c.number, c.name));
    let changed = |before: &[i64], after: &[i64]| {
        before.len() != after.len() || before.iter().any(|id| !after.contains(id))
    };
    let status = if impact.skipped {
        T::ElementGroupSkipped
    } else if impact.removed {
        T::ElementGroupUnlink
    } else if impact.added {
        T::ElementGroupNewLink
    } else if impact.teletext_changed
        || impact.graphics_changed
        || changed(&original.teletext, &draft.teletext)
        || changed(&original.graphics, &draft.graphics)
    {
        T::ElementGroupUpdated
    } else {
        T::ElementGroupNoChange
    };
    let icon = if unresolved {
        IconName::Warning
    } else if impact.skipped || impact.removed {
        IconName::Close
    } else {
        IconName::Check
    };
    let mut details = vec![tr(status).to_owned()];
    if unresolved {
        details.push(tr(T::ElementGroupResolve).to_owned());
    } else if !impact.skipped {
        if let Some(channel) = channel {
            if impact.graphics_changed {
                details.push(tr(T::ElementGroupStream).to_owned());
            }
            if impact.pending {
                details.push(tr(T::ElementGroupPending).to_owned());
                if !channel.teletext_enabled {
                    details.push(tr(T::ElementGroupOutputOff).to_owned());
                }
            } else if impact.teletext_changed || channel.pending {
                details.push(tr(T::ElementGroupNoPublication).to_owned());
            }
        }
        details.extend(page_details(catalog, original, draft, impact));
    }
    view! {
        <div class=style::option data-impact-channel=impact.channel_id>
            <Icon name=icon/>
            <div><strong>{name}</strong>
                {details.into_iter().map(|line|view! {<small>{line}</small>}).collect_view()}
            </div>
        </div>
    }
}

fn page_details(
    catalog: &GroupCatalog,
    original: &GroupDraft,
    draft: &GroupDraft,
    impact: &GroupImpact,
) -> Vec<String> {
    let mut details = Vec::new();
    let mut kept = Vec::new();
    let mut removed = Vec::new();
    for page in &catalog.teletext {
        let number = |choices: &[GroupChoice]| {
            choices
                .iter()
                .find(|c| c.element_id == page.id)
                .and_then(|c| c.page)
        };
        let obsolete = original.teletext.contains(&page.id)
            && (impact.removed || !draft.teletext.contains(&page.id));
        if impact.retained.contains(&page.id) {
            let numbers = impact
                .retained_pages
                .iter()
                .filter(|choice| choice.element_id == page.id)
                .filter_map(|choice| choice.page.map(page_label))
                .collect::<Vec<_>>();
            kept.push(format!("{} · {}", page.name, numbers.join(", ")));
        } else if obsolete {
            removed.push(page.name.clone());
        } else if let Some(at) = number(&impact.pages) {
            if at != page.page {
                details.push(format!(
                    "{} · {} → {at:03X}",
                    page.name,
                    page_label(page.page)
                ));
            }
        }
    }
    for graphic in &catalog.graphics {
        if impact.retained_graphics.contains(&graphic.id) {
            kept.push(graphic.name.clone());
        } else if original.graphics.contains(&graphic.id)
            && (impact.removed || !draft.graphics.contains(&graphic.id))
        {
            removed.push(graphic.name.clone());
        }
    }
    if !removed.is_empty() {
        details.push(format!(
            "{} · {}",
            tr(if impact.removed {
                T::ElementGroupUnlink
            } else {
                T::ElementGroupRemoved
            }),
            removed.join(", ")
        ));
    }
    if !kept.is_empty() {
        details.push(format!(
            "{} · {}",
            tr(T::ElementGroupRetained),
            kept.join(", ")
        ));
    }
    details
}
