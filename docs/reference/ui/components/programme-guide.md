# Programme guide

**Status:** Implemented

The [guide](../../../../crates/ersatzrs-web/src/admin/pages/channels/guide.rs)
renders a 26-hour projection for both `/epg` and `/channels/:id/watch`.
The route owns its 30-second refresh. A failed guide refresh preserves the
last usable snapshot and hides the header clock until a fresh response arrives.
See [ADR 0054](../../../adr/0054-aggregate-epg-preview-and-isolated-browser-preview-pipeline.md).

## Interaction

- Follow a channel or programme link to the dedicated player. A current
  programme and an active channel session are separate states. In the
  aggregate guide, the row announces a live session and the programme
  identifies the current time with `aria-current="time"`.
- During a schedule gap the player finds the next programme from the
  snapshot time, skipping historical items and gaps.
- Focus the grid to move by 15 minutes with Left and Right, three hours
  with Page Up and Page Down, or to either boundary with Home and End.
- Use the slider or zoom buttons from 50% to 200% in ten-point steps.
  Keep the centre time when possible. At either edge the viewport clamps.
- Select Now to return to the current marker. The amount of visible history
  shrinks to fit the available space on narrow screens.

The [stylesheet](../../../../crates/ersatzrs-web/src/admin/pages/channels/guide.module.css)
pins channel labels and the time ruler inside a bounded scroll area. The
channel column adapts to the screen. Programme widths follow elapsed time,
including across midnight. Filler codes, gap labels and original local
start and end times remain available on clipped broadcasts.

The [timeline cases](../../../../tests/e2e/epg-timeline.spec.ts) cover geometry
and refresh. The [player cases](../../../../tests/e2e/channel-watch.spec.ts)
cover media selection, playback and session controls.
