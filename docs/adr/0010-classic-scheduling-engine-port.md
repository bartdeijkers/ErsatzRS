# ADR 0010: Classic scheduling engine port

## Status

Accepted

## Implementation

Implemented within the Classic scope. Milestones `ucu-16` and
`ucu-16-continuation` record duration, filler and continuity evidence.
The Classic parity record tracks the subsequent shuffle and rerun corrections.

## Context

ErsatzTV's Classic scheduling engine remains part of the non-web parity target
because imported ErsatzTV databases commonly contain `ProgramSchedule` /
`ProgramScheduleItem` rows. ErsatzRS must build those playouts without requiring
operators to rewrite schedules into Block, Sequential YAML, or Scripted Lua.

The Phase 7 Slice 15 work ported the Classic engine behavior currently needed
by the persisted schedule model: One, Multiple, Duration, and Flood items;
fixed-start behavior; schedule alternates; collection/media enumerator state;
program-schedule anchors; fill-group indices; guide groups; and compatible
`ClassicSchedulingContext` JSON.

## Decision

Keep Classic scheduling as a first-class in-process scheduling engine behind
the shared `PlayoutSchedulingEngine` trait. `PlayoutBuilder` dispatches
`PlayoutScheduleKind::Classic` to `ClassicSchedulingEngine`, while
`ersatzrs-infra` owns SQL-backed Classic reference-data loading from the
ErsatzTV-compatible schema.

Classic remains a compatibility engine. New Rust-only scheduling behavior
should be added to the Block, Sequential YAML, or Scripted engines unless it is
needed to preserve imported ErsatzTV Classic schedule behavior.

## Consequences

Imported ErsatzTV databases with Classic schedules can build playout items
through the same maintenance path as the other engines.

Classic-specific persisted state remains part of the parity contract:
`PlayoutProgramScheduleAnchor`, `PlayoutScheduleItemFillGroupIndex`,
`FillGroupEnumeratorState`, and Classic scheduling context JSON must not drift
from the ErsatzTV shape without a new ADR.

### 2026-07-27 addendum: seed/anchor semantics fix and `RandomRotation`

`Playout.seed` was regenerated only at playout creation, so every later Reset
reproduced the same randomized order. Reset now mirrors ErsatzTV's
`ResetPlayout()` by generating and persisting a new seed.

Refresh continuation must be time-aligned. The playout anchor and undated
collection anchors describe the end of the previously generated horizon;
reusing them after clearing that horizon skips schedule items and media at the
new rebuild start. Refresh therefore resets schedule-item state and accepts
only same-day dated collection checkpoints. Without such a checkpoint it
starts from the playout seed, matching ErsatzTV's anchor filtering rather than
pretending an end-of-horizon position belongs at the rebuild start.

`PlaybackOrder::RandomRotation` is a deliberate, spirit-preserving adaptation
rather than a literal port of ErsatzTV's live
`RandomizedRotatingMediaCollectionEnumerator`. Upstream tracks per-draw group
state and bumps to a different group only when a live draw repeats the
previous one; ErsatzRS's `MediaEnumerator` instead materializes a full
arranged order once per cycle (the same pattern `Shuffle`/`ShuffleInOrder`
already use). The adaptation canonicalizes each cycle by ADR 0048 scheduling
item identity — media ID plus audio/subtitle overrides — randomizes items
within groups, and uses a max-heap to interleave repeated groups without
adjacent matches when avoidable. Including the override tuple is necessary
because one media item may appear multiple times with different track
selection; media ID alone leaves their relative order dependent on the prior
shuffle and cannot reconstruct the same persisted cycle. After O(n log n)
canonicalization, singleton groups need only one linear shuffle and a
constant-time seam adjustment; grouped collections add O(n log g) heap work,
avoiding the prior quadratic scan.

Classic anchor context version 2 stores the predecessor media ID used to
materialize each active Random Rotation cycle. A Continue build resolves that
ID back to its show/artist group before reconstructing the seeded cycle, so
persisted build seams produce the same next item as an uninterrupted build.
Older contexts default this additive map to empty.

`PlaybackOrder::Random` now follows ErsatzTV's draw-with-replacement behavior
instead of sharing Shuffle's exhaustive permutation. ErsatzRS retains its
existing deterministic LCG rather than reproducing .NET `Random` byte-for-byte:
the collection state persists the seed and draw count, runtime draws advance
in O(1), and anchor restoration jumps to the required draw in O(log n).

### 2026-08-02 addendum: database-owned runtime-state identities

Classic runtime-state identities are global database primary keys, not
playout-local sequence numbers. ErsatzTV leaves new owned EF entities at their
default identity and lets the database assign the key. ErsatzRS previously
derived a new key from the maximum state ID visible to one playout and then
persisted it with `REPLACE`. Two playouts could therefore choose the same key;
the later write deleted the first playout's enumerator state and caused future
Continue builds to restart shuffled collections, producing consecutive
duplicate movies.

New Classic anchors and fill-group indices now use identity zero as the
in-process "not persisted" marker. The repository omits the key on insert,
captures the SQLite/MySQL generated identity, and uses that identity for the
owned enumerator row. Existing positive identities are retained with strict
`INSERT` semantics; a collision fails and rolls back instead of replacing
another playout. Multiple schedule items that share one content source also
persist exactly one collection enumerator, matching ErsatzTV's source-keyed
state.

Upgraded installations audit Classic runtime state before the normal scheduler
cadence. Only a playout with generated items and incomplete, duplicated, or
orphaned enumerator state is rebuilt with Refresh. Every later Continue build
repeats the invariant check as defense in depth, and the health engine reports
any inconsistent playout that remains. No schema migration is required because
both existing schemas already define these identities as auto-incrementing
global primary keys.

## Alternatives Considered

- Drop Classic scheduling and require migration to YAML or Block: rejected
  because it breaks imported ErsatzTV database parity.
- Translate Classic schedules into another engine at import time: rejected
  because it would add lossy conversion rules and make stateful resume behavior
  harder to compare with ErsatzTV.
- Keep Classic only as an admin UI compatibility shell: rejected because
  non-web maintenance must build valid playout rows without web intervention.

## References

- [Project contracts and status](../../plans/INDEX.md)
- [Current phase status](../../STATUS.md)
- [Parity matrix](../reference/parity-matrix.md)
- `$ERSATZTV_SRC/ErsatzTV.Core/Scheduling/`
- `$ERSATZTV_SRC/ErsatzTV.Core/Scheduling/PlayoutBuilder.cs`


### 2026-11-11 addendum: seeded Random Count continuation

UCU-16 row289 replaces a constant per-preset count with actual successive draws
from the existing deterministic Rust LCG seeded by the playout. As with the
accepted Random adaptation above, this preserves deterministic semantics rather
than reproducing .NET generator bytes. The optional `random_count_state` field
in the existing version2 anchor context is included in complete checkpoints,
restored by Continue/Refresh, retained through inactive schedule intervals and
reseeded by explicit Reset. Rejected plain/chapter blocks restore both filler
positions and the draw state. Non-Random-Count contexts retain their old shape.

Classic Continue/Refresh readiness and Health require this state only when an
active preset uses Random Count. Missing old state is refused observably before
published rows are replaced; a verified checkpoint or explicit Reset establishes
a complete sequence. No schema migration or automatic Reset is introduced.
Milestone ucu-16 owns current implementation and acceptance evidence.

### Classic source map, 2026-12-21

The existing schedule, multi-collection and rerun editors persist their options
through the corresponding repositories. No editor or validator changes are
needed. The scheduling repository supplies the active schedule, member order,
show GUIDs and rerun state. Compare these paths under `$ERSATZTV_SRC`:

- `ErsatzTV.Core/Scheduling/PlayoutBuilder.cs`, `MultiPartEpisodeGrouper.cs`,
  `MultiCollectionGrouper.cs`, `MultiCollectionGroup.cs` and
  `ShuffledMediaCollectionEnumerator.cs` define group boundaries and flat indexes.
- `ErsatzTV.Infrastructure/Scheduling/MultiEpisodeShuffleCollectionEnumerator.cs`
  assigns episodes to part buckets. The host resolves GUID-named scripts under
  `scripts/multi-episode-shuffle` using the existing bounded QuickJS runtime.
- `RerunHelper.cs`, `RerunMediaCollectionEnumerator.cs` and the application
  `BuildPlayoutHandler.cs` define first-run eligibility and history changes.

Classic in core owns selection, group-aware cooldowns and continuation.
Infrastructure publishes history in the same SQLite transaction as programme
rows and checkpoints. ADRs 0019 and 0020 govern cooldowns and refresh safety.

A grouped shuffle permutes complete units. The persisted cursor counts
individual media, including positions inside a unit. The optional
`grouped_sources` map in the version 2 Continue context uses the existing
media identities so a Smart Shuffle move survives a restart. Dated Refresh
checkpoints already store the ordered source. Older anchors retain their seed
and flat cursor. Unit cooldowns cover the combined tags and duration.

A show GUID such as `tvdb://123` selects `tvdb_123.js` in the application
data directory under `scripts/multi-episode-shuffle`. The template declares
`numParts` and `partNumberForEpisode(season, episode)`. Numeric parts start
at one. A nonnumeric result leaves the episode loose. Only regular files
up to 256 KiB are read. The engine limits script execution to four seconds,
4 MB of heap and two concurrent workers. Missing or invalid templates,
including unequal buckets that would otherwise lose episodes, use ordinary
Shuffle. Groups use the existing deterministic Rust random sequence.

First runs and repeats have separate cursors and playback orders. Both
consult the same set of aired media IDs per playout and rerun collection.
If its requested subset is empty, the source can play any current member.
Only successfully placed first runs add history. Continue and Refresh keep
it across ordinary guide pruning. Explicit Reset replaces the active
collections' history atomically with the new timeline.

### 2026-12-24 addendum: shuffled order across guide extensions

Classic reshuffles the preceding cycle. Applying the same seed to repository
order can therefore repeat or skip an item after a restart. The version 2
`grouped_sources` map also retains flat Shuffle, Shuffle in Order and
Multi-Episode Shuffle permutations. Continue can recover a missing flat
permutation from a unique matching dated checkpoint at the same horizon.
Other legacy anchors keep their seed and cursor behavior.

An inactive alternate keeps its cursor and permutation together in the first
dated checkpoint of its run each UTC day. Later checkpoints may point directly
to that snapshot while the inactive state is unchanged. The day boundary
matches checkpoint retention. Refresh and Classic Playout State health verify
the reference within the same playout before using it. Continue retains a
self-contained horizon so it works without historical rows.
