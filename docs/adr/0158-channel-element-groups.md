# ADR 0158: Channel element groups

## Status

Proposed

## Implementation

Implemented (PR #379, 2026-12-31)

## Context

Operators reuse the same graphics and teletext pages on several channels.
The two types have different lifetimes. Graphics join an individual playback
request, while a channel keeps broadcasting its accepted teletext edition
until a new edition is explicitly published. Existing channels already have
individual links, page overrides and navigation.

## Decision

Store group membership and channel links separately in SQLite. An element
may belong to more than one group. Resolve a proposed change against the
current channel layouts and the catalog the operator saw. Ask the operator
to resolve occupied page numbers before applying a change. Check the
selected graphic resources outside the write transaction. Inside it, verify
the definitions, repeat the plan, compare it with the confirmation and save
all channel changes together. Delete a group only when its revision still
matches and it has no linked channels.

Record which groups use each channel page. Share existing links and retain
manual ownership when a channel page is customized or used as a navigation
target. Removing the last group link releases only an exclusively owned
page. Track outstanding publication work independently of the group.
Applying a group leaves the active edition and the output switch alone.

Resolve channel graphics as defaults when selecting playback. Keep an
explicit assignment and its variables when both select the same element.
Preserve video copy paths. A missing resource or unresolved programme
variable on a default can skip that overlay independently. Existing errors
on explicitly assigned elements still reach the caller.

Prepare a versioned ZIP from the library definitions on request. Bind the
download to the reviewed files, including re-encoded image pixels. Exclude
channel identity, page overrides, source paths and original TTI descriptions.
Block the entire export when a required file cannot be packaged safely.

## Consequences

The group editor requires JavaScript. The list is readable during startup.
Changing the catalog in another window can require a reload before saving.
Changing an image between review and download requires a fresh export.
A pending teletext change can outlive a group. A linked group does not
implicitly enable teletext or turn video copying into transcoding.

## Alternatives Considered

- Copying elements to every channel would lose the shared editing model and
  make it difficult to distinguish existing links during removal.
- Publishing as part of the save would bypass validation of the assembled
  channel and the explicit publication decision.
- Copying complete channel packages would include unrelated settings and
  resources.

## References

- [Teletext pages and publication](0121-teletext-pages-transport-and-addon-contract.md)
- [Channel packages](0152-channel-packages.md)
- [Group store](../../crates/ersatzrs-infra/src/element_groups.rs)
- [Browser scenarios](../../tests/e2e/element-groups.spec.ts)
