# Video-jukebox API v1

The management listener serves both the operator and adapter endpoints.
Use a protected connection. Operator requests carry the machine API key in
`X-Ers-Api-Key`. An adapter sends its assigned bearer in the `Authorization`
header as `Bearer <token>`. Requests and responses use JSON except for the
event stream. Keep each credential in the process that owns it.

## Jukebox collections

Install and enable the Video Jukebox package in Add-ons. Its executable uses
Node.js. Under **Collections → Jukebox collections**, choose a music-video
collection, select the add-on and publish. Review the codes before linking a
channel. Each retained clip keeps its code from `001` to `999` across
publications. All channels using the edition show the same codes. A collection
may contain up to 999 eligible videos. Edit its ordinary collection membership
and publish again to update the repertoire.

To build a repertoire from artists, create the collection on this page or
choose **Prepare as jukebox collection** for an existing collection. Add artists
from the media browser. Their current music videos become individual members.
Remove clips individually or add the artist again after a library scan.
Existing members keep their playback settings. Publish when the repertoire
is ready to appear on air.

Attach the published edition to a channel and choose manual or automatic
approval. Share the viewer link using the reachable streaming listener address
and `/jukebox/watch/{channel}`. The page uses the language selected under Settings → UI.
Viewers enter an on-air code, confirm the matching video, and then follow the
request in the same browser: received, approved, in the queue and on TV, with
the local start time once the channel reserves the clip. The page reloads
itself while a request is on its way and lists that browser's requests from
the last 12 hours. Clients that post `generation`, `nonce` and `code` directly
keep working; `GET ?code=NNN` shows the confirmation step. Choose a
**Request page theme** in the channel's jukebox settings to use a stylesheet
from an installed add-on ([ADR 0146](../adr/0146-jukebox-request-page-design-and-themes.md));
the built-in design is the default. An approved request takes the
first eligible clip change after the current clip and any protected output.
Each channel has its own moderation queue.
An open form from an earlier edition must be refreshed before submission.

### Edit codes and reserve number ranges

Select one video to change its code, or select several videos in display order
and give them a starting number. Starting three clips at `200` assigns `200`,
`201` and `202`. A named island such as *Soul 200–249* reserves its empty
positions for the editor. To exchange two occupied positions, select a single
video and explicitly choose to swap codes. Automatic numbering uses free positions outside
islands. Moving a selection updates the whole batch together. An occupied
destination, an outdated edition, or a batch crossing a reserved boundary
keeps the existing assignments. Removing a reservation preserves the videos'
current codes.

### Program different collections throughout the day

Publish each repertoire, then open the Block editor and choose an entry under
**Jukebox collections** as its collection source. Schedule those blocks for
the desired times. The editor stores the ordinary collection identity. Existing
blocks that reference the same collection can therefore use its edition as
soon as the channel is linked. Use a guide-visible music-video block item and a video
profile that encodes the ticker. The channel's public URL stays the same.
During Block playout it resolves the collection of the current materialized
item. Accepted viewer requests retain the collection selected at submission
and can take a fitting slot in that repertoire. The configured channel
collection remains the default before the first block is materialized and
for external adapters using the v1 catalogue endpoint.

The public XMLTV guide and the admin guide use the block name and scheduled
start and finish when all guide-visible content comes from jukebox collections.
Name each daypart in the Block editor. Requests can change the clip order
within that listing. Current-song graphics still use the playing video.

For ordinary or mixed Block schedules, open the channel editor, select
**Show block names instead of individual clips in XMLTV** and save. This
changes the public guide for that channel only. A mirror has its own setting.
Clear the option to restore the usual listings. Jukebox-only blocks keep
their existing grouping either way.

Different viewers can vote for the same clip. Each has a receipt. The first
eligible approval reserves one slot. When the channel completes that airing,
each outstanding vote for the clip shows **Played**.

### Choose the on-air graphics

Install the **Video jukebox** package with graphics starters (0.3.0 or later).
Open **Graphics elements** to edit its ticker, rotating card, catalogue pages,
request alert and QR code. On the channel's **Jukebox** page, select a catalogue
element and a request alert. Multiple channels can use the same elements.
Duplicate an element when one channel needs its own edition. A package update
replaces a supplied graphic whose source is unchanged since the package last
supplied it (line endings and trailing blank lines do not count as changes),
so new channels and channels using the defaults get the updated design.
Edited graphics keep their source, renamed graphics keep their name, and a
channel's explicit selections stay as they are.

Video jukebox 0.3.3 also supplies editable song credits and a pair of corner
graphics. Attach **Jukebox song title** to the channel decoration and disable
generated music-video credits on that channel. For an alternating corner,
attach **Jukebox alternating station logo** and **Jukebox alternating request
QR** once and turn off the permanent watermark.
Choose a transparent station image in the logo element or supply
`JukeboxLogoPath` on its attachment. Both elements use the broadcast clock.
The two Image elements alternate every 15 seconds. Edit their visibility
expressions to change the interval. The QR image source is
`qr:{{ JukeboxRequestUrl }}`. Size and placement use the normal Image controls.

**Public request site (base URL)** defaults to the public viewer listener's
address and port. With a wildcard listener, ErsatzRS uses the LAN address
selected by the operating system. Enter a different base URL in the add-on
settings for an external domain or reverse-proxy path prefix. Clearing this
override restores the instance default. For a permanent QR, attach
**Jukebox request QR** (or your own `qr:{{ JukeboxRequestUrl }}` Image element)
to the channel's decoration in **Graphics elements**; its visibility, size and
position are ordinary element settings. The former **Show request QR code**
checkbox is gone. On upgrade, a channel that used it gets the package QR on its
own decoration (a new merging decoration when it had none), unless the
decoration already shows a QR. A channel whose decoration is shared with other
playouts or hides graphics keeps the old option until you turn it off on its
**Jukebox** page. Every QR receives the channel-specific URL under that prefix
at `jukebox/watch/{channel_id}`. No
artwork is drawn when the URL is missing. Legacy subtitle designs can use both `{{ JukeboxQrLight }}`
and `{{ JukeboxQrDark }}` vector paths from the supplied element when
embedding the QR code in a custom ASS design. Move or scale the two layers
together, retaining the four-module border. A graphics assignment can supply
its own base address in the `JukeboxPublicBaseUrl` template variable. The
host appends the current channel's viewer path to that address as well.

The catalogue source receives the active edition's public codes, artists and
titles. The ticker's `JukeboxLabel` and `JukeboxMove` lines format each entry,
while `JukeboxGap` and `JukeboxSpeed` control separation and travel in
script pixels and pixels per second. The card and page elements use
`JukeboxPages` for row count, seconds per page and row spacing.
`JukeboxPage` and `JukeboxRow` are editable ASS event templates. Pagination
continues until every entry has appeared. Keep `{{ JukeboxCrawl }}` where
the generated events belong in the ASS source.

To shorten song titles in the crawl, add one or more `JukeboxTitleReplace`
lines to the ticker element. Each line holds a regular expression (Rust
`regex` syntax) and an optional replacement, applied in order to the song
title before it is formatted and measured:

```text
; JukeboxTitleReplace: {"pattern":"\\s*\\(Official Video\\)\\s*\\[4K\\]$"}
; JukeboxTitleReplace: {"pattern":"(?i)\\bfeat\\.","replacement":"ft."}
```

The first rule shows "Night Drive (Official Video) [4K]" as "Night Drive"
and leaves "4K Love" unchanged. The replacement can use `$1` for capture
groups. Rules change only the ticker text: artists, codes and the published
catalogue keep their values. Up to 32 rules are allowed; an invalid pattern
is rejected when the element is saved.

To insert your own messages between song titles, add one `JukeboxMessages`
line with the messages and exactly one interval: `every_seconds` (1–86400),
`every_minutes` (1–1440) or `every_items` (song entries, 1–999):

```text
; JukeboxMessages: {"messages":["Request a video: scan the QR code •","Text 1234 •"],"every_minutes":1}
```

Messages appear in turn, always at a boundary between two titles, and use the
crawl's style and speed. A time interval is spread evenly over the catalogue
cycle, so `"every_seconds":60` and `"every_minutes":1` give the same cadence;
a catalogue shorter than the interval repeats before the next message. With
`every_items`, a short catalogue repeats until every Nth entry is followed by
a message across the loop point as well. Messages are literal text, so add
your own separator such as `•`. Add `"enabled":false` or remove the line to
return to the ordinary crawl.

A `JukeboxRequest` line in the alert element configures message text
(`{{ Code }}`, `{{ Artist }}`, `{{ Title }}`), font family, colour, type size
as a percentage of the picture height, horizontal and vertical position, and
whether to replace or overlay the catalogue. The package starts with an
eight-second acknowledgement. Set `duration_ms` from 1000 to 30000. Approval
captures the duration and public metadata for that notice. HLS viewers see it
at their normal playback delay.

To show a sequence, add a `stages` array to the request directive. Each
stage has a `duration_ms` of at least 250 ms and a `text` template. The
durations must add up to the directive's total `duration_ms`. With
`replace` enabled, an empty stage hides the crawl and leaves the picture
visible. A stream opened during an announcement joins the current stage.

To show the current artist and title above the ticker, enable **Generate
Subtitles** under the channel's **Music Video Credits Mode**. The built-in
`_default.ass` template shows the card near the start of each clip.

### Set repeat intervals for rotation and requests

In **Settings → Add-ons → Video jukebox**, set **Same video (minutes)** and
**Same artist (minutes)**. Their initial values are 60 and 15. In **Collections
→ Jukebox collections**, open a published repertoire to override either value.
Select the repeat interval next to a clip’s code to override it. Each field shows the effective
number of minutes and where it comes from. A clip keeps its override when its
code changes.

Leave a collection or item override empty to inherit. Enter `0` to turn off
that interval. Use whole minutes from 0 to 2,147,483,647. Saving applies to the
next scheduling decision. Ordinary rotation prefers a fitting clip whose video
and artist intervals have elapsed. If every choice is cooling down, the channel
continues with its ordinary playback order. A shared collection uses
the same policy on all its channels. Each channel tracks its own starts.

A viewer can submit a request while the clip is cooling down. The request keeps
its place until both intervals allow it to take a fitting slot. For example, a
clip with a 5-minute override and a 20-minute artist interval can repeat after
20 minutes if no other video by that artist starts in between. A change of
daypart selects the new collection's intervals and keeps the channel's history.
On upgrade, confirmed requests and starts still on the timeline count toward
the intervals. Earlier ordinary plays already removed from the timeline have
no recoverable start record.

### Include selection codes on teletext

Install and enable **Jukebox teletext** from ErsatzRS-addons. Open the channel’s
**Teletext → Sources** tab, enable **Jukebox teletext** and select its profile.
On **Pages**, select the jukebox entry to preview it, save the edition and
enable teletext output for the channel. The jukebox can be the only source.
To include the TV guide, enable its source on the same channel.

The jukebox pages show the output channel’s current collection, even when its
guide lists other channels. Each page lists up to 20 codes with artists and
titles. The default range starts at 300 and a full collection ends at 349.
Choose a free range in the profile and keep the guide-refresh service active
to update the pages when the schedule changes. Channels with teletext turned
off can still accept requests through the viewer.

### Producer contract

At publication the host invokes `jukebox.viewer.v1`, operation `viewer`, with one
JSON document on stdin. It contains `collection_id`, `catalog` (the catalogue
record format below) and `previous` (the previous code and media item ID pairs), plus `islands` containing each reserved name and inclusive numeric first and last codes.
The package returns `title` (1–80 characters), `prompt` (1–160 characters)
and `entries`, each an object with a three-digit `code` string and integer
`media_item_id`. Each eligible video must occur exactly once. Titles and artists
come from the library. Input is bounded to 4 MiB, output to 128 KiB and
execution to ten seconds.

A viewer producer may declare the integer settings `VIDEO_COOLDOWN_MINUTES`
and `ARTIST_COOLDOWN_MINUTES`. The host reads their values when scheduling.
Saving either setting keeps the installed viewer enabled. Older packages and
adapter-only channels can use the built-in intervals.

## Channel setup

Use a Block playout with the same regular music-video collection bound to its
rotation and catalogue. Enable programme-guide entries for its rotation items.
ErsatzRS can confirm completion on native direct MPEG-TS, native HLS and
Next HLS. For Next, select a worker with jukebox playback observations before
enabling the channel. The request reaches `Played` when the public stream
delivers the linked clip through completion. A failed or incomplete delivery
remains visible in the operator metrics.

Enabling a Next channel requires version 1 jukebox playback observations.
The managed `0.2.12-c020b7ee-ersatzrs.1` worker lacks this capability.
The [candidate recipe](../../scripts/release/next-patches/jukebox/manifest-jukebox.json)
adds it to the same Next revision as `0.2.12-c020b7ee-ersatzrs.2` for testing.
This does not change automatic installation or the bundled worker.

For an isolated test, set `ETV_NEXT_FOLDER` to the extracted candidate
directory containing `ersatztv-channel` (`ersatztv-channel.exe` on Windows)
before starting ErsatzRS. The worker's `describe` output must advertise
`contract.output_files.jukebox_observations_v1` as
`jukebox-v1/observations.json`. An unavailable or incompatible worker returns
HTTP 409 with `next_jukebox_worker_required` on the operator collection request.

## Operator endpoints

Prefix each path with `/api/jukebox/v1`.

| Method and path | Effect |
|---|---|
| `GET /metrics` | Read queue depth, oldest waiting age in seconds, transition counts, configuration faults, stalled claims, unavailable videos and failed handoffs over the past day. |
| `PUT /channels/{channel}/collection` | Select the regular music-video collection with `{"collection_id": 1}`. |
| `DELETE /channels/{channel}/collection` | Disable the channel catalogue. |
| `POST /sources/{source}` | Issue or rotate the source credential. Copy the returned `bearer` into the adapter's secret store. Rotation preserves grants. |
| `DELETE /sources/{source}` | Revoke the credential and remove its grants. |
| `PUT /sources/{source}/channels/{channel}` | Grant read access and set `can_submit`, `can_cancel`, and `automatic_approval`. Omitted flags default to false. |
| `DELETE /sources/{source}/channels/{channel}` | Remove channel access. |
| `GET /channels/{channel}/requests?after=0` | List requests across sources. |
| `POST /channels/{channel}/requests/{id}/moderation` | Send a `decision` of `approve`, `reject`, or `cancel`. |

A channel is its numeric database ID. A source name uses 1–64 ASCII letters,
digits, underscores or hyphens. Reuse an existing source name only when taking
over the same adapter identity and its request history.

## Adapter endpoints

Prefix each path with `/jukebox/v1/channels/{channel}`.

| Method and path | Result |
|---|---|
| `GET /catalog?q=text&after=0` | Playable videos matching a title or artist. Each has `media_item_id`, `title`, `artist`, and `duration_ms`. |
| `POST /requests` | Send `media_item_id`, `requester_id`, and `idempotency_key` to obtain the request record. |
| `GET /requests?after=0` | This source's request records. |
| `GET /requests/{id}` | One request belonging to this source and channel. |
| `POST /requests/{id}/cancel` | Cancel a Pending or Accepted request. |
| `GET /events?after=0` | Server-sent events of type `request`. Each has a durable numeric event ID, a request ID, state, UTC timestamp and optional reason. |

Pages contain up to 100 records in ascending ID order. Start with `after=0`
and pass the last ID as the next cursor. Reconnect the event stream with
`Last-Event-ID` or `after`. The header takes precedence. Access revocation
ends the stream. List and status provide a fresh view after a disconnected
client loses its cursor.

An HTTP 200 submission carries the moderation or rejection outcome in
`state` and `reason`. Use a source-local opaque viewer identifier and keep
the same idempotency key when retrying a submission. A conflicting reuse
returns HTTP 409. HTTP 429 includes `Retry-After`. A missing credential or
channel grant returns 401. Calls outside a grant's actions return 403.

The [ErsatzRS-addons repository](https://github.com/bartdeijkers/ErsatzRS-addons)
contains both installable packages and the external API client example.
