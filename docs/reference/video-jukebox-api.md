# Video-jukebox API v1

The management listener serves both the operator and adapter endpoints.
Use a protected connection. Operator requests carry the machine API key in
`X-Ers-Api-Key`. An adapter sends its assigned bearer in the `Authorization`
header as `Bearer <token>`. Requests and responses use JSON except for the
event stream. Keep each credential in the process that owns it.

## Channel setup

Use a Block playout with the same regular music-video collection bound to its
rotation and catalogue. Enable programme-guide entries for its rotation items.
ErsatzRS can confirm completion on native direct MPEG-TS, native HLS and
Next HLS. For Next, select a worker with jukebox playback observations before
enabling the channel. The request reaches `Played` when the public stream
delivers the linked clip through completion. A failed or incomplete delivery
remains visible in the operator metrics.

Enabling a Next channel requires a worker advertising version 1 jukebox playback
observations. For the qualified 0.2.8-9d4635cf-ersatzrs.2 candidate, set
`ETV_NEXT_FOLDER` to the extracted directory containing `ersatztv-channel`
(`ersatztv-channel.exe` on Windows) before starting ErsatzRS. An older or
unavailable worker returns HTTP 409 with
`next_jukebox_worker_required` on the operator collection request.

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

The [three-digit request adapter](../../examples/jukebox/request.py) accepts
codes from an adapter-owned JSON mapping of displayed codes to catalogue IDs.
A ticker can use the same mapping. Show the returned outcome to the viewer.
