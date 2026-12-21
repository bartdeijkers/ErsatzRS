//! Classic group formation mirrors `MultiPartEpisodeGrouper`, `MultiCollectionGroup`
//! and `MultiEpisodeShuffleCollectionEnumerator`. The cursor always counts media.
use super::{shuffle_with_seed, EntityId, PlaybackOrder, SchedulingMediaItem as Media};
use regex::Regex;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::LazyLock,
};

/// Grouping inputs for the selected schedule, indexed by Classic source key.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ClassicShuffleInputs {
    /// Enable title-based multipart grouping for ordinary shuffle.
    pub keep_parts: bool,
    /// Order episodes chronologically across shows before grouping.
    pub collections_as_shows: bool,
    /// Ordered units from multi-collection members, including loose singletons.
    pub members: BTreeMap<String, Vec<Vec<Media>>>,
    /// Validated script assignments, one-based part number by episode ID.
    pub parts: BTreeMap<String, BTreeMap<EntityId, usize>>,
}

/// Return the ordered contents of a grouped multi-collection child.
/// Custom order is already applied by the collection repository.
pub fn order_classic_member(items: &mut [Media], order: PlaybackOrder) {
    match order {
        PlaybackOrder::Chronological => items.sort_by_key(|m| {
            (
                m.release_date.is_none(),
                m.release_date,
                m.season.unwrap_or(i32::MAX),
                m.episode.unwrap_or(i32::MAX),
                m.id,
            )
        }),
        PlaybackOrder::SeasonEpisode => items.sort_by_key(|m| {
            (
                m.season.unwrap_or(i32::MAX),
                m.episode.unwrap_or(i32::MAX),
                m.id,
            )
        }),
        _ => {}
    }
}

fn number(title: &str) -> Option<i32> {
    static PATTERNS: LazyLock<[Regex; 4]> = LazyLock::new(|| {
        [
            r"^.*\((\d+)\)(?: - .*)?$",
            r"^.*\(?Part (\d+)\)?$",
            r"^.*\(([MDCLXVI]+)\)(?: - .*)?$",
            r"^.*\(?Part (\w+)\)?$",
        ]
        .map(|p| Regex::new(p).expect("fixed multipart expression"))
    });
    for (i, p) in PATTERNS.iter().enumerate() {
        let Some(c) = p.captures(title) else { continue };
        let value = &c[1];
        match i {
            0 | 1 => {
                if let Ok(n) = value.parse() {
                    return Some(n);
                }
            }
            2 => {
                return match value {
                    "I" => Some(1),
                    "II" => Some(2),
                    "III" => Some(3),
                    "IV" => Some(4),
                    "V" => Some(5),
                    "VI" => Some(6),
                    "VII" => Some(7),
                    "VIII" | "IIX" => Some(8),
                    "IX" => Some(9),
                    "X" => Some(10),
                    _ => None,
                }
            }
            _ => {
                return [
                    "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
                ]
                .iter()
                .position(|v| value.eq_ignore_ascii_case(v))
                .and_then(|n| i32::try_from(n + 1).ok())
            }
        }
    }
    None
}

fn multipart(items: &[Media], across: bool) -> Vec<Vec<Media>> {
    let mut shows = BTreeMap::new();
    let mut episodes: Vec<Vec<Media>> = Vec::new();
    for m in items.iter().filter(|m| m.show_id.is_some()) {
        let id = if across { None } else { m.show_id };
        let index = *shows.entry(id).or_insert_with(|| {
            episodes.push(Vec::new());
            episodes.len() - 1
        });
        episodes[index].push(m.clone());
    }
    let mut groups: Vec<Vec<Media>> = Vec::new();
    for mut show in episodes {
        order_classic_member(
            &mut show,
            if across {
                PlaybackOrder::Chronological
            } else {
                PlaybackOrder::SeasonEpisode
            },
        );
        let mut last = 0i32;
        for m in show {
            let n = m.title.as_deref().and_then(number).unwrap_or_default();
            if last > 0 && last.checked_add(1) == Some(n) {
                if let Some(group) = groups.last_mut() {
                    group.push(m);
                }
                last = n;
            } else {
                // A skipped number is loose, not the beginning of a new chain.
                last = if last > 0 && n > last { 0 } else { n };
                groups.push(vec![m]);
            }
        }
    }
    groups.extend(
        items
            .iter()
            .filter(|m| m.show_id.is_none())
            .cloned()
            .map(|m| vec![m]),
    );
    groups
}

#[derive(Debug, Clone)]
enum Source {
    Fixed(Vec<Vec<Media>>),
    Parts {
        buckets: Vec<Vec<Media>>,
        loose: Vec<Media>,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct Groups {
    source: Source,
    // Start of each unit and one final sentinel.
    pub(super) offsets: Vec<usize>,
}

impl Groups {
    pub(super) fn singletons(items: &[Media], order: PlaybackOrder) -> Option<Box<Self>> {
        (order == PlaybackOrder::Shuffle).then(|| {
            Box::new(Self {
                source: Source::Fixed(items.iter().cloned().map(|m| vec![m]).collect()),
                offsets: Vec::new(),
            })
        })
    }

    pub(super) fn new(
        input: &ClassicShuffleInputs,
        key: &str,
        items: &[Media],
        order: PlaybackOrder,
    ) -> Option<Box<Self>> {
        if !matches!(
            order,
            PlaybackOrder::Shuffle | PlaybackOrder::MultiEpisodeShuffle
        ) {
            return None;
        }
        let source = if let Some(members) = input.members.get(key) {
            Source::Fixed(members.clone())
        } else if let Some(parts) = input
            .parts
            .get(key)
            .filter(|_| order == PlaybackOrder::MultiEpisodeShuffle)
        {
            let mut buckets = BTreeMap::<usize, Vec<Media>>::new();
            let mut loose = Vec::new();
            for m in items {
                if let Some(part) = parts.get(&m.id) {
                    buckets.entry(*part).or_default().push(m.clone());
                } else {
                    loose.push(m.clone());
                }
            }
            let size = buckets.first_key_value()?.1.len();
            if buckets.values().any(|bucket| bucket.len() != size) {
                return None;
            }
            Source::Parts {
                buckets: buckets.into_values().collect(),
                loose,
            }
        } else if input.keep_parts && items.iter().any(|m| m.show_id.is_some()) {
            let groups = multipart(items, input.collections_as_shows);
            if groups.len() == items.len() {
                return None;
            }
            Source::Fixed(groups)
        } else {
            return None;
        };
        Some(Box::new(Self {
            source,
            offsets: Vec::new(),
        }))
    }

    pub(super) fn shuffle(&mut self, items: &mut Vec<Media>, mut seed: u64) {
        let mut groups = match &self.source {
            Source::Fixed(units) => units.clone(),
            Source::Parts { buckets, loose } => {
                let mut units: Vec<Vec<Media>> = vec![vec![]; buckets.first().map_or(0, Vec::len)];
                for mut bucket in buckets.clone() {
                    shuffle_with_seed(&mut bucket, seed);
                    seed = super::next_random_state(seed);
                    for (unit, m) in units.iter_mut().zip(bucket) {
                        unit.push(m);
                    }
                }
                units.extend(loose.iter().cloned().map(|m| vec![m]));
                units
            }
        };
        shuffle_with_seed(&mut groups, seed);
        items.clear();
        self.offsets.clear();
        for unit in groups {
            self.offsets.push(items.len());
            items.extend(unit);
        }
        self.offsets.push(items.len());
    }

    pub(in crate::scheduling) fn select(
        &mut self,
        (items, index): (&mut [Media], usize),
        policy: &super::super::SchedulingSmartShufflePolicy,
        state: &super::SchedulingSmartShuffleState,
        scope: &str,
        at: super::DateTime<super::Utc>,
        tags: &BTreeMap<EntityId, BTreeSet<String>>,
    ) {
        let Ok(start) = self.offsets.binary_search(&index) else {
            return;
        };
        let windows = self.offsets[start..].windows(2);
        let unions: Vec<BTreeSet<String>> = windows
            .clone()
            .map(|w| {
                items[w[0]..w[1]]
                    .iter()
                    .flat_map(|m| tags.get(&m.id).into_iter().flatten().cloned())
                    .collect()
            })
            .collect();
        let candidates = windows
            .zip(&unions)
            .map(|(w, tags)| super::super::SchedulingSmartShuffleCandidate {
                media_item_id: items[w[0]].id,
                tags,
            })
            .collect::<Vec<_>>();
        let Some(offset) = state.select_candidate(policy, scope, at, &candidates) else {
            return;
        };
        let selected = start + offset;
        let end = self.offsets[selected + 1];
        let count = end - self.offsets[selected];
        items[index..end].rotate_right(count);
        for i in (start + 1..=selected).rev() {
            self.offsets[i] = self.offsets[i - 1] + count;
        }
    }
}

impl Groups {
    pub(super) fn can_change_first(&self, items: &[Media], tail: Option<EntityId>) -> bool {
        self.offsets
            .iter()
            .filter_map(|&i| items.get(i))
            .any(|m| Some(m.id) != tail)
    }

    /// Keep a flat cursor, including a partial unit. Rebind the saved positions
    /// to current metadata, preserving the consumed prefix on a membership edit.
    pub(super) fn reconcile(
        &mut self,
        items: &mut Vec<Media>,
        saved: &super::ClassicMediaCheckpoint,
    ) -> usize {
        let mut positions = BTreeMap::<_, std::collections::VecDeque<_>>::new();
        for (i, key) in saved.ordered_items.iter().enumerate() {
            positions.entry(key.media_item_id).or_default().push_back(i);
        }
        let mut partial = None;
        let mut consumed = Vec::new();
        let mut remaining = Vec::new();
        for pair in self.offsets.windows(2) {
            let mut prefix = Vec::new();
            let mut rest = Vec::new();
            for item in &items[pair[0]..pair[1]] {
                let rank = positions
                    .get_mut(&item.id)
                    .and_then(|queue| {
                        let index = queue
                            .iter()
                            .position(|&i| saved.ordered_items[i] == super::media_identity(item))?;
                        queue.remove(index)
                    })
                    .unwrap_or(usize::MAX);
                if rank < saved.current_index {
                    prefix.push((rank, item.clone()));
                } else {
                    rest.push((rank, item.clone()));
                }
            }
            if !prefix.is_empty() && !rest.is_empty() && rest[0].0 == saved.current_index {
                partial = Some((
                    prefix.len(),
                    prefix.into_iter().chain(rest).collect::<Vec<_>>(),
                ));
                continue;
            }
            if !prefix.is_empty() {
                consumed.push(prefix);
            }
            if !rest.is_empty() {
                remaining.push(rest);
            }
        }
        if remaining.is_empty() && partial.is_none() {
            return 0;
        }
        consumed.sort_by_key(|unit| unit[0].0);
        remaining.sort_by_key(|unit| unit[0].0);
        let cursor =
            consumed.iter().map(Vec::len).sum::<usize>() + partial.as_ref().map_or(0, |(n, _)| *n);
        if let Some((_, unit)) = partial {
            consumed.push(unit);
        }
        items.clear();
        self.offsets.clear();
        for unit in consumed.into_iter().chain(remaining) {
            self.offsets.push(items.len());
            items.extend(unit.into_iter().map(|(_, m)| m));
        }
        self.offsets.push(items.len());
        cursor
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ersatzrs_time::{Duration, TimeZone as _, Utc};

    fn episode(id: i64, show: i64, title: &str) -> Media {
        let mut m = Media::new(id, Duration::minutes(10));
        m.title = Some(title.to_owned());
        m.season = Some(1);
        m.episode = Some(i32::try_from(id).unwrap());
        m.show_id = Some(show);
        m.release_date = Some(
            Utc.with_ymd_and_hms(2026, 1, u32::try_from(id).unwrap(), 0, 0, 0)
                .unwrap(),
        );
        m
    }

    #[test]
    fn classic_group_cooldown_moves_whole_units_and_continues_inside_a_unit() {
        use crate::scheduling::{
            SchedulingSmartShufflePolicy, SchedulingSmartShuffleRecordContext,
            SchedulingSmartShuffleState, SchedulingSmartShuffleUnit,
        };
        let policy: SchedulingSmartShufflePolicy = serde_json::from_str(
            r#"{
            "version":1,"enabled":true,"preset":"custom","scope":"playout","mode":"soft",
            "after_items":2,"include_filler":false,"rules":[{"id":"artist","kind":"artist"}]
        }"#,
        )
        .unwrap();
        let now = Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap();
        let mut state = SchedulingSmartShuffleState::default();
        let tags = BTreeSet::from(["artist:1".to_string()]);
        state.record_unit(
            &policy,
            1,
            "playout:1",
            now,
            &SchedulingSmartShuffleUnit::single(9, tags.clone(), Duration::minutes(10)),
            SchedulingSmartShuffleRecordContext::new(true, false),
        );
        let media = (1..=5).map(|id| episode(id, 1, "A")).collect::<Vec<_>>();
        let mut groups = Groups {
            source: Source::Fixed(vec![media[..2].to_vec(), media[2..].to_vec()]),
            offsets: vec![0, 2, 5],
        };
        let mut e = super::super::MediaEnumerator::new("source", media.clone())
            .with_playback_order(PlaybackOrder::Shuffle);
        groups.select(
            (&mut e.items, 0),
            &policy,
            &state,
            "playout:1",
            now,
            &BTreeMap::from([(2, tags)]),
        );
        assert_eq!(groups.offsets, [0, 3, 5]);
        assert_eq!(
            e.items.iter().map(|m| m.id).collect::<Vec<_>>(),
            [3, 4, 5, 1, 2]
        );
        e.set_index(1);
        let saved = super::super::media_checkpoint(&e);
        let mut restored = media;
        groups.shuffle(&mut restored, 42);
        assert_eq!(groups.reconcile(&mut restored, &saved), 1);
        assert_eq!(groups.offsets, [0, 3, 5]);
        assert_eq!(restored, e.items);
    }

    #[test]
    fn classic_multipart_patterns_and_gaps() {
        for (s, n) in [
            ("A (2) - Finale", 2),
            ("B Part 2", 2),
            ("B (Part 3)", 3),
            ("Test (IIX)", 8),
            ("Part Ten", 10),
            ("X (IV) - ending", 4),
        ] {
            assert_eq!(number(s), Some(n));
        }
        let items = [
            episode(1, 1, "X (1)"),
            episode(2, 1, "X (3)"),
            episode(3, 1, "X (4)"),
            episode(4, 1, "X"),
            episode(5, 1, "X (I)"),
            episode(6, 1, "X Part Two"),
        ];
        assert_eq!(
            multipart(&items, false)
                .iter()
                .map(Vec::len)
                .collect::<Vec<_>>(),
            [1, 1, 1, 1, 2]
        );
    }

    #[test]
    fn classic_multipart_flags_and_chronological_cross_show_order() {
        let items = [episode(2, 2, "B (2)"), episode(1, 1, "A (1)")];
        for keep_parts in [false, true] {
            for collections_as_shows in [false, true] {
                let input = ClassicShuffleInputs {
                    keep_parts,
                    collections_as_shows,
                    ..Default::default()
                };
                let groups = Groups::new(&input, "source", &items, PlaybackOrder::Shuffle);
                assert_eq!(groups.is_some(), keep_parts && collections_as_shows);
                if let Some(mut g) = groups {
                    let mut media = items.to_vec();
                    g.shuffle(&mut media, 123);
                    assert_eq!(media[0].id, 1);
                    assert_eq!(g.offsets, [0, 2]);
                }
            }
        }
    }
}
