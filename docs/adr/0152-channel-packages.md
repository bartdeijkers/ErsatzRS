# ADR 0152: Import declarative channel packages

## Status

Accepted (2026-12-18)

## Implementation

Implemented. The [Phase 11 milestones](../progress/milestones.toml)
record the localized operator workflow, recovery and Linux x64 playback
evidence. Release qualification is separate. The [Next embedded text
limits](0100-next-alpha-embedded-text-subtitle-limits.md)
continue to apply.

## Context

ErsatzTV has no packaged channels. An ErsatzRS operator should be able to
review one upload and obtain a programmed channel without configuring each
source. The publisher controls the initial presentation and the feed. A feed
can change independently of the ZIP and of an operator's local decisions.

## Decision

### Package and feed v1

Use a bounded ZIP with a root `channel.json` manifest, a required PNG logo
and optional named PNG graphics with declarative placement. Only declared
assets are allowed. Archive names never select paths on the server. No code,
templates, external graphics, add-on installations or configuration secrets
are accepted. The package ID is stable across revisions. It is separate from
the display name, server-assigned channel number and database identity.

The JSON manifest selects exactly one feed, either a bundled `feed.ndjson`
or an HTTPS URL. Version 1 covers both the manifest and NDJSON records. One
record per programme gives a stable item ID scoped to the package and a
source URL, with optional metadata. Preserve feed order. Reject malformed,
duplicate or oversized input as a unit before any publication. Publishers
can validate the archive and a separate copy of a remote feed offline.
An offline URL check establishes neither reachability nor provider support.
See the [version 1 reference](../reference/channel-packages.md) for field
names and limits. The contract crate parses the documents. Infrastructure
reads the archive and decodes each PNG within fixed bounds. Signature checks
alone cannot prove the declared dimensions or detect missing image data.

### Trust and ownership

Require the existing Unknown Sources gate and explicit administrator
confirmation after preview. Show the identity, origin, affected channel and
changes. Bind confirmation to the validated revision. A signature is not
required. Checking a ZIP never executes an add-on or fetches a URL. For
network ingestion, bound time and bytes, reject credentials, redirects and
non-public destinations, and enforce the address policy at connection time.
Do not expose URLs, provider responses or private filesystem paths in errors.

Create an editable channel using existing defaults and an available number.
Keep an incomplete channel disabled until playout is ready. Scope graphics
and artwork to the package using host-owned identities. Never adopt an
operator object by name. Repeating an import must not duplicate objects.
Track package provenance separately from operator edits. Preserve local
overrides, replacements, international tracks and operator-owned media.

The application holds up to four unconfirmed archives in memory per
server, each valid for 15 minutes. A review link and its one-use form
token are distinct. Revoking trust clears pending reviews. Confirmation
consumes the token and revalidates the original archive and its digest.
Store the confirmed archive and asset ownership separately from the
editable channel. Reserve host-generated filenames before writing.
Publish the disabled channel, artwork, graphics, archive and ownership
in a single SQLite transaction that also clears those reservations.
Recovery can then remove unpublished files after an interruption.

### Programming and lifecycle

Only a confirmation that describes automatic programming authorizes a
programming job. Create it in the same transaction as the disabled
channel. Do not enqueue older identity-only imports during migration.
Checkpoint the complete feed before provider access and store each
resolved provider identity before optional detail enrichment. Expiring
leases fence each step and use the original channel ID and digest.
Store the position and issue of each programme independently from the
provider's identity, including repeated uses of one media item.

Create a separate managed list per provider without looking up an
operator list by URL. Its managed manifest identifies a local snapshot
under the reserved `channel-package.invalid` domain. Scans always use the
published snapshot for this list. Materialize the initial ordered playlist
from the package libraries after publication. Check the current playout
window and ownership before enabling the channel and guide together.

Use ADR 0072 routing and validate the chosen add-on's permissions. Do not
guess between tied claims or play unmatched URLs directly. Report these
items individually and continue with resolvable items. Fill missing metadata
through `remote-stream.item.v2` using the provider's own resolved item ID,
never the feed ID. Reuse the managed library projections and
publication machinery, and schedule playable entries in feed order. Keep
the last working lineup on errors or when there is no playable replacement.

Bundled feeds change by confirmed reimport. HTTPS feeds support manual
refresh and optional scheduled refresh, off by default. A complete new
snapshot can mark missing items inactive. Retain their media, overrides
and identities for reappearance. A failed or partial fetch cannot imply
removal. Detaching a package stops refresh and leaves the channel and
media intact. Deleting a channel stays an explicit operator action.

The v1 schedule runs every 24 hours. Successful ZIP replacement resets
that permission and keeps the local channel and its artwork. The worker
separates candidate state from the active archive and stable item history.
Use revision checks on admin actions and expiring leases on workers.
Commit playlist changes with the accepted snapshot and a durable Classic
refresh request. The existing scheduler publishes the timeline separately.
Surface actionable feed, provider and asset failures in Health.

Present the latest attempt separately from the active lineup. An
explicit provider rejection means unavailable. Missing, ambiguous or
failed checks mean unknown. Both states exclude a programme from new
playout. Retry a single source only from an authorized snapshot, bound
to the current revision and position. Never take a URL from a retry form
or promote a discarded replacement through it. Preserve all unrelated
provider checkpoints. A failed remote import can use manual refresh.

## Consequences

The publisher can distribute a reproducible snapshot or keep a schedule
current. Playback still depends on available sources and installed add-ons.
The host must maintain provenance, protect refresh against concurrent edits
and recover interrupted imports before activating an incomplete channel.

## Alternatives Considered

- M3U and XMLTV would require extra conventions for stable identity,
  grouping and metadata enrichment.
- Allowing both feeds in one package would make the reviewed revision
  ambiguous. Executable packages would also require a different trust model.
- Replacing the complete channel on refresh would lose local edits.

## References

- [Channel packages](../../plans/channel-packages.md)
- [Source routing](0072-declared-source-hosts-and-default-remote-stream-addon.md)
- [Offline add-on trust](0081-use-local-addon-repositories.md)
