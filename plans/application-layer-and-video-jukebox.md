# Video-jukebox implementation plan

The subsequent collection editor, daypart scheduling and optional teletext
producer are tracked by milestone `p10b-03`. Their ownership and publication
contract are in [ADR 0142](../docs/adr/0142-jukebox-collection-editions.md).

Milestone `p10b-04` records verification of configurable repeat intervals
for jukebox requests. [ADR 0143](../docs/adr/0143-jukebox-request-cooldowns.md)
defines how collections and individual clips inherit the Video Jukebox
add-on defaults.

Phase 10 follows completed teletext milestone `p9b-02`. Milestones `p10a-01`
through `p10b-02` in [the tracker](../docs/progress/milestones.toml) own
acceptance and evidence. Phase 7 application-boundary history remains in its
completed milestone records and ADR 0051.

Build a durable music-video request queue through the existing application
boundary: transport adapters call `ersatzrs-app`, core ports define policy and
storage, infrastructure implements persistence, and the scheduler consumes work.
Do not use an in-memory queue as the source of truth or introduce a native
plugin ABI. Keep SQL in infrastructure. The
[web/WASM split](web-server-wasm-crate-split.md) must keep application services
native-only; shared hydration DTOs must not depend on concrete services.

## Viewer experience in the prototype

The maintainer's `video-jukebox` prototype at revision `0360dbb` provides
a reference for a Box-style adapter. Its `PlaylistService` assigns codes
001–999 to catalogue videos and keeps existing assignments on catalogue
refresh. The on-screen ticker pairs each code with a title,
the request form submits three digits, and a request event briefly shows the
received code on screen. An already queued clip triggers viewer feedback
without a second playlist entry. These are presentation and interaction
references. [ADR 0141](../docs/adr/0141-video-jukebox-request-contract.md)
owns moderation, durable media identity, duplicate handling, approval order and
safe insertion for the host.

## Phase 10A — Durable video-jukebox domain

### P10A-01 — Product and architecture decisions

Before schema or API work, accept an ADR covering:

- channel scope and eligible music-video sources;
- requester identity, moderation, authorization, and privacy;
- FIFO/priority policy, duplicate and artist/video cooldowns, expiry, and
  per-source rate limits;
- current-item behavior, safe insertion boundaries, cancellation, retries,
  filler interaction, and failure recovery;
- stable add-on transport/versioning and whether adapters run out of process or
  are compiled into the binary.

### P10A-02 — Durable request aggregate and ports

- Add request identity, channel/media identity, source/requester identity,
  idempotency key, queue position, timestamps, and rejection/failure detail.
- Use explicit states: Pending, Accepted, Rejected, Queued, Playing, Played,
  Cancelled, Expired, and Failed.
- Add storage-neutral repository/catalog/policy/clock/event ports and a SQLite
  implementation.
- Make submit, idempotency, claim, and state transition operations atomic.

### P10A-03 — Application use cases and scheduler integration

- Add catalog search, submit, list/status, cancel/moderate, claim, start,
  complete, fail, and recovery use cases.
- Let scheduling claim an accepted request only at the ADR-defined safe
  boundary, attach its request id to the materialized playout item, and preserve
  the currently playing item during refresh.
- Recover accepted/playing work after restart without duplicate scheduling.

## Phase 10B — Add-on ingress and runtime proof

### P10B-01 — Stable add-on transport

- Expose a versioned authenticated HTTP command/query API and an SSE or
  equivalent status/event feed.
- Apply authorization, rate limits, idempotency, and audit logging at the
  application boundary.
- Keep adapter SDK/examples protocol-only; they must not expose SQL, Leptos
  server-function URLs, or scheduler internals.

### P10B-02 — Operations and end-to-end acceptance

- Add health checks for stalled claims, invalid requested media, failed
  scheduler handoff, and add-on configuration.
- Add request/queue/state-transition metrics without logging tokens or private
  media paths.
- Prove duplicate-idempotency handling, rejection policy, restart survival,
  exactly-once scheduling, playing/played transitions, and multiple independent
  add-on sources in a real end-to-end run.

## Vertical-slice completion rule

Every implementation milestone must close with:

- source-vs-port comparison when ErsatzTV behavior exists;
- application unit tests with fake ports;
- infrastructure database tests for SQLite schema and concurrency-sensitive shapes;
- focused web/scheduler tests for adapter and side-effect behavior;
- updated parity debt and milestone evidence;
- `cargo xtask progress check`;
- the narrow wrapper-based Rust test command for changed crates;
- the relevant hydration, Playwright, smoke, or TSDuck gate when the slice
  changes admin interaction or playback behavior.

Run the full multi-configuration repository gate once at the closeout of a
phase, not once per milestone.
