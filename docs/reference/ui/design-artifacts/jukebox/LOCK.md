# Video jukebox administration

The maintainer locked the interactive design on 2026-12-14, including the
choice of insertion or exchange. The SHA-256 of the approved standalone
`Jukebox-voorbeeld.html` is
`82a811aa7d39939fe4ba8bfa9fe22eec02793f0a6301c208ba72188f2c8b062f`.
The original is retained outside the repository because its examples include
personal library data. The following contract uses synthetic positions.

## Surfaces

- Start with published collections, their counts and channels. Create a
  collection or prepare an existing collection from this overview.
- Open a collection on Clips and codes. Keep named code ranges here. Separate
  source membership and publication review, repeat intervals and channel
  attachment. Show which clips enter or leave at the next publication.
- Separate a channel's request queue from settings for the default edition,
  approval, graphics and viewer theme. Keep a direct link to the public page.
- Use the existing admin shell and theme. Maintain a quiet table with distinct
  artist, title, code, interval and edit columns. Allow roughly 72 pixels per
  desktop row. Stack metadata at narrow widths. Use a single selection bar,
  a tick and tint for selected rows, and a sticky save area for pending edits.

## Interaction

1. Sort by unique three-digit codes 001 through 999. A direct code edit can
   target a free code or explicitly exchange occupied positions. Steppers
   find the next free position. A clip keeps its own repeat interval.
2. Tap a row to toggle selection. Controls do not select the row. Preserve
   selection across pages and report off-page selections. Search and range
   changes clear selection. Retain keyboard selection and move controls.
   To reorder only selected positions, isolate the selection from the actions
   menu. Moving 745 before 015 in a subset of 015, 220 and 745 rotates only
   those three positions. Return to the full list with the selection intact.
3. Drag a selected handle to move the selection in current code order. Drag
   an unselected handle for that clip alone. Use the closest row boundary,
   a full-width insertion line and a destination preview. Hover over the
   previous or next page to continue. Escape cancels the gesture.
4. For a distant move, use Move to. Insertion shifts intervening clips.
   Exchange sends the displaced clips back to the vacated positions. Moving
   745 and 747 to 015 and 016 by exchange changes four assignments. Code 746
   stays put. Overlap must preserve one position per clip.
5. Keep changes local until explicit save, with undo and discard. Reject a
   stale generation or invalid mapping atomically across every linked channel.
   Preserve native forms and the stricter spreadsheet permutation contract.

[ADR 0142](../../../../adr/0142-jukebox-collection-editions.md) and
[ADR 0143](../../../../adr/0143-jukebox-request-cooldowns.md) govern editions
and repeat intervals. This reference does not change viewer or playout policy.
