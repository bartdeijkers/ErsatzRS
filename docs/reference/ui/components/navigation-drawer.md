# Navigation drawer

**Status:** Implemented
**Adoption:** Global shell

## Sources

- [`layout/mod.rs`](../../../../crates/ersatzrs-web/src/admin/layout/mod.rs)
- [`layout.module.css`](../../../../crates/ersatzrs-web/src/admin/layout/layout.module.css)
- [`nav.rs`](../../../../crates/ersatzrs-web/src/admin/layout/nav.rs)

## Purpose and responsive contract

The Add-on lists destination also owns its add, list, item and task routes.
The highlight follows the open section even when its Lists group is collapsed.
The Settings destination owns the add-on manager and add-on details.
FFmpeg profiles stays selected on both list URLs and their editors.
Watermarks, graphics, teletext and media sources retain the section
highlight on nested routes.

The drawer contains the primary admin navigation. It is persistent beside the
main region at 1024 CSS pixels and above. A 240 px drawer leaves 784 px
for main content at that breakpoint. Below it, the same navigation opens
over the page. The top-bar control is a native button with `aria-controls` and an
`aria-expanded` state. The drawer retains its navigation landmark and localized
groups at both widths. The first keyboard stop in the shell skips to the main
region. The 56 px desktop bar groups the brand, disclosure, global GET search
and M3U and XMLTV links. Below 768 px the search form occupies a second row.
With JavaScript disabled the navigation appears in normal
document flow and the disclosure button is hidden.

The closed mobile drawer is `inert` and `aria-hidden`, so translated-off-canvas
links cannot receive keyboard or assistive-technology focus. Opening it focuses
the first available navigation control. Selecting a link, moving focus beyond the drawer, or pressing Escape closes
it. Escape and an explicit close restore focus to the disclosure button.
Viewport changes synchronize the desktop and mobile defaults. Session storage
retains user state when available but is not required for the interaction.

The current destination carries `aria-current`. It and its collapsed group
use green text on a tinted surface without a left stripe. Dark mode uses
`#62DF7D` on `#1B3320`. Keyboard focus and forced-colors selection keep
their own outlines. On each document request, Scheduling
and Support read their counts from the application. A zero count hides the
visual badge. Errors take precedence over health warnings. The localized
description retains both counts. If a read fails, a question mark and an
unavailable description distinguish that state from a successful zero.

## Implementation boundary

The shell and navigation are server-rendered Rust/Leptos markup. A small
page-owned vanilla script provides disclosure state, focus management, inert
state, Escape handling, and session persistence before or independently of
island hydration. CSS owns placement, off-canvas movement, focus visibility,
and the reduced-motion variant. This is not a reusable modal dialog and does
not trap focus.

## Evidence and limitations

- `tests/e2e/admin-navigation.spec.ts` exercises both sides of the breakpoints,
  active destinations, stored preferences, storage failures, keyboard and
  pointer navigation, real IPTV responses, no-script search and the badges.
- `tests/e2e/search-see-all.spec.ts` submits the global search on Channels
  and follows an episode result.

- `tests/e2e/addon-metadata-editor.spec.ts` proves keyboard ordering while
  closed, Enter/Space activation, focus inside the open drawer, Escape close,
  focus return, 320/390-pixel reflow, and 200% zoom in Chromium and Firefox.
- The disclosure target is at least 44 by 44 CSS pixels and has a visible focus
  indicator.
- `prefers-reduced-motion: reduce` removes the drawer transition.
- The browser proof covers the shell through the add-on-list workflow. A
  dedicated forced-colors assertion remains future evidence; no forced-colors
  conformance claim is made here.
