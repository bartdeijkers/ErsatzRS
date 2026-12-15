# ADR 0143: Configure repeat intervals for jukebox requests

## Status

Accepted in scope on 2026-12-02. The maintainer selected separate inheritance
rules for repeats of a video and repeats of an artist.

## Implementation

Implemented (milestone p10b-04, 2026-12-02).

## Context

An afternoon collection can give a featured clip a shorter repeat interval
while spacing out other clips by the same artist. The same clip can also
appear under another code in the evening collection. The operator needs to
see which rule will apply when a viewer requests it.

## Decision

| Minimum interval between starts | First choice | If unset | Default in Video Jukebox add-on settings |
|---|---|---|---|
| Same video | Item in this jukebox collection | Collection’s same-video interval | 60 minutes |
| Any shared credited artist | Collection’s same-artist interval | Use the add-on default directly | 15 minutes |

The Video Jukebox package in ErsatzRS-addons declares the two defaults in its
settings under the integer keys `VIDEO_COOLDOWN_MINUTES` and
`ARTIST_COOLDOWN_MINUTES`. Both values belong to the host scheduler. Changing
them preserves executable readiness and the current viewer edition. The
package process receives only its executable settings. In **Jukebox collections**, the collection editor offers both
overrides. An item's editor offers only the same-video override. Show each
effective duration and its source. Use whole, nonnegative minutes. Clearing
an override restores inheritance and follows subsequent parent edits. An
explicit zero disables that check at this scope. Reject invalid or
unrepresentable values before saving. Existing collections and items start
with empty overrides.

ErsatzRS stores overrides by collection ID and, for a video, by the pair of
collection ID and media item ID. Renumbering, swapping codes and republishing
preserve a retained clip's override. Reusing its old code gives the replacement
clip its own policy. A collection shares these settings across its channels.

The host resolves the defaults of the viewer add-on selected for the request's
collection and applies the policy for every request source. If no configured
default is available, including for an adapter-only installation, use the
built-in 60 or 15 minutes for the corresponding setting. A v1 adapter request
uses its existing channel catalogue. A coded viewer request uses its recorded
collection when a matching scheduled block offers a slot.

Evaluate each interval against prior aired or reserved starts on the same
channel, including ordinary rotation and starts in another collection.
The proposed start must reach both applicable deadlines. Any shared known
artist credit counts. Without a known credit only the video check applies.
For example, with a collection artist interval of 20 minutes and an item
video interval of 5 minutes, a clip starting at 14:00 can first repeat at
14:20 if there are no intervening plays by that artist.

The maintainer extended the policy to ordinary Block rotation on 2026-12-04.
For a published repertoire on a bound jukebox channel, select an eligible
request first and otherwise prefer a fitting ordinary clip whose intervals
have elapsed. Keep the existing playback order as the tie-breaker. When the
whole repertoire is cooling down, continue ordinary playback and keep pending
requests queued. A shorter interval makes a clip eligible sooner.

A cooling request keeps its queue position. Saving an edit applies it to the
next unclaimed scheduling decision without republishing the viewer catalogue.
The scheduler and transactional playout writer must resolve the same rules
and cover the full applicable history, including intervals longer than one
hour. If a concurrent edit makes a proposed start ineligible, the writer
leaves the request available for a later slot. An edit alone does not revoke
an existing claim. Under the 2026-12-15 amendment to ADR 0141, a Block
refresh may revise unbuffered airtimes to fill earlier rotation slots with
eligible requests. Request lifetime, duplicate admission and per-source rate
limits retain the semantics of ADR 0141.

## Consequences

Changing an add-on default affects every inheriting collection and item on its
next claim. An operator can shorten repeats for one clip while the collection's
artist interval still protects variety. At a daypart boundary the incoming
collection supplies the policy and the channel retains its playback history.

## References

- [Request lifecycle and scheduling](0141-video-jukebox-request-contract.md)
- [Jukebox collection editions](0142-jukebox-collection-editions.md)
- [Feature status and implementation follow-up](../progress/parity/video-jukebox-addon-api.toml)
