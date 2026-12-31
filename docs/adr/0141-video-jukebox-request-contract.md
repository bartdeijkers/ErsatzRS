# ADR 0141: Schedule viewer requests on a video-jukebox channel

## Status

Accepted by the maintainer on 2026-12-01.

## Implementation

Implemented. Milestone p10b-05 verifies the next eligible clip change inside
a running Block, restoration with pruned history and the private viewer receipt
across direct MPEG-TS, native HLS and qualified Next HLS.
The request ledger, catalogue, atomic playout writer, Block scheduling and
authenticated add-on protocol are implemented. Native direct MPEG-TS, native
HLS and Next HLS verified the full request lifecycle for two sources after
restart. Milestone p10b-02 records the phase-wide verification. The managed
Next worker `0.2.12-c020b7ee-ersatzrs.2` includes the playback observations
on Linux x64, ARM64, ARMv7 and Windows x64.

## Context

A viewer requests a music video through an external add-on. The add-on needs
to tell the viewer whether the channel accepted the request and when it aired.
Two adapters can submit concurrently, and the host can restart between
acceptance, scheduling and playback. The channel must keep playing through
these events. This is an ErsatzRS product extension.

## Decision

### Catalogue and admission

An operator opts a channel into jukebox programming, selects its music-video
collection, and authorizes individual sources for that channel. Search shows
playable, available music videos of known positive duration in that collection,
regardless of library provider. Use the same eligibility check on submission
and again before scheduling. Return catalogue IDs, title, artist and duration.
Use existing media selection for audio and subtitles.

Each adapter has its own revocable credential. The host derives source and
channel permissions from that credential. A requester is an opaque,
source-local identifier supplied by the adapter. The external service keeps
the mapping to the viewer. An adapter may read and cancel its own requests.
Only the operator can moderate across sources or grant a source automatic
approval. New sources require moderation by default. Scope list, status and
event reads to the same permissions as individual requests.

### Ordering and moderation

On admission create a Pending request. On approval assign a monotonically
increasing channel position and move it to Accepted. Automatic approval applies
the same policy in the submit transaction. Serve Accepted requests in approval
order, with equal priority across sources. A pending request does not reserve
airtime. The 2026-12-04 amendment accepts distinct viewers’ votes for the same
video. Each requester can have one outstanding vote per source, channel and
video. Each vote has its own receipt. One approved vote can reserve an airing
and other approvals join that occurrence. Confirmed completion fulfils the
outstanding votes for that channel and video, including pending votes submitted
before the airing ended. Rejected, cancelled and expired votes stay terminal. Record stable reason codes for moderation and policy decisions.

Defaults per channel are a 60-minute video cooldown, a 15-minute
artist cooldown and a 24-hour lifetime from submission for Pending and
Accepted requests. At claim, compare the proposed start to the last aired or
reserved start for that video and each known artist. Skip cooling requests
without losing their positions. Missing artist identity only skips the artist
check. Limit each source to ten new submissions per channel in a rolling
minute. A retry of an identical command returns the original request and
consumes no quota. Reusing the same source/channel idempotency key with a
different payload returns a conflict. Persist quota and idempotency decisions
across restarts.

### Scheduling, cancellation and recovery

A request replaces an ordinary rotation choice at the first eligible clip
change, including inside the current guide block. Finish the playing clip and
its attached filler. Preserve clips already owned by a producer, approved
votes, the guide interval and fixed starts. Choose a request that fits the
remaining airtime and repeat intervals. When none qualifies, continue ordinary
rotation and check again at the next clip. Restore each source from its latest
verified draw before the change. Recheck the claim and timing when the playout
writer publishes the shared channel schedule.

On approval, immediately offer the channel's due refresh intents to the
existing build queue. Keep periodic retries for unavailable or busy workers.
Incremental maintenance resumes after retained clips and committed requests
when a collection changes mid-block. A jukebox refresh may ignore overlaps
wholly before the current clip. Overlaps involving live or buffered material
and future reservations still prevent unsafe publication.

Keep the operator's active queue separate from the eight most recently
finished requests within the last twelve hours. This display window leaves
the durable ledger, replay decisions and playback history intact.

Publish a dedicated jukebox block as one programme in XMLTV and the admin
guide, using its name and materialized guide boundaries. Determine whether
the block qualifies from the source collections of its guide-visible items.
Keep individual playout items available for delivery receipts and on-air
song metadata. Mixed and ordinary blocks retain their configured guide behavior.

Claim the oldest eligible Accepted request and materialize its playout item,
request link, Queued transition and event in one SQLite transaction. Enforce
unique request ownership in storage. Concurrent refreshes and retries must
reuse the committed item unless an earlier eligible clip is available under
the amendment below. Recover publication from the committed playout
through the existing host publication path. Preserve the link through refresh
and restart. A cancellation racing the claim succeeds only while the request
is Pending or Accepted. A committed claim returns a conflict to cancellation.

On 2026-12-15 the maintainer made unbuffered Block airtimes provisional.
A cooldown can leave free rotation clips before a queued request. A preserving
refresh can fill these in approval order among eligible requests, including
requests previously scheduled behind the cooling clip. Respect the producer
and mirror horizon, keep playing and buffered clips fixed and require a valid
slot for every existing claim. Otherwise retain the original reservations.
Move each affected occurrence and all its votes atomically, retaining queue
positions and request IDs. A new physical item ID prevents stale playback
observations from acknowledging the new airing. Replanning alone creates
no state transitions. The viewer receipt displays the latest estimated start.

Start and completion refer to actual channel playout of the linked item.
The first confirmed start records Playing and successful completion records
Played. Multiple viewers and repeated notifications share those transitions.
Scheduling an item or passing its scheduled end alone cannot establish Played.
On restart reconcile the same item with durable playback evidence. Resume
tracking a still-running item. If the interval ended without proof of
completion, record Failed with an explicit reason. Never reinsert an ambiguous
play. Retry transient scheduling failures with bounded backoff within the
request lifetime. Permanent loss of eligible media, terminal playback errors
and exhausted retries record Failed. Rejected, Cancelled, Expired, Failed and
Played are terminal. Each transition and its observable event commit together.

### Next worker playback evidence

On 2026-12-01 the maintainer included Next worker implementation and candidate
qualification in Phase 10. Assign a linked occurrence the opaque Next item ID
`jukebox-v1-<request>-<playout-item>`. The worker advertises its private
`jukebox-v1/observations.json` output through `describe`. It retains the
request and item IDs and the SHA-256 of each published programme segment for
the HLS retention window. After a successful terminal pass reaches the
requested boundary at output frame precision, it marks the final segment.
Failed programmes carry a failure record before fallback. The host checks both
IDs against the owning channel and matches bytes delivered from its public
session before recording playback. Private files stay below the worker output
directory, outside the public segment route. Previews and mirror channels
cannot acknowledge the original request.

### Add-on protocol and operations

Expose a versioned JSON HTTP command/query surface under `/jukebox/v1` on
the management listener, with authenticated SSE for status changes. Keep this
source-scoped surface separate from the host-wide machine credential under
`/api` (ADR 0103). The operator provisions adapter credentials. Restrict each
credential to its configured channels and actions. Transport credentials in
headers over a protected connection. Authenticate before serving any route,
including an event stream, and terminate subscriptions when access is revoked.

Provide catalogue search, submit, list, status and cancel to sources, plus
operator-only moderation. The application service enforces permissions, policy,
idempotency and audit consistently for every caller. Publish stable request
IDs, state names, UTC timestamps, reason codes and a durable event cursor.
Clients reconnect with their last cursor and use list/status to resynchronize
when the cursor has expired. Additive fields are compatible within v1.
Breaking changes require a new major path. Adapters run out of process and
depend only on this protocol.

Use aggregate metrics for queue depth, transitions and age. Keep request ID,
source ID, operation, outcome and time in the operator audit. Keep credentials,
viewer identities and media paths out of logs, metrics and events. Health
reports invalid source configuration, unavailable requested media, stalled
claims and failed handoffs.

## Consequences

Moderated requests can wait behind requests approved earlier. A long clip may
expire on a tightly scheduled channel. A host failure can leave playback
unconfirmed, which the viewer sees as Failed. End-to-end acceptance must
exercise two sources on a real channel, include a restart and correlate the
request with a single materialized item and observed playback completion.

## Alternatives considered

- Interrupting the current programme makes requests immediate but disrupts
  everyone already watching.
- A process-local queue loses accepted requests on restart and cannot atomically
  bind a claim to the durable playout.
- A shared machine key grants adapters unrelated management rights and cannot
  identify the submitting source. A native plugin ABI couples adapters to the
  server build and adds no capability needed for this protocol.

## References

- [Configurable repeat intervals and inheritance](0143-jukebox-request-cooldowns.md)
- [Phase 10 plan and completion rules](../../plans/application-layer-and-video-jukebox.md)
- [Feature status and remaining debt](../progress/parity/video-jukebox-addon-api.toml)
- [Application boundary](0051-application-boundary-and-composition-root.md)
- [SQLite persistence](0080-standardize-on-sqlite.md)
- [Listener isolation](0102-isolate-http-listener-route-surfaces.md)
- [Machine API authentication](0103-separate-machine-api-from-browser-actions.md)
