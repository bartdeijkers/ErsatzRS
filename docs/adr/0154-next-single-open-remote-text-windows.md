# ADR 0154: Prepare embedded Next captions in single-open remote windows

## Status

Accepted 2026-12-26

The maintainer approved a host adapter for both source types covered by
[ADR 0100](0100-next-alpha-embedded-text-subtitle-limits.md).

## Implementation

Implemented (next_engine/remote_text, 2026-12-26)

## Context

The managed Next worker needs a separate finite text source for Burn.
Convert waits for the selected text input to end before it starts video.
A live programme may never end. A second request for an ordinary add-on
stream would consume a transfer that has already been claimed.

## Decision

Use the existing authenticated dynamic callback and the managed FFmpeg
CLI. Keep one ingest process per active occurrence and session. Select
the published streams on direct live input. For an installed producer,
use the existing single preparation and fresh stream matching. Pass its
seek once. Revalidate the publication before returning each window.

Stream-copy video and selected audio, normalize selected text to SubRip,
and cut temporary Matroska files at keyframes with a four-second target.
The segment muxer's completion records supply the actual interval.
Adjacent windows share one edge when timestamp rounding differs by up
to one millisecond. Reject larger gaps or overlaps.
Extract only from a completed file. Clip cues at the boundary, carry their
remaining time across quiet windows and omit an empty sidecar only after
successful extraction. Return a finite item and a distinct ID for each
window so Next can burn the sidecar or convert it to HLS WebVTT without
reusing the previous conversion. Preserve the scheduled end and overlays.

Use the existing session cleanup and quarantine boundary for the reader,
local probe and text extraction. Repeated callbacks revalidate the
publication before reusing a window. Limit read-ahead,
monitor temporary files and bytes, and reject failures through the existing
dynamic callback error path. Never use an item-only extraction cache,
reopen the producer, silently substitute a different language or switch
playback engines.

## Consequences

Startup waits for a complete keyframe interval, which must fit the callback
deadline. The session monitors its private spool at 16 files or 256 MiB and
bounds combined subtitle text at 256 KiB per window. Long keyframe intervals,
unusable timestamps, unsupported codecs and incompatible remuxes can prevent
playback. SubRip normalization preserves timed text and can lose styling.
Image subtitles, external sidecars, source teletext, retained intervals and
prepared artifacts keep their existing paths. Converted captions remain on
HLS under [ADR 0099](0099-next-hybrid-converted-subtitles-stay-on-hls.md).

## Alternatives considered

- Whole-source extraction blocks live startup and requires another open.
- A worker fork would add a runtime distribution dependency. The existing
  short dynamic item contract already lets the worker consume closed files.

## References

- [Host adapter](../../crates/ersatzrs-infra/src/next_engine/remote_text.rs)
- [Real worker regression](../../crates/ersatzrs-infra/src/next_engine/remote_embedded_text_runtime_tests.rs)
- [Upstream baseline catch-up](../progress/parity/upstream-baseline-catch-up.toml)
