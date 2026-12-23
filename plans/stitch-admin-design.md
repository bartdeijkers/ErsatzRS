# Apply the revised Stitch design to ErsatzRS administration

**Channels, shared navigation, Home and asset lists.** Steps 1 and 2 start from
`2fe400f42` (1.6.0). Step 3 builds on the Channels pilot. See the
[Channels record](../docs/progress/parity/channels-admin-ui.toml) and the
[Home hydration record](../docs/progress/hydration.toml) for evidence.
Step 4 includes Watermarks at the maintainer's request, using the same
list patterns as the three revised Stitch references. Step 5 covers local
libraries, Jellyfin, scan management and the updated shared navigation rule.
Step 6 covers add-on lists, the workspace and add-on settings.
Step 7 covers the shared programme guide and dedicated channel player.
Phase 11 is complete. The current CI milestone,
accepted behavior, release evidence and deferrals remain unchanged.

An operator should be able to find a channel, identify what is airing, open
the right preview and edit that channel on a phone or desktop. The same
operator must still be able to import a package, configure a library and
recover a failed publication. A successful redesign preserves the result of
each task, including unavailable actions, saved state and failure recovery.

## What controls the implementation

Use the 2026-12-21 revision of *ErsatzRS Design Consistency Overhaul*, its
twelve product views and the **Stylebook & Typography v2** screen with the
embedded `DESIGN.md`. The separate Stitch design system still contains older
instructions that remove global search and the health badge. Keep both
features. Record the reviewed reference revision with each comparison. Keep
private exports, sample libraries and credentials out of Git.

For behavior, start with the live [admin routes](../crates/ersatzrs-web/src/admin/routes.rs),
[navigation](../crates/ersatzrs-web/src/admin/layout/nav.rs), page handlers,
ADRs and tests. Consult the [visual contract](../docs/reference/ui/visual-language.md),
[components](../docs/reference/ui/components/README.md) and
[locked references](../docs/reference/ui/design-artifacts/README.md).
Preserve the accepted add-on workspace, Sources, jukebox and channel teletext
flows. Resolve a conflicting design requirement with the maintainer before
changing that behavior. Keep the existing design locks and assertions intact.

Limit direct redesign to the twelve reference views, Watermarks and the shared elements they
use. All other routes remain regression targets, including editors, search,
collections, scheduling, support and the browser player. Keep API paths,
request and response shapes, authorization, form fields, persistence, runtime
health checks, scans, scheduling, stream selection and output unchanged.
Do not introduce a new UI framework, a second router, a design-time CDN,
a new database setting or a permanent parallel UI.

## Implementation sequence

Each numbered section is a reviewable change. Finish its checks before moving
on. Tests named below are starting points under [tests/e2e](../tests/e2e/).
Add a focused case wherever an existing test only opens the page. Paths to UI
modules are relative to [admin](../crates/ersatzrs-web/src/admin/).

### 1. Establish the baseline with Channels

Start with `/channels`. Map every visible action to its route or handler,
visibility rule, side effect and return state. Repeat that mapping for each
subsequent view immediately before changing it. Compare the router with
[route coverage](../docs/progress/routes.toml) and
[hydration evidence](../docs/progress/hydration.toml), including nested routes,
query parameters, fragments and direct links. Use the existing progress
records for approved work and evidence. Avoid a second route registry.

Use a disposable local database and synthetic fixtures. Include enabled,
disabled, hidden-from-guide, idle and playing channels, long names, a logo,
multiple audio and subtitle tracks, a channel package and enough rows for a
partial last page. Capture baseline task results, requests, focus, URLs and
screenshots against the same data used after the change. Identify pre-existing
failures separately. Reuse valid evidence for unchanged behavior.

**Exit** — Each Channels action has a baseline expectation and a named test
or reproducible browser check. Missing buttons in the mockup are accounted for.

### 2. Deliver a working Channels pilot

Scope new styles to the pilot first. Reuse the semantic properties in
`style/globals.module.css`, Stylance modules and the current icon set. Map
dark canvas, panels and raised controls to `#131313`, `#1C1B1B` and `#2A2A2A`.
Use `#62DF7D` with `#003914` for primary actions, amber with text for warnings
and coral with a clear icon or label for destructive actions. Define the same
roles for the light theme. Distinguish subtle separators from input boundaries.
Use 24 px content padding, 16 px on narrow screens and 6/8 px control/panel
radii. Check DM Sans, Hanken Grotesk and DM Mono for licensing, local packaging,
glyph coverage and fallback metrics before replacing bundled Roboto. Keep
working local fallbacks for unsupported scripts and offline installations.

In `pages/channels/list.rs`, retain `ChannelsListPage` initial rows/count and
`ChannelsListIsland` updates via `list_channel_rows` and `count_channels`.
Style `PageHeader`, `PageAction`, `PagedTable`, `RowActions`, `Modal` and
`DeleteDialog` through existing variants. Use `/dev/components` to check the
same controls in isolation. Keep Add as the primary action, with numbering,
package import and package management reachable in the same header.

Preserve logos, language, mode, profile, disabled filter, sorting and page
size. Keep preview, stop session, edit, jukebox, teletext, troubleshooting
and delete in their existing slots, with their current eligibility checks.
Include the row name in accessible labels. Keep deletion last, name its
target, focus Cancel and restore focus after dismissal. Reuse the existing
container-based card layout and 44 px touch actions. Keep a single set of
controls and one form submission per action across width changes.

**Exit** — Run `admin-row-actions`, `channels-edit-numbers`, `channel-packages`,
`channel-package-programming` and relevant `channel-watch` cases. Exercise
upload, review, manage and report links including `#channel-package`. Check
that a delayed preview cannot reopen a closed modal or show the previous
channel. Cancel must make zero destructive requests. Confirm once on a
disposable row and verify the resulting list after reload.

### 3. Extend the shared shell and Home

Promote only proven shared roles. In `layout/`, retain the skip link, brand,
native drawer button, localized groups, active route, saved drawer state,
theme and language behavior, runtime notifications and Next version. Target
a 56 px desktop bar and 240 px drawer where space permits. Test both sides of
the existing 768 px transition and the design's 1024 px transition. Choose
the collapse point from available space. Keep one navigation tree and a
usable no-script layout. Keep global GET `/search?query=…`, M3U and XMLTV
links separate from list filters. Show actual health and playout warnings,
including their zero and error states. Never hard-code the prototype count.
The revised Stitch sidebar rule applies across all steps. Use the active
green text and tinted background without a bright left edge. Keep focus
outlines independent of selection.

For `/`, keep `HomePage`, release notes and the SSR setup forms in
`pages/home/`. Hydrate only the existing `SetupDialog` boundary. Preserve
partially entered values, pause/resume, provider setup and return links.

**Exit** — From Channels reach Jellyfin and Settings by pointer and keyboard,
close the drawer with Escape and verify focus return. Search and open a
result, verify both IPTV destinations, and resume setup with scripts disabled.
Run `next-version`, `search-see-all`, `support-pages`, `health-refresh`,
`server-setup`, `settings-i18n` and `admin-route-contract`. Check untouched
editor, media, scheduling and support pages before widening global styles.

### 4. Apply the list patterns to profiles, watermarks, graphics and teletext

| View and owner | Behavior and exit check |
|---|---|
| `/ffmpeg` and `/ffmpeg/profiles` · `pages/ffmpeg_profiles/list.rs` | Preserve both URLs, SSR page and list island, codec/resolution details, page-size preference and all existing edit and deletion safeguards. Exercise `ffmpeg-profiles` and `admin-row-actions`, including fallback forms. |
| `/watermarks` · `pages/watermarks/list.rs` | Preserve artwork and channel-logo sources, mode, location, paging, add, edit, copy and deletion. Check `admin-asset-lists` and `watermark-preview`. |
| `/graphics-elements` · `pages/graphics_elements/list.rs` | Keep blocking `list_graphics_element_rows`, loading, error, empty, renderer, stream-restart guidance and editor links. Verify with `graphics-elements` and `graphics-authoring`. |
| `/teletext-elements` · `pages/teletext_elements/list.rs` | Keep server-loaded rows, thumbnails, subpages, field and channel usage, upload, theme form, save/delete feedback and editor links. Exercise `teletext-guide-authoring-flow`, `teletext-authoring-flow` and the existing deletion flow. Preserve base validation and experimental enhanced safeguards. |

Graphics and teletext currently render complete lists with edit links. Do
not add direct deletion or hide rows to imitate the examples. If matching
the illustrated pager, reuse native GET paging over the existing results,
default to the complete list, retain feedback parameters and offer All.
Use real totals and supported sizes. For any paged view, test 0, 1, exactly
one page, one extra row and deletion of the last row on a later page. Check
filter resets and retained preferences. With 14 results at 10 per page,
page two must show 11–14 with Next disabled.

### 5. Preserve source configuration and scan controls

Apply the list and empty-state patterns to `/media/sources/local`,
`/media/sources/jellyfin` and `/media/libraries`. Keep the initial page size
and queries in `LocalLibrariesIsland`, server-supplied rows in
`JellyfinSourcesIsland`, and the initial `load_libraries_page` snapshot and
polling in `LibrariesIsland`. Keep provider connection, path mapping,
library selection, scan-all and individual commands, progress, lock state,
warnings, retry and deletion consequences visible. Preserve alternate audio
and subtitle metadata and provider-specific options. Never expose a secret
in placeholders, screenshots or request logs.

The original Libraries view only queued individual requests. Scan all
uses the same ordinary command once per unlocked library. Keep deep scans
and external collection updates separate, and report partial failures.
Preserve the complete scan list, including rows with active progress.

**Exit** — Check first connection, configured and unavailable Jellyfin with
controlled fixtures. Edit a path, start a scan, observe the lock, recover
from a failed refresh and confirm no duplicate command or lost edits.
Run `local-library-paths`, `local-library-scan-lifecycle` and
`local-library-deletion`. Check shared styles against Emby and Plex.

### 6. Preserve add-on workflows across three views

- `/media/addon-lists` — retain `AddonMediaListsIsland`, warning filters,
  preparation feedback, synchronization, counts, list actions and paging.
- `/media/addon-lists/:id` — use `AddonListWorkspacePage` and real item,
  settings, playback and activity routes. Keep native form ownership,
  selection, dirty values, revision conflicts, replacement, bulk operations,
  metadata, permissions, subtitle and audio choices, preparation, publication
  and recovery. The named Stitch list represents any selected list.
- `/settings/addons` — keep `SettingsPageLayout`, all eight route links,
  active detail state, `AddonsSettingsIsland`, official Sources, ZIP install,
  permissions, configuration and saved timing limits. Do not turn a reviewed
  change into an immediate switch. Label local search and status persistently.

The 2026-12-21 reference places the list title above the four task links.
Keep the editable title and readiness together. Preserve selection, inline
numbering, draft-aware title buttons, the item command menu and the pager
above the rows as required by the [workspace decision](../docs/adr/0091-lock-addon-list-task-design.md).
Use the existing source comparison command for Sync now. Keep the actual
row actions and recovery flows, including staged replacement and exclusion.
The installed table shows source trust and real health information. Keep
the four manager views and reviewed changes through the detail route.
The warning filter applies before pagination and never exposes provider
error details. The existing list endpoint retains its request and response.

**Exit** — Follow an item from a filtered list through editing, validation
failure, retry and publication. Reopen the result and verify the selected
items and persisted revision. Check Back, reload, stale responses, no-JS
forms and failed saves. Run `addon-list-workspace`, `addon-list-workspace-visual`,
`addon-list-selection`, `addon-list-publication-island`, `addon-sources-layout`,
`addons` and `settings-i18n`. Review differences against the locked designs
before accepting any changed visual expectations.

### 7. Restyle the shared guide and verify playback

Use the 2026-12-21 EPG preview as the reference for the shared timeline.
`EpgPreviewPage` hosts `EpgPreviewIsland` at `/epg`. A channel name or
programme opens `ChannelWatchPage` at `/channels/:id/watch`, where
`ChannelWatchIsland` reads `get_channel_watch_data`. Both islands own the
30-second refresh and pass their snapshots to the same `EpgGuideGrid`.
Keep the JavaScript notice and server-rendered channel identity. The
channel view keeps its back, edit and troubleshooting links, shared
`ChannelPreviewPlayer`, current and next programmes and the confirmation
before `stop_channel_session`. Stopping preview stays local to the player.
Test the grid in both routes and compare modal and dedicated playback.

Keep [ADR 0054](../docs/adr/0054-aggregate-epg-preview-and-isolated-browser-preview-pipeline.md).
`EpgPreviewIsland` fetches `get_epg_preview_data` and refreshes every 30 seconds.
Reuse `EpgGuideGrid` in `pages/channels/guide.rs` for `/epg` and
`/channels/:id/watch`. Preserve the two-hour history and 24 hours ahead,
sticky labels and ruler, keyboard navigation, 50–200% zoom, viewport center,
scroll position, local times, active sessions, filler and gaps. Keep the
JavaScript-required notice. The four-hour mockup is a visual sample.

**Exit** — Use a deterministic midnight fixture. A 23:21–00:06 programme
must occupy half the width of 00:52–02:22, with a 46-minute gap. At 00:30
the marker lies inside the gap. Verify across zoom levels, clipped items,
timezone changes, refresh and error recovery. Extend existing geometry tests
and `channel-watch` browser coverage. Confirm preview and full player retain
track choices, playback controls and session isolation. Run
`cargo xtask smoke` and `scripts/e2e/tsduck-playback-gate.sh gate` for this
playback-sensitive checkpoint with disposable fixtures.

## Verification and rollback

For each change, compare the affected tasks with step 1 on the same fixtures.
Check 320, 390, 640, 768, 1024, 1280 and 1440 CSS pixels as relevant, both
themes, 200% zoom, long translations, keyboard, touch and reduced motion.
Check focus order, accessible names, error announcements and non-color status.
Target 4.5:1 normal text and 3:1 essential boundaries and focus indicators.
Allow bounded timeline scrolling. Reject horizontal page overflow, clipped
actions, duplicate controls or a stale response replacing user input.
Use `TextKey` and every supported culture under `admin/languages/`.

Keep stable island DOM, mounted dialogs, existing SSR data and GET/POST
fallbacks. Verify first paint, delayed hydration, post-hydration actions and
no-JS tasks against [TEST.md](../TEST.md). Preserve marker assertions and
check for console, page and server-function errors. Use a matched SSR/WASM
build via `./run.sh serve` and verify rebuilt styles. Start with
`cargo xtask affected-checks`, focused `./run.sh test -p ersatzrs-web <filter>`,
relevant browser specs, hydration lint and strict web Clippy.

For shared changes run the affected cross-route browser suite and
`scripts/e2e/hydration-smoke.sh`. Before claiming admin parity, run
`cargo xtask parity-check web`. Retain the repository's full closeout and
release gates, including bundle verification, at their prescribed boundaries.
Record behavior, evidence, remaining gaps and reviewed visual differences in
the existing progress records. Update the component catalog, adoption evidence,
translations and changelog with implementation. A passing screenshot alone
cannot establish functional preservation.

Keep each change independently reversible. If a task regresses, stop expanding
that style, restore the previous component or scoped CSS and rerun the failing
case and its shared consumers. Roll back the matching server and WASM bundle
together. No data migration or reset should be needed.
