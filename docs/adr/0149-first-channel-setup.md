# ADR 0149: Optional first-channel setup on Home

## Status

Proposed

## Implementation

Implemented (2026-12-13). The HomePage entry in the
[hydration register](../progress/hydration.toml) records the first-run trial.

## Context

A new server seeds a channel and an FFmpeg profile. Before a programme
can play, an operator still has to discover how to scan a library, choose a
source for a schedule and attach a playout. The upstream dashboard supports
health checks and release notes. The maintainer requested a guided start on a
clean installation.

## Decision

Offer an optional server-rendered wizard on Home only for databases first
initialized by a version with this feature. Seed the prompt preference during
initial migration of an empty database, including scanner-first starts. Keep
the normal dashboard and configuration pages available throughout setup.
Leave an existing database without the preference alone, even when it has no
playout.

Start with a single local movie library. Reuse the normal server language
setting, local library validation, scan queue, Classic schedule editor
defaults, playout build queue and channel preview. Confirm the channel, library
and movie selection before creating anything that can go on air. Use a
library-scoped search as the source for one continuous shuffled schedule item.
Do not change the seeded channel, its engine or profile. Other sources and
more complex configurations remain available in the regular editors.

Use native POST forms. Redirect to Home on success and return invalid folder
input in an uncached correction page. Persist the prompt preference and
normal domain objects. Recompute the step from server state on
every visit and submission. A queued scan, queued build or empty programme
window cannot unlock the preview. Require a fresh review when the selection
changes or a saved schedule needs to be retried.

## Consequences

- Setup can be paused and resumed from another browser on the same server.
  It never needs a second schedule model or browser storage.
- The schedule and its first item commit together. A failed initial build
  admission can leave that schedule available for an explicit retry. The
  wizard never edits an existing schedule or overwrites a playout.
- A failed or interrupted initial schema migration can omit the optional
  invitation. The standard configuration pages remain accessible.
- Count primary movies and return up to three examples from SQLite only after
  the first scan finishes. Recheck all schedule and item settings before reuse.
- A current programme enables the Watch link. Playback still depends on the
  configured runtime and client.

## Alternatives considered

- Showing a wizard whenever a server lacks a playout would interfere with
  installations being restored or intentionally managed by hand.
- A separate sample channel or bundled demo media would leave unwanted state
  in an operator's own lineup.

## References

- `$ERSATZTV_SRC/ErsatzTV/Pages/Index.razor`
- `$ERSATZTV_SRC/ErsatzTV.Infrastructure/Data/DbInitializer.cs`
- [Setup workflow](../../crates/ersatzrs-app/src/onboarding.rs)
- [Build your first channel](../tutorials/getting-started.md)
