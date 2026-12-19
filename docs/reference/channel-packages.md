# Channel package v1

The standalone validator checks a ZIP and its programming offline. It
does not create channels, contact providers or test media playback.
The [Channels import](../how-to/import-channel-package.md) starts programming
after confirmation. The channel stays disabled while programming is pending.

## Files and limits

Use a flat ZIP containing only regular, non-executable files. Each asset
appears once, even if several graphics refer to it. Do not include an
enclosing folder, directory entries, links, scripts or extra files.

| Input | Limit |
|---|---|
| ZIP | 16 MiB compressed, 24 MiB expanded, 11 entries |
| `channel.json` | 64 KiB, one UTF-8 JSON object |
| Each PNG | 4 MiB stored as image data, 4096 pixels per side, 32 MiB decoded, static |
| Feed | 8 MiB including line endings, 1–10,000 records |
| Record | 8192 bytes excluding the LF or CRLF line ending |

## Manifest

The [sample package files](../../tests/fixtures/channel-package/) use the
logo as a station graphic. Their URLs are illustrative.

```json
{
  "version": 1,
  "id": "demo.news",
  "name": "News",
  "logo": "logo.png",
  "graphics": [
    {
      "id": "station",
      "image": "logo.png",
      "position": "top-right",
      "width_percent": 12,
      "opacity_percent": 80
    }
  ],
  "feed": {"file": "feed.ndjson"}
}
```

Only `graphics` is optional. Supply at most eight graphics, each with a
unique ID. The four positions are `top-left`, `top-right`, `bottom-left`
and `bottom-right`. Both percentages are integers from 1 through 100.
Use a display name of 1–50 characters, matching the channel editor.

For a remote feed, replace the entire `feed` value with an object such as
`{"url":"https://media.example.org/feed.ndjson"}` and omit `feed.ndjson`
from the ZIP. A package cannot declare or contain both sources.
On confirmation the server accepts only a complete HTTP 200 response
over HTTPS. It checks all destination addresses before connecting, with
a 10-second connection limit and 30 seconds total including DNS. It
does not follow redirects or use a proxy.

## Feed

Use one UTF-8 JSON object per line, in programme order. Do not include
a heading, comments or empty lines. The final line ending is optional.

```json
{"id":"morning","url":"https://media.example.org/1","title":"Morning news"}
{"id":"evening","url":"https://media.example.org/2"}
```

Each item requires a stable ID unique within this feed and an HTTP or
HTTPS source URL. The optional title allows 1–512 characters. Keep the
item ID stable when changing the title or source. Provider IDs are
independent of these IDs.

Automatic scheduling requires an enabled provider with managed storage,
permission for the source host, enumeration and playback capabilities.
Each URL must resolve to one available, finite stream with a positive
duration. Missing, ambiguous or unsupported sources get individual
diagnostics. For a provider supporting `remote-stream.item.v2`, the
server requests additional metadata using the provider's ID. A supplied
title takes precedence. Repeated references to one stream keep their
positions in the schedule and share the first occurrence's media metadata.

## Shared field rules

- IDs use 1–128 lowercase ASCII letters, digits, hyphens, underscores or
  dots. Start and end with a letter or digit. Consecutive dots are invalid.
- PNG names follow the ID rules for the stem and end in `.png`. The full
  filename must fit in 128 bytes. Avoid Windows device names such as
  `con.png` or `com1.png`.
- Names and titles cannot have leading or trailing whitespace, control
  characters or bidirectional overrides.
- URL length is at most 2048 bytes before and after normalization.
  Supply a public hostname or address without embedded credentials.
  Local names and private IP literals are rejected. Offline validation
  does not check DNS, network reachability or provider permissions.
- Unknown fields, duplicate keys and null values are invalid.

## Programming revisions

Keep the package ID unchanged when distributing an update. Assign the
same item ID to a returning programme, even when its position changes.
The host retains inactive slots and their local track choices. Multiple
item IDs may share one provider media item. Provider identity is scoped to
the add-on and package library. A title or URL alone never identifies an
existing media item.

The first playable occurrence supplies the shared provider metadata.
A changed provider record goes through a managed list publication and
scan with the original media identity. An unresolved local draft blocks
automatic publication. Changes to the programme order alone do not
republish identical provider records. A local playlist reorder that
conflicts with the saved row identities blocks automatic reconciliation.

An accepted snapshot may omit an old item without deleting its media.
An interrupted download, empty playable set or newly unresolved previously
playable item cannot replace the last working lineup. New unsupported
items can be reported separately when no working slot would be lost.
The package and playlist change together with a durable Classic refresh
request. Timeline publication is separate and keeps the previous window
if rebuilding fails.

Daily refresh applies only to HTTPS, starts disabled and uses a 24-hour
interval. A restart admits a single overdue run without replaying missed
intervals. A manual refresh uses the existing ZIP. A confirmed replacement
changes the programming source and clears the schedule on success.

## Programme report

The report covers the most recent attempt. Counts apply to the whole
feed. Each page contains at most 25 entries in feed order and retains
the original programme numbers when filtered. Only an explicit provider
answer can classify an entry as unavailable. Unknown availability cannot
enable playback. Provider diagnostics use local messages and do not show
the submitted URLs or raw add-on output.

An individual retry uses the saved source at the reviewed channel,
revision and position. It never accepts a new URL from the form. It can
retry a resolution failure in a published snapshot or a verified bundled
import that has no playable lineup. A stale form, a discarded replacement
or an incomplete publication cannot authorize this operation.
After a rejected replacement of a published bundled feed with gaps,
the separate current-programming report uses retained checkpoints.
The server verifies the complete programme list against the accepted
archive before retrying a position.

## Command

Build from the repository root with
`cargo build -p ersatzrs-infra --bin ersatzrs-channel-validator`.
The executable is in the configured Cargo target directory under `debug`.

```text
ersatzrs-channel-validator PACKAGE.zip [--feed COPY.ndjson]
```

For example, with Python and the built validator on the executable path,
run these commands inside the sample directory.

```bash
python3 -m zipfile -c demo.zip channel.json logo.png feed.ndjson
ersatzrs-channel-validator demo.zip
```

On success the command returns zero and prints the package ID, the SHA-256
digest of the original ZIP, the number of images and the feed result.
For HTTPS packages the output explicitly identifies unchecked content.
`--feed` validates a local copy of that feed without downloading it. The
ZIP digest does not cover that separate copy. Supplying `--feed` for a
bundled package is an error. On invalid input the command returns nonzero
and prints a diagnostic on standard error.
