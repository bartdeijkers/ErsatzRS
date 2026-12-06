# ADR 0142: Share published jukebox codes across channels

## Status

Proposed. The maintainer selected a collection-owned repertoire with codes 001 through 999.

## Implementation

Implemented. An editor can create or prepare a jukebox collection before its
first publication. Adding an artist stores their current clips as individual
members. The SQLite membership regression and the browser trial with the
installed producer verify repeated additions and per-clip publication.

## Context

A viewer enters the three-digit code shown on television. A collection may serve
several channels, each with its own rotation, moderation policy and request history.
Editors need to prepare and inspect a repertoire before assigning its first channel.

## Decision

An ordinary collection owns membership. The **Jukebox collections** screen
publishes an edition of its playable music videos using an enabled
`jukebox.viewer.v1` producer. The producer receives the collection ID, its
eligible clips and its previous assignments. The host checks complete coverage,
unique three-digit codes and stability for every retained clip. It commits the
edition only if the previous generation, producer revision and repertoire still
match. Every attached channel and its on-air ticker read that edition.

Adding an artist to an explicitly selected jukebox collection adds the
artist's current music videos as individual collection members. This also
applies when preparing the first edition. Each direct membership can be
removed on its own. Adding the artist again can include newly scanned clips.
All other collection and playlist types retain their existing artist-add
behavior. Compatibility with earlier jukebox collections that store artists
as members is outside this change. The maintainer will recreate the test
collection after implementation. Codes are unique per media item. Playout
retains intentional playback variants under ADR 0048.

The producer supplies the viewer heading, prompt and assignments in one bounded
invocation at publication. The host renders text on the public viewer route.
Channel attachment selects the edition and the moderation policy. Submitting a
code checks the displayed generation and writes the request under one lock.
The existing request ledger owns quota, admission, scheduling and playback
observations. Each viewer's browser session can read its own receipts.

The editor may explicitly assign or move a batch of numbered positions. Named
inclusive ranges reserve unoccupied positions from automatic allocation.
These mutations use the displayed generation and the same atomic edition as
the ticker. A materialized Block occurrence selects its repertoire by the
regular collection identity in its stored collection key. A viewer request
retains that identity until a matching rotation can claim it.

The optional Jukebox teletext package declares `teletext.pages.v3` and
`jukebox.teletext-catalog.v1`. Its input carries only the output channel's
public catalogue at the guide capture time. Guide source validation for a
channel with this producer includes the selected edition generation. The
existing teletext pipeline composes, validates and publishes the pages.
An operator can select the jukebox as the channel’s only teletext source or
combine it with the programme guide. Disabling teletext leaves the channel’s
viewer, request queue and schedule available.

ErsatzRS-addons owns every installable Phase 10 add-on, its manifest,
entrypoints, configuration and package tests. It also owns the standalone API
example. ErsatzRS owns the operator screens, edition storage, schedule and
playback decisions, and the host contracts that invoke installed packages.

The viewer add-on installation seeds a standard editable subtitle graphics
element for its on-air crawl. A stable link identifies the element after a
rename, update or reinstall. Existing installations are backfilled. Deleting
the element stops the crawl while the public catalogue stays available.
Reinstalling the add-on can seed a missing element again.

Viewer packages can supply the catalogue, alert and QR templates as named,
editable graphics starters in their manifest. The channel selects its catalogue,
alert and QR visibility. Package roles identify defaults across renames.
The host supplies the active edition, approvals and channel-specific request
link. The viewer-facing base URL defaults to the host's public viewer listener.
An optional add-on setting overrides that address for all its channels.

## Consequences

An editor can publish once and attach multiple channels. Updating membership
takes effect on publication. Codes released by removed videos can be reused.
A form from an older edition requires a fresh catalogue. Disabling or removing
the add-on withdraws its published viewer pages. Published code assignments
survive uninstall and remain available for the next publication.

## References

- [Video-jukebox request contract](0141-video-jukebox-request-contract.md)
- [Viewer and adapter reference](../reference/video-jukebox-api.md)
