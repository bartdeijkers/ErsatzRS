# ADR 0145: Show approved jukebox request codes in the video stream

## Status

Accepted

## Implementation

Implemented (milestone p10b-07, 2026-12-04).

## Context

The video jukebox shows each viewer a private receipt. The prototype also
replaced the channel's scrolling catalogue with the new request code for
three seconds. A video player without access to the request page needs the
same visible acknowledgement.

## Decision

First approval captures only the public code and its collection for the
channel's three-second announcement. Automatic approval happens on
submission. Manual moderation emits the announcement after approval.
Concurrent approvals queue in order for up to 30 seconds. An idempotent
retry or a playout retry does not schedule another notice. Expired notices
cannot replay after a producer restart.

The ticker's existing native graphics producer reads the current
announcement and switches the ticker strip to the centered code. The main
video remains visible behind the code. The regular crawl resumes at its
broadcast-clock position. Native HLS encodes ticker-bearing occurrences
in real time so it can incorporate new requests during an active clip.
Next uses the same strip through its existing real-time canvas producer.

## Consequences

The notice identifies only the requested public code. Its scope is the
channel and the matching repertoire. HLS players see the notice at their
normal live playback delay. Media already encoded and served stays intact.

## References

- [ADR 0141](0141-video-jukebox-request-contract.md)
- [ADR 0142](0142-jukebox-collection-editions.md)
- [Milestone p10b-07](../progress/milestones.toml)
