//! An edition's original three-digit codes are stable row keys until the POST.
//! Selection, intervals and edit links follow these keys across permutations.
use std::collections::{BTreeMap, BTreeSet};

pub(super) type Code = u16;
pub(super) type Keys = BTreeSet<Code>;
pub(super) type Plan = BTreeMap<Code, Code>;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Clip {
    pub key: Code,
    pub media: i64,
    pub artist: String,
    pub title: String,
    pub interval: String,
    pub custom: bool,
}

#[derive(Default)]
pub(super) struct Draft {
    pub clips: BTreeMap<Code, Clip>,
    pub codes: Plan,
    pub selected: Keys,
    pub pinned: Keys,
    pub page: usize,
    pub size: usize,
    pub filter: String,
    pub custom: bool,
    pub range: Option<(Code, Code)>,
    pub history: Vec<Plan>,
    pub focus: Option<Code>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    Insert,
    Swap,
    Assign,
}

impl Draft {
    pub fn new(clips: Vec<Clip>) -> Self {
        Self {
            codes: clips.iter().map(|r| (r.key, r.key)).collect(),
            clips: clips.into_iter().map(|r| (r.key, r)).collect(),
            size: 10,
            ..Self::default()
        }
    }

    pub fn sorted(&self) -> Vec<Code> {
        let mut keys: Vec<_> = self.codes.keys().copied().collect();
        keys.sort_by_key(|k| self.codes[k]);
        keys
    }
    pub fn filtered(&self) -> Vec<Code> {
        self.sorted()
            .into_iter()
            .filter(|k| {
                if !self.pinned.is_empty() {
                    return self.pinned.contains(k);
                }
                let clip = &self.clips[k];
                let n = self.codes[k];
                (!self.custom || clip.custom)
                    && self.range.is_none_or(|(a, b)| (a..=b).contains(&n))
                    && (self.filter.is_empty()
                        || format!("{n:03} {} {}", clip.artist, clip.title)
                            .to_lowercase()
                            .contains(&self.filter))
            })
            .collect()
    }
    pub fn page_keys(&self) -> Vec<Code> {
        self.filtered()
            .into_iter()
            .skip(self.page * self.size)
            .take(self.size)
            .collect()
    }
    pub fn refilter(&mut self) {
        self.selected.clear();
        self.page = 0;
    }
    pub fn toggle_subset(&mut self) {
        if self.pinned.is_empty() {
            self.pinned = std::mem::take(&mut self.selected);
            self.page = 0;
        } else {
            self.selected = std::mem::take(&mut self.pinned);
            if let Some(key) = self.selected.first().copied() {
                self.reveal(key);
            }
        }
    }
    pub fn reveal(&mut self, key: Code) {
        self.focus = Some(key);
        if !self.filtered().contains(&key) {
            self.pinned.clear();
            self.filter.clear();
            self.custom = false;
            self.range = None;
        }
        let keys = self.filtered();
        self.page = keys.iter().position(|k| *k == key).unwrap_or_default() / self.size;
    }
    pub fn group(&self, key: Code) -> Keys {
        if self.selected.contains(&key) {
            self.selected.clone()
        } else {
            Keys::from([key])
        }
    }
    pub fn changes(&self) -> Plan {
        self.codes
            .iter()
            .filter(|(k, n)| k != n)
            .map(|(&k, &n)| (k, n))
            .collect()
    }
    pub fn payload(&self) -> String {
        self.changes()
            .into_iter()
            .map(|(k, n)| format!("{k:03} {n:03}"))
            .collect::<Vec<_>>()
            .join("\n")
    }
    pub fn apply(&mut self, plan: Plan, focus: Code) {
        if plan.is_empty() {
            return;
        }
        let previous = plan.keys().map(|&k| (k, self.codes[&k])).collect();
        self.history.push(previous);
        self.codes.extend(plan);
        if self.changes().is_empty() {
            self.history.clear();
        }
        self.reveal(focus);
    }
    pub fn undo(&mut self) {
        if let Some(previous) = self.history.pop() {
            let key = previous
                .keys()
                .find(|k| self.selected.contains(k))
                .or_else(|| previous.keys().next())
                .copied();
            self.codes.extend(previous);
            if let Some(k) = key {
                self.reveal(k);
            }
        }
    }
    pub fn discard(&mut self) {
        self.history.clear();
        for (k, v) in &mut self.codes {
            *v = *k;
        }
        if let Some(key) = self.selected.first().copied() {
            self.reveal(key);
        } else {
            self.page = 0;
        }
    }
    pub fn free_codes(&self) -> Keys {
        let used: Keys = self.codes.values().copied().collect();
        (1..=999).filter(|n| !used.contains(n)).collect()
    }

    // Only the positions in the filtered ordering take part in a pointer move.
    pub fn drag(&self, group: &Keys, anchor: Code, after: bool) -> Plan {
        let keys = self.filtered();
        let Some(i) = keys.iter().position(|k| *k == anchor) else {
            return Plan::new();
        };
        let gap = i + usize::from(after);
        let at = keys[..gap].iter().filter(|k| !group.contains(k)).count();
        self.insert(&keys, group, at)
    }
    pub fn nudge(&self, group: &Keys, down: bool) -> Plan {
        let keys = self.filtered();
        let at = if down {
            keys.iter()
                .rposition(|k| group.contains(k))
                .and_then(|i| keys.get(i + 1))
        } else {
            keys.iter()
                .position(|k| group.contains(k))
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| keys.get(i))
        };
        at.map_or_else(Plan::new, |&k| self.drag(group, k, down))
    }
    fn insert(&self, keys: &[Code], group: &Keys, at: usize) -> Plan {
        let (moving, mut rest): (Vec<_>, Vec<_>) =
            keys.iter().copied().partition(|k| group.contains(k));
        if at > rest.len() || moving.len() != group.len() {
            return Plan::new();
        }
        rest.splice(at..at, moving);
        rest.into_iter()
            .zip(keys)
            .filter(|(k, old)| k != *old)
            .map(|(k, old)| (k, self.codes[old]))
            .collect()
    }
    pub fn destination(&self, group: &Keys, start: Code, mode: Mode) -> Plan {
        if group.is_empty() || start == 0 || usize::from(start) + group.len() > 1000 {
            return Plan::new();
        }
        let keys = self.sorted();
        if mode == Mode::Insert {
            if let Some(at) = keys.iter().position(|k| self.codes[k] == start) {
                return self.insert(&keys, group, at);
            }
        }
        let selected: Vec<_> = keys.iter().copied().filter(|k| group.contains(k)).collect();
        let targets: Vec<_> = (start..).take(selected.len()).collect();
        let mut plan: Plan = selected
            .iter()
            .copied()
            .zip(targets.iter().copied())
            .collect();
        // When ranges overlap, only source slots outside the target need replacements.
        let mut vacated = selected
            .iter()
            .map(|k| self.codes[k])
            .filter(|v| targets.binary_search(v).is_err());
        let occupants: BTreeMap<_, _> = self.codes.iter().map(|(&k, &v)| (v, k)).collect();
        for &n in &targets {
            let other = occupants.get(&n);
            if other.is_some_and(|k| group.contains(k)) {
                continue;
            }
            let Some(replacement) = vacated.next() else {
                return Plan::new();
            };
            if let Some(&k) = other {
                if mode != Mode::Swap {
                    return Plan::new();
                }
                plan.insert(k, replacement);
            }
        }
        plan.retain(|k, n| self.codes[k] != *n);
        plan
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draft() -> Draft {
        Draft::new(
            (1..=748)
                .map(|key| Clip {
                    key,
                    media: i64::from(key),
                    artist: String::new(),
                    title: String::new(),
                    interval: String::new(),
                    custom: false,
                })
                .collect(),
        )
    }
    #[test]
    fn jukebox_swap_only_changes_source_and_destination_and_undo_tracks_selection() {
        let mut d = draft();
        d.selected = Keys::from([747, 745]);
        let swap = d.destination(&d.selected, 15, Mode::Swap);
        assert_eq!(
            swap,
            Plan::from([(745, 15), (747, 16), (15, 745), (16, 747)])
        );
        d.apply(swap, 745);
        assert_eq!(d.page, 1);
        assert_eq!(d.payload(), "015 745\n016 747\n745 015\n747 016");
        d.undo();
        assert_eq!(d.page, 74);
        assert!(d.payload().is_empty());
        assert_eq!(d.destination(&d.selected, 15, Mode::Insert).len(), 733);
        assert_eq!(
            d.drag(&d.selected, 14, true),
            d.drag(&d.selected, 15, false)
        );
    }
    #[test]
    fn jukebox_subset_reorders_only_the_pinned_positions() {
        let mut d = draft();
        d.selected = Keys::from([15, 220, 745]);
        d.toggle_subset();
        assert_eq!(d.page_keys(), [15, 220, 745]);
        let plan = d.drag(&d.group(745), 15, false);
        assert_eq!(plan, Plan::from([(745, 15), (15, 220), (220, 745)]));
        d.apply(plan, 745);
        d.toggle_subset();
        assert_eq!(d.filtered().len(), 748);
        assert_eq!(d.selected, Keys::from([15, 220, 745]));
    }
    #[test]
    fn jukebox_swap_handles_overlap_holes_and_bounds() {
        let d = draft();
        let group = Keys::from([745, 746]);
        assert_eq!(
            d.destination(&group, 746, Mode::Swap),
            Plan::from([(745, 746), (746, 747), (747, 745)])
        );
        assert_eq!(
            d.destination(&group, 748, Mode::Swap),
            Plan::from([(745, 748), (746, 749), (748, 745)])
        );
        assert!(d.destination(&group, 999, Mode::Swap).is_empty());
        assert!(d.destination(&group, 745, Mode::Swap).is_empty());
        assert!(d.destination(&group, 1, Mode::Assign).is_empty());
    }
}
