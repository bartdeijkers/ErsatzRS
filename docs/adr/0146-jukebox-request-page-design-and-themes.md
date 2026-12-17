# ADR 0146: Design the jukebox request page for viewers and let add-ons theme it

## Status

Accepted in scope on 2026-12-07. The maintainer selected three of five design
proposals (a tidy page in the viewer's language, code entry with a
confirmation step, and request tracking in plain words), declined the "second
screen" proposal, and asked that add-ons can supply other themes while the
built-in design stays the default.

## Implementation

Implemented (2026-12-07).

## Context

Viewers reach `/jukebox/watch/{channel}` from the channel's on-air QR code or
link, nearly always on a phone next to the television. The page was an English
list with a three-digit field. After a request it showed internal names such as
`Request 12 · Pending`, raw reason codes, and timestamps with seconds and a UTC
offset. Errors were plain-text responses without a way back. Music-video titles
repeated the artist and upload labels such as "(Official HD Video)".

The page is deliberately credential-free and runs under a strict content
policy (`default-src 'none'`, inline styles only, no script). That policy is a
safety invariant and stays unchanged.

## Decision

Language selection was amended on 2026-12-10. The host renders the request
page in the language selected under Settings → UI (`pages.language`), with
the same English default as the admin UI. The add-on's title and
prompt remain operator text; when they still equal the Video Jukebox package
defaults, the host shows its own translation instead.

1. **Entry and confirmation.** The page leads with one large numeric field.
   Submitting it is a `GET ?code=NNN` that shows the matching video and a
   confirmation button. Only the confirmation posts the existing
   `generation`, `nonce` and `code` form, so a typing mistake no longer creates
   a request. An unknown or malformed code, a rate limit, a changed edition and
   missing cookies are explained next to the field, with the same HTTP status
   codes as before.
2. **Tracking.** A receipt (`?request=ID`) shows four steps: received,
   approved, in the queue and on TV, with the expected start time (`HH:MM`,
   server local time) when the schedule knows it. Delays, repeat intervals and
   every terminal state have a plain-language explanation and a next step.
   For up to 30 seconds after submission, an approved request awaiting a slot
   reloads every three seconds unless a retry or cooldown applies. Other live
   receipts use a 15-second `meta` refresh. Reloads stop at completion. The page
   lists the same browser's requests from the last 12 hours, using the existing
   per-path session cookie.
3. **Readable titles.** The page hides a leading repeat of the artist and
   bracketed or trailing upload labels. Library metadata is unchanged; a title
   that would become empty or label-only is shown as stored.

The built-in design uses neutral colours, the ErsatzRS green accent, system
fonts and follows the phone's light or dark preference. It adds no badges,
animation or decoration that does not report a state.

### Themes

An add-on package (manifest schema 8) may declare request-page themes:

```toml
[jukebox_request_themes.night]
name = "Night"
stylesheet = ''':root { --jb-accent: #b45309; }'''
```

A key is a lowercase identifier (`[a-z][a-z0-9-]{0,39}`); a package declares at
most 16 themes of at most 32 KiB each. The stylesheet must not contain `<`,
backslash escapes, `@import`, `url(`, `image-set(` or `expression(`. The
content policy already blocks every load; validation makes a theme fail at
installation instead of producing a silently broken page.

The channel's jukebox settings select a theme from enabled installations, or
the built-in design (the default). The host appends the selected stylesheet
after its own. A theme restyles the documented `jb-*` classes and the
`--jb-*` custom properties (`--jb-bg`, `--jb-surface`, `--jb-text`,
`--jb-muted`, `--jb-line`, `--jb-accent`, `--jb-on-accent`, `--jb-link`,
`--jb-error`, `--jb-radius`, `--jb-font`, `--jb-code-font`). Step state is
exposed as `data-step` (`done`, `current`, `stopped`, `todo`) and request
state as `data-state` on `.jb-status`. If the selected add-on is disabled,
removed, or no longer declares a valid theme, the page falls back to the
built-in design.

A theme cannot add script, markup, images, fonts or text, and cannot change
the form contract, cookies or content policy.

## Consequences

- No new public data is exposed; the "second screen" view of the playing
  video and queue remains out of scope.
- The confirmation step adds one page load before a request. Automated
  clients that post the existing form fields are unaffected.
- The receipt rounds the remaining repeat interval up to whole minutes.
  Only a reserved slot supplies an estimated broadcast time.
- The `jb-*` class names and `--jb-*` properties become a compatibility
  contract for theme packages. Renaming one needs a new manifest schema or a
  documented migration.

## Alternatives Considered

- Ship the new design as an add-on theme: rejected by the maintainer; viewers
  need a good experience without installing anything.
- Let add-ons render the whole page or supply templates: a template could
  change the form contract and leak data, and would need a second sanitizer.
  A stylesheet under the unchanged content policy is the smallest extension.
- Show the playing video and the queue ("second screen"): declined for now;
  it would publish queue data on an unauthenticated page.
- Client-side script for live status: needs a content-policy change; a
  bounded `meta` refresh gives the same result without script.

## References

- [ADR 0141](0141-video-jukebox-request-contract.md)
- [ADR 0142](0142-jukebox-collection-editions.md)
- [ADR 0145](0145-jukebox-on-air-requests.md)
- [ADR 0012](0012-admin-ui-nl-localization.md)
