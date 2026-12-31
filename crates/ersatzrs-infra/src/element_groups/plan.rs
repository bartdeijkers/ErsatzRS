//! Resolve one group as a set. No number is assigned without an explicit
//! choice if a slot is occupied or a matching page already uses another number.

use std::collections::{BTreeMap, BTreeSet};

use ersatzrs_core::repositories::Result;
use ersatzrs_domain::element_groups::{
    GroupCatalog, GroupChoice, GroupConflict, GroupDraft, GroupImpact, GroupReview,
};
use sqlx::SqliteConnection;

use super::{catalog, digest, invalid, key, stale, teletext};

fn unique(items: &[i64]) -> bool {
    items.iter().all(|i| *i > 0) && items.iter().collect::<BTreeSet<_>>().len() == items.len()
}

fn validate<'a>(catalog: &'a GroupCatalog, draft: &GroupDraft) -> Result<Option<&'a GroupDraft>> {
    if !draft.catalog_token.is_empty() && draft.catalog_token != catalog.snapshot {
        return Err(stale());
    }
    let name = draft.name.trim();
    if name.is_empty()
        || name.chars().count() > 80
        || name.chars().any(char::is_control)
        || draft.teletext.is_empty() && draft.graphics.is_empty()
        || !unique(&draft.teletext)
        || !unique(&draft.graphics)
        || !unique(&draft.channels)
    {
        return Err(invalid("invalid-group"));
    }
    let old = catalog.groups.iter().find(|g| g.id == draft.id);
    if draft.id != 0 && old.is_none() || draft.revision != old.map_or(0, |g| g.revision) {
        return Err(stale());
    }
    let name_key = key(name);
    if catalog
        .groups
        .iter()
        .any(|g| g.id != draft.id && key(&g.name) == name_key)
    {
        return Err(invalid("duplicate-group"));
    }
    let mut numbers = BTreeSet::new();
    for &id in &draft.teletext {
        let page = catalog
            .teletext
            .iter()
            .find(|item| item.id == id)
            .ok_or_else(stale)?;
        if !numbers.insert(page.page) {
            return Err(invalid("duplicate-page"));
        }
    }
    if draft
        .channels
        .iter()
        .any(|id| !catalog.channels.iter().any(|c| c.id == *id))
    {
        return Err(stale());
    }
    Ok(old)
}

fn valid_number(n: u16) -> bool {
    (0x100..=0x899).contains(&n) && n & 0xf <= 9 && (n >> 4) & 0xf <= 9
}

fn next_free(numbers: &BTreeSet<u16>) -> Result<u16> {
    (0x110..=0x899)
        .chain(0x100..0x110)
        .find(|n| valid_number(*n) && !numbers.contains(n))
        .ok_or_else(|| invalid("no-free-page"))
}

type Choices = BTreeMap<(i64, i64), Option<u16>>;

fn resolve_pages(
    channel: i64,
    state: &teletext::ChannelState,
    requested: &[(i64, u16)],
    choices: &mut Choices,
    review: &mut GroupReview,
    impact: &mut GroupImpact,
) -> Result<Vec<(i64, u16)>> {
    let mut used = state.reserved.iter().copied().collect::<BTreeSet<_>>();
    let mut existing = BTreeMap::new();
    for slot in &state.slots {
        // Keep previous overrides. A page exclusively owned by this group
        // can be replaced when the operator removes that element.
        if slot.ours {
            existing.insert(slot.element_id, slot.page);
        }
        if !slot.ours || slot.shared || requested.iter().any(|(id, _)| *id == slot.element_id) {
            used.insert(slot.page);
        }
    }
    let mut reserved = used.clone();
    reserved.extend(requested.iter().map(|(_, n)| *n));
    let mut result = Vec::new();
    let mut unresolved = false;
    for &(id, base) in requested {
        let same = state
            .slots
            .iter()
            .filter(|s| {
                s.element_id == id && valid_number(s.page) && !state.reserved.contains(&s.page)
            })
            .min_by_key(|s| (!s.ours, s.page != base, s.page));
        let current = existing.get(&id).copied();
        let desired = current.unwrap_or(base);
        let mut n = desired;
        if same.is_none_or(|s| s.page != desired)
            && (used.contains(&desired) || !valid_number(desired) || same.is_some())
        {
            let proposal = if let Some(s) = same {
                s.page
            } else {
                next_free(&reserved)?
            };
            review.conflicts.push(GroupConflict {
                channel_id: channel,
                element_id: id,
                page: desired,
                proposal,
                reuse: same.is_some(),
            });
            match choices.remove(&(channel, id)) {
                Some(Some(number)) if number == proposal => {}
                Some(None) if impact.added => impact.skipped = true,
                Some(_) => return Err(stale()),
                None => unresolved = true,
            }
            n = proposal;
        }
        used.insert(n);
        reserved.insert(n);
        result.push((id, n));
    }
    if impact.skipped {
        result.clear();
    } else if unresolved {
        review.ready = false;
    }
    Ok(result)
}

fn summarize_pages(state: &teletext::ChannelState, pages: &[(i64, u16)], impact: &mut GroupImpact) {
    let before = state
        .slots
        .iter()
        .map(|s| (s.element_id, s.page))
        .collect::<BTreeSet<_>>();
    let mut after = pages.iter().copied().collect::<BTreeSet<_>>();
    let choice = |(element_id, page)| GroupChoice {
        channel_id: impact.channel_id,
        element_id,
        page: Some(page),
    };
    impact.pages = pages.iter().copied().map(choice).collect();
    for s in &state.slots {
        if !s.ours || s.shared {
            after.insert((s.element_id, s.page));
        }
        if s.ours && !pages.iter().any(|(id, _)| *id == s.element_id) {
            for other in state
                .slots
                .iter()
                .filter(|o| o.element_id == s.element_id && o.shared)
            {
                if !impact.retained.contains(&s.element_id) {
                    impact.retained.push(s.element_id);
                }
                impact
                    .retained_pages
                    .push(choice((s.element_id, other.page)));
            }
        }
    }
    impact.pending = teletext::needs_publication(state, pages);
    impact.teletext_changed = before != after;
}

fn summarize_graphics(
    catalog: &GroupCatalog,
    missing: &BTreeSet<i64>,
    old: &GroupDraft,
    draft: &GroupDraft,
    impact: &mut GroupImpact,
) -> bool {
    let others = catalog
        .groups
        .iter()
        .filter(|g| g.id != draft.id && g.channels.contains(&impact.channel_id))
        .flat_map(|g| g.graphics.iter().copied())
        .collect::<BTreeSet<_>>();
    let before = if impact.added {
        &[][..]
    } else {
        old.graphics.as_slice()
    };
    let after = if impact.removed || impact.skipped {
        &[][..]
    } else {
        draft.graphics.as_slice()
    };
    let output = |items: &[i64]| {
        items
            .iter()
            .copied()
            .filter(|id| !others.contains(id))
            .collect::<BTreeSet<_>>()
    };
    impact.graphics_changed = output(before) != output(after);
    impact.retained_graphics = before
        .iter()
        .copied()
        .filter(|id| !after.contains(id) && others.contains(id))
        .collect();
    after
        .iter()
        .any(|id| !before.contains(id) && missing.contains(id))
}

pub(super) async fn review(
    conn: &mut SqliteConnection,
    draft: &GroupDraft,
    resources: &catalog::Preflight,
) -> Result<GroupReview> {
    let data = catalog::load(conn).await?;
    let missing = resources.check(&data, draft)?;
    let snapshot = data.fingerprint(draft)?;
    let catalog = &data.catalog;
    let empty = GroupDraft::default();
    let old = validate(catalog, draft)?.unwrap_or(&empty);
    let mut choices = Choices::new();
    for choice in &draft.choices {
        if choices
            .insert((choice.channel_id, choice.element_id), choice.page)
            .is_some()
        {
            return Err(stale());
        }
    }
    let mut requested = catalog
        .teletext
        .iter()
        .filter(|p| draft.teletext.contains(&p.id))
        .map(|p| (p.id, p.page))
        .collect::<Vec<_>>();
    requested.sort_unstable_by_key(|&(_, page)| page);
    let mut review = GroupReview {
        ready: true,
        ..Default::default()
    };
    let mut states = Vec::new();
    for c in catalog
        .channels
        .iter()
        .filter(|c| draft.channels.contains(&c.id) || old.channels.contains(&c.id))
    {
        let mut impact = GroupImpact {
            channel_id: c.id,
            added: !old.channels.contains(&c.id),
            removed: !draft.channels.contains(&c.id),
            ..Default::default()
        };
        let state = teletext::channel_state(conn, c.id, draft.id).await?;
        let pages = if impact.removed {
            vec![]
        } else {
            resolve_pages(
                c.id,
                &state,
                &requested,
                &mut choices,
                &mut review,
                &mut impact,
            )?
        };
        summarize_pages(&state, &pages, &mut impact);
        review.blocked |= summarize_graphics(catalog, missing, old, draft, &mut impact);
        states.push(digest(&(c, &state))?);
        review.impacts.push(impact);
    }
    if !choices.is_empty() {
        return Err(stale());
    }
    review.ready &= !review.blocked;
    review.token = digest(&(&snapshot, old, &states, &review))?;
    Ok(review)
}
