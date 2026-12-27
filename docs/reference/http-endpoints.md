# HTTP endpoint reference

The default base URL is `http://<ersatzrs-host>:8409`. The configured listen
address can change the port. `LEPTOS_SITE_ADDR` serves management and public
streaming routes. An optional distinct `ERSATZRS_STREAMING_ADDR` serves only
IPTV/XMLTV/channel-logo and HDHomeRun HTTP routes; management paths return 404.

## User-facing endpoints

| Path | Purpose |
|---|---|
| `/` | Admin UI |
| `/healthz` | Lightweight readiness probe |
| `/iptv/channels.m3u` | M3U channel playlist |
| `/iptv/xmltv.xml` | XMLTV guide |
| `/iptv/channel/<number>.m3u8` | HLS channel stream |
| `/iptv/channel/<number>.ts` | MPEG-TS channel stream |

Use the public host name or LAN address in requests that generate playlists.
ErsatzRS derives absolute guide, logo, and stream URLs from the incoming
request.

Internal `/ffmpeg/*` callbacks are served only on a dynamically allocated
loopback listener and are not public client endpoints. They reject missing or
non-loopback socket peers regardless of Host and forwarded headers. Next media,
subtitle and producer callbacks additionally retain capability or ticket
validation. Public listener requests cannot reach these internal handlers.

## HDHomeRun-compatible endpoints

| Path | Purpose |
|---|---|
| `/discover.json` | Device discovery metadata |
| `/device.xml` | Device description |
| `/lineup_status.json` | Lineup scan status |
| `/lineup.json` | Enabled channels with dedicated MPEG-TS URLs |
| `/iptv/hdhr/channel/<number>.ts` | MPEG-TS without HLS redirects. HEAD probes the channel without starting playback. |

The server also participates in HDHomeRun UDP discovery on the local network.
HTTP endpoints remain usable when multicast or broadcast discovery does not
cross a subnet.

## Stream selection

Use `/iptv/channels.m3u?mode=ts` for a player that requires MPEG-TS.
Mode values are case-insensitive. The choice applies to this playlist and
its Kodi MIME types. It leaves the saved channel settings and engine intact.

| Playlist mode | Stream selection |
|---|---|
| Omitted, `mixed` or unrecognized | Each enabled channel's saved mode |
| `ts` or `ts-legacy` | Hybrid MPEG-TS with `.ts?mode=ts` |
| `segmenter` or `hls-direct` | Segmented HLS with `.m3u8?mode=segmenter` |

On a direct channel URL, `.ts` without a mode can redirect to HLS.
HDHomeRun clients should use the URLs in `/lineup.json`. These always
request MPEG-TS. A dedicated URL with `?mode=ts-legacy` requests legacy
output on the native engine. Next keeps its hybrid wrapper.

Set `ERS_INSTANCE_ID` to distinguish servers when combining guides. M3U
and XMLTV use the same identifier. If unset, `ETV_INSTANCE_ID` still works.
Changing the value changes the IDs and may require a guide refresh.

MPEG-TS wrapper scripts receive `ERS_HLS_URL`, `ERS_CHANNEL_NAME` and
`ERS_FFMPEG_PATH`. The previous `ETV_*` aliases remain available to custom
scripts.

The documented orientation-preserving troubleshooting override is:

```text
/iptv/channel/<number>.m3u8?mode=segmenter-fmp4
```

It selects HLS with fragmented MP4 segments. Other undocumented `mode` values are internal
pipeline controls and are not stable client configuration.

## IPTV authentication

IPTV and HDHomeRun streams are unauthenticated. For remote access, use a VPN or an authenticated reverse proxy. If either `JWT__IssuerSigningKey` or `JWT:IssuerSigningKey` is set, remove it and restart ErsatzRS to enable streaming.

## Readiness behavior

`GET /healthz` returns:

| Status | Meaning |
|---|---|
| `200 OK` | Database startup and FFmpeg runtime checks are ready |
| `503 Service Unavailable` | A startup or FFmpeg readiness requirement failed |

For detailed results, use **Support** -> **Health Checks** in the admin UI or the
`ersatzrs-healthcheck` binary included in release bundles.

## Machine API and browser actions

Machine requests under `/api` require exactly one `X-Ers-Api-Key` header.
Missing or invalid credentials return `401 Unauthorized`. The authenticated
`GET /api/openapi.json` document describes the implemented machine endpoints.
See [machine API authentication](configuration.md#machine-api-authentication)
for credential storage, rotation and the management deployment boundary.

Browser actions and Leptos server functions use `/admin-api`; the browser never
receives the machine key. `/api/troubleshoot` remains a management exception.
Neither surface is exposed on a distinct streaming-only listener. The machine
key does not provide management login.

## General API operations

The following 19 operations use the management listener and its machine API
key. The OpenAPI document and ErsatzRS-specific add-on routes are separate.

| Method | Path | Effect |
|---|---|---|
| GET | `/api/version` | Return API and application versions |
| GET | `/api/channels` | List channels including disabled channels |
| POST | `/api/channels/{channelNumber}/playout/reset` | Queue a reset of the channel playout |
| GET | `/api/sessions` | List active playlist workers |
| DELETE | `/api/session/{channelNumber}` | Stop a session, returning 204 on success |
| POST | `/api/libraries/{id}/scan` | Queue a library scan unless already active |
| POST | `/api/libraries/{id}/scan-show` | Scan one provider show by title |
| GET | `/api/ffmpeg/resolution/by-name/{name}` | Look up a saved resolution |
| GET | `/api/ffmpeg/profiles` | List FFmpeg profiles |
| POST | `/api/ffmpeg/profiles/new` | Create a profile |
| PUT | `/api/ffmpeg/profiles/update` | Update a profile |
| DELETE | `/api/ffmpeg/delete/{id}` | Delete an unused non-default profile |
| GET | `/api/collections/smart` | List smart collections |
| POST | `/api/collections/smart/new` | Create a smart collection |
| PUT | `/api/collections/smart/update` | Update a smart collection |
| DELETE | `/api/collections/smart/delete/{id}` | Delete a smart collection |
| POST | `/api/maintenance/clean_artwork` | Queue artwork cleanup |
| POST | `/api/maintenance/empty_trash` | Empty trash |
| GET | `/api/maintenance/gc` | Ask idle SQLite connections to release memory |

For a targeted scan, send JSON such as `{"showTitle":"Example","deepScan":true}`.
Only Plex, Jellyfin and Emby show libraries support targeted scans. A missing
title, unsupported target or active scan returns 400. A successful queue
response does not mean background work has finished.

The memory operation normally addresses one idle connection. With `?force=true`
it also clears cached statements on all available idle connections. Rust has
no managed garbage collector and the operating system may retain memory.

## Internal endpoints

Paths under `/admin-api/`, `/api/troubleshoot/`, `/ffmpeg/`, `/iptv/session/`,
and `/iptv/hls-direct/` are used by the admin UI or generated stream pipelines.
They are not stable
operator APIs. Use the documented user-facing endpoints instead of constructing
internal URLs.
