# ADR 0156: IPTV client stream selection and ERS naming

## Status

Proposed

## Implementation

Implemented (IPTV transport and packaged MPEG-TS scripts, 2026-12-27)

## Context

An ordinary channel URL ending in `.ts` can redirect to HLS when that is
the channel default. HDHomeRun tuners need MPEG-TS. A user requesting a TS
playlist also expects the selected transport to survive a later channel edit.
Changing guide IDs would invalidate existing channel mappings.

## Decision

Follow the dedicated HDHomeRun route and the playlist mode aliases in
ErsatzTV v26.17.0. On explicit TS playlist requests include `?mode=ts`
in every stream URL. Upstream emits a bare `.ts` even though its controller
consults the saved mode for that URL. Keep mixed playlists unchanged.

Use `ERS_INSTANCE_ID` for both guide and playlist generation. Preserve the
existing identifier suffix and fall back to `ETV_INSTANCE_ID` when unset.
Use ErsatzRS as the MPEG-TS service provider and `ERS_*` in bundled scripts.
Expose the previous script variables as aliases for operator templates.

## Consequences

Changing the playlist query changes only the returned URLs and Kodi MIME
types. Saved settings and engine selection remain intact. A HEAD request
to an HDHomeRun URL validates the channel and profile without starting
a stream. Only exact copies of previously shipped templates are upgraded.

## Alternatives considered

Bare TS URLs can send a tuner to an HLS playlist. Rewriting all channel
defaults would affect other viewers. Renaming all existing IDs would
require clients to remap the guide.

## References

- [HDHomeRun and IPTV controller](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV/Controllers/IptvController.cs)
- [Channel playlist formatter](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Core/Iptv/ChannelPlaylist.cs)
- [HTTP endpoint reference](../reference/http-endpoints.md)
