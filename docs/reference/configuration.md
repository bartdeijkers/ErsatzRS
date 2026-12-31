# Configuration reference

ErsatzRS has two configuration boundaries:

- startup settings that must be known before the database opens come from
  environment variables; and
- day-to-day media server settings are persisted in the database and edited
  through the admin **Settings** pages.

There is currently no general `config.toml` or CLI-flag layer. Do not rely on
the aspirational configuration examples found in older releases.

## Startup database URL

The first non-empty variable wins:

| Priority | Variable | Notes |
|---:|---|---|
| 1 | `ErsatzRS_DATABASE__URL` | Preferred repository spelling |
| 2 | `ERSATZRS_DATABASE__URL` | Uppercase shell and orchestrator spelling |
| 3 | `DATABASE_URL` | Compatibility spelling used by Docker and SQLx tooling |

Without an override or an [installation profile](#installation-profile), the server opens the following file.

```text
$HOME/.ersatzrs/ErsatzRS.db
```

The Docker image sets:

```text
DATABASE_URL=sqlite:///data/.ersatzrs/ErsatzRS.db
```

SQLite connections always enable foreign keys, use a 30-second busy timeout,
select WAL journaling, and use NORMAL synchronization. WAL mode persists in the
database file; the connection-local settings are reapplied to pooled and lazy
connections.

Only SQLite URLs are supported. A custom file uses a SQLite URL such as:

```text
DATABASE_URL=sqlite:///var/lib/ersatzrs/ErsatzRS.db
```

Keep the file on local storage with correct filesystem locking semantics.
Network shares, `mysql://` and `mariadb://` URLs, and multiple active ErsatzRS
servers sharing one database are unsupported. See
[ADR 0080](../adr/0080-standardize-on-sqlite.md).

## Installation profile

On Home, open **Setting up ErsatzRS** and choose **New install**. The first
start checks the default folder before creating the instance lock and database.
Use the suggested location or check another local folder. A relative name
such as `profile` resolves beside the server executable, independently of the
working directory. An absolute path stays fixed when the program moves.
Choose an empty directory or an existing ErsatzRS profile. Network shares,
parent components, symbolic links and paths containing URL delimiters are
unsupported. Keep profile directories private and outside the served site.

Any explicit startup database URL, `ERSATZRS_APP_STATE_DIR` or
`ERSATZRS_APP_DATA_DIR` takes precedence over the wizard. In this case only
the existing deployment can be used. Change these settings at the deployment
boundary. The wizard never edits environment files.

A switch stages `ersatzrs-profile.pending.json` beside the server executable.
The program directory must be writable. Restart normally. The server checks
the destination under its instance lock, then promotes the selection to
`ersatzrs-profile.json`. A new profile continues at media selection in the
chosen language. Reusing an existing profile keeps its settings. See
[backup and recovery](../how-to/back-up-and-restore.md#installation-profiles)
before confirming a replacement.

For portable use, move the stopped program, the selection file and the entire
relative profile directory together. The custom directory contains
`ErsatzRS.db`, managed runtimes and add-on state. Its `local` subdirectory
holds application data such as logs and scripts. External library paths,
credentials and paths configured in add-ons remain unchanged. Review those
paths if drive letters or mount points change. Standalone tools started
separately still need their own matching environment settings.

## Single-instance state folder

The server holds `ersatzrs.lock` in its persistent state folder for its lifetime.
The default folder is `$HOME/.ersatzrs`; `ERSATZRS_APP_STATE_DIR` selects a
separate state root. A second owner of the same lock exits with status1 before
database initialization. The file is neither truncated nor deleted: a leftover
file after a crash is safe because the OS releases its ownership.

Read/write access is preferred, with an existing read-only lock as fallback.
Contention stops startup; other lock errors print a warning and continue, matching
upstream behavior. This does not make shared/network SQLite or active-active
servers supported. Separate test deployments need separate state roots as well
as isolated databases and ports; changing only the database URL does not isolate
the state folder.

## Server listen address

Leptos provides the native server listen setting:

| Variable | Default | Purpose |
|---|---|---|
| `LEPTOS_SITE_ADDR` | `0.0.0.0:8409` | Admin, API, IPTV, XMLTV, and HDHomeRun HTTP listener |
| `ERSATZRS_STREAMING_ADDR` | Unset | Optional separate IPTV, XMLTV, channel-logo and HDHomeRun HTTP listener |

Both values use an IP address and port, such as `0.0.0.0:8410` or
`[::]:8410`. An unset streaming address retains the shared public listener.
An explicitly identical nonzero address shares that listener too. A distinct
streaming address exposes no management pages, admin APIs, Leptos server
functions, static admin assets or readiness endpoint. Host and forwarded
headers cannot change the listener's route surface. An invalid streaming
address or occupied socket fails startup instead of falling back to shared
management access. HDHomeRun UDP discovery advertises the streaming port.

Internal FFmpeg/Next callbacks use a dynamically allocated loopback socket in
the same process, even when public listeners bind specific network interfaces.
They are not registered on either public listener. Their port needs no firewall,
Docker publication or reverse-proxy rule. Next callbacks retain their existing
capability and media/session checks. The `/healthz` readiness endpoint remains
on `LEPTOS_SITE_ADDR`.

For Docker, keep the container address on `0.0.0.0` and change the host-side
port publication when needed, for example `--publish 8410:8409`. To expose only
streaming, configure a distinct `ERSATZRS_STREAMING_ADDR` and publish that port;
keep management publication restricted to the intended trusted clients.

## Development-only routes

Normal builds do not register the component gallery at `/dev/components` or
the Big Buck Bunny sample stream at `/dev/stream/bbb.ts`. Local development
requires both gates:

1. compile `ersatzrs-web` with the non-default `development-routes` feature;
2. set `ERSATZRS_ENABLE_DEVELOPMENT_ROUTES=true` at runtime.

For example:

```bash
ERSATZRS_ENABLE_DEVELOPMENT_ROUTES=true \
  cargo run -p ersatzrs-web --features development-routes --bin ersatzrs-web
```

The opt-in accepts `1`, `true`, `yes`, or `on`, case-insensitively. Do not
expose a development-route build to untrusted clients: the sample-stream route
launches FFmpeg and exists only for local pipeline verification.

## Browser asset settings

Official archives and images set or normalize these values. Operators normally
should not override them.

| Variable | Release value | Purpose |
|---|---|---|
| `LEPTOS_SITE_ROOT` | archive/image `site` directory | Root containing the hydration package |
| `LEPTOS_SITE_PKG_DIR` | `pkg` | Package directory below the site root |
| `LEPTOS_OUTPUT_NAME` | `ersatzrs-web` | JavaScript and WASM basename |

The native server binary and browser assets must come from the same release.
Mismatched values or mixed artifacts can render HTML while leaving buttons and
dialogs unresponsive.

## FFmpeg and ffprobe

ErsatzRS validates both tools at web startup. They must be on the supported
FFmpeg 9.x runtime line and expose the capabilities listed in the
[system requirements](system-requirements.md), including `drawvg` and `zscale`.

Runtime resolution order:

1. explicit environment or persisted path;
2. an existing managed runtime under `$HOME/.ersatzrs/ffmpeg`;
3. a managed download from `bartdeijkers/ErsatzRS-ffmpeg`;
4. a compatible `PATH` pair when managed acquisition cannot be used.

### Path overrides

The first available value in each tool's resolution chain is used. Set both
paths to keep FFmpeg and ffprobe on the same build.

| Tool | Accepted variables |
|---|---|
| FFmpeg | `ErsatzRS_FFMPEG__PATH`, `ERSATZRS_FFMPEG__PATH`, `FFMPEG_PATH` |
| ffprobe | `ErsatzRS_FFPROBE__PATH`, `ERSATZRS_FFPROBE__PATH`, `FFPROBE_PATH` |

`ERSATZRS_FFPROBE` remains accepted by older scanner test workflows but is not
the preferred server setting.

Example:

```text
ERSATZRS_FFMPEG__PATH=/opt/ffmpeg/bin/ffmpeg
ERSATZRS_FFPROBE__PATH=/opt/ffmpeg/bin/ffprobe
```

### Managed runtime controls

| Variable | Default | Purpose |
|---|---|---|
| `ERSATZRS_FFMPEG_RELEASE_TAG` | latest compatible release, with a built-in known-good fallback | Pin acquisition and update checks to one runtime tag |
| `ERSATZRS_FFMPEG_DOWNLOAD` | enabled | Set to `0` to disable managed downloads |

Disable downloads only when an explicit, pre-placed, or `PATH` runtime already
satisfies startup validation.

## Logging

| Variable | Default | Purpose |
|---|---|---|
| `RUST_LOG` | `info` | Base `tracing` filter |

The admin **Settings** -> **Logging** page persists the default minimum level
and per-subsystem overrides for scanning, scheduling, searching, streaming, and
HTTP. Persisted directives are applied after the base `RUST_LOG` filter and can
be reloaded without replacing application files. Exact keys, accepted levels,
and file locations are in the [logging reference](logging.md).

## Machine API authentication

Machine requests under `/api` require exactly one `X-Ers-Api-Key` header.
Startup creates `api-secrets.json` in the durable application state directory
(`ERSATZRS_APP_STATE_DIR`, or the default state directory). Its `ApiKey` property
holds the credential. A valid existing value survives restart. Startup stops
with a redacted error if credential storage or initialization is unavailable.

Configure the header through your client's protected credential configuration.
Do not put the key in URLs, command-line arguments, screenshots or support logs.
Query parameters, management cookies and forwarded headers do not substitute
for the header. Missing or invalid credentials return HTTP 401.

`GET /api/openapi.json` describes the implemented machine endpoints and their
authentication scheme; fetching it also requires the header. For example,
`POST /api/maintenance/clean_artwork` queues cleanup after authenticating.
The machine CRUD endpoints are `GET /api/ffmpeg/profiles`,
`POST /api/ffmpeg/profiles/new`, `PUT /api/ffmpeg/profiles/update`,
`DELETE /api/ffmpeg/delete/{id}`, and their smart-collection counterparts at
`/api/collections/smart`, `/api/collections/smart/new`,
`/api/collections/smart/update` and `/api/collections/smart/delete/{id}`.
Profile updates require a positive `ffmpegProfileId` (also accepted as
`fFmpegProfileId`). Smart-collection updates require a positive `id`.
JSON uses camelCase and accepts enum names or their numeric values.
`POST /api/maintenance/empty_trash` runs the existing trash cleanup operation.
Invalid requests return 400, missing records 404, profile and smart-collection
conflicts 409, and operational failures 500. Mixed known error categories return 400.
Default profiles cannot be deleted (400); profiles referenced by channels
cannot be deleted (409). Rejected deletions preserve channels and playouts.
`GET /api/sessions` returns normal playlist workers from both streaming engines
with `channelNumber`, `state`, `startedAt`, `transcodedUntil` and `lastAccess`. Next reports
`state: "next"` and `transcodedUntil: null`; a native cursor is also null before
worker startup. Reports exclude preview workers and direct-response registrations.
Reading a report does not touch a worker or extend its idle lifetime.
See [the 19 general API operations](http-endpoints.md#general-api-operations)
for channel management, scanning and memory release.

To rotate the key, stop the server, remove `api-secrets.json` locally, then
restart and update authorized clients using the new file. Back up and protect
the credential with the rest of the state directory. Unix-created files use
owner-only permissions; Windows uses the directory's inherited access controls.

Browser actions and Leptos server functions use `/admin-api`; browsers never
receive the machine key. `/api/troubleshoot` remains a management-only exception.
For browser authentication use the OIDC settings below or an authenticated
reverse proxy. Keep the management listener on a trusted network.

## Management sign-in with OpenID Connect

Register a confidential web application with your identity provider. Use the
authorization code flow with PKCE (S256), the `openid` scope and a GET
callback at `https://admin.example.org/callback`. ErsatzRS prefers
`client_secret_basic` and uses `client_secret_post` when discovery lists
only the latter among the supported client authentication methods.
Restrict the application to administrators at the provider. **Every user the
provider admits to this application gets full management access.**

Configure the server environment and restart. Inject the client secret through
your deployment's secret store. Keep the HTTPS origin fixed and preserve the
browser's `Origin` and `Host` headers when terminating TLS at a proxy.
All-uppercase names such as `OIDC__AUTHORITY` are also accepted. On
case-sensitive systems the names shown below take precedence.

| Variable | Value |
|---|---|
| `OIDC__Authority` | Exact HTTPS issuer, including any tenant path |
| `OIDC__ClientId` | Registered application identifier |
| `OIDC__ClientSecret` | Confidential application secret |
| `OIDC__PublicOrigin` | Public HTTPS origin, e.g. `https://admin.example.org`, without a path |
| `OIDC__LogoutUri` | Optional HTTPS destination after local sign-out |

With all five variables absent, management retains its existing access policy.
Partial configuration or failed discovery stops startup. The provider must
advertise RS256 (public keys are fetched at sign-in) or exclusively HS256 with
a secret of at least 32 bytes. Sign-in requires a valid ID token for this
client alone. A session expires with the ID token or after eight hours,
whichever comes first. Restarting clears all sessions. The sign-out button
revokes the local session and uses the configured destination, the discovered
end-session endpoint or a local confirmation page, in that order. A local
sign-out can leave a provider session active.

OIDC covers browser management including `/admin-api` and `/api/troubleshoot`.
It does not protect IPTV, HDHomeRun, the public jukebox viewer or health probes.
Jukebox adapters retain their bearer credentials. The machine API still requires its own key.

When using a reverse proxy for login, prevent direct access to the management
listener so clients cannot bypass the proxy's authentication.
Protect the complete management surface, including `/artwork/*` image requests,
with that same proxy login policy. Browser images do not carry the machine API
key. Protect the streaming listener separately when exposing IPTV artwork.

## Python scripted schedules

Lua schedules keep their existing behavior. To enable Python, set
`ERSATZRS_PYTHON` to the absolute path of a Python 3 interpreter and
`ERSATZRS_PYTHON_SCHEDULES` to an absolute directory of trusted scripts.
Restart the server. Use a directory that only the operator can write to.
**Scripts run with the server account's operating-system permissions.**
The process uses isolated mode and a cleared environment, with SystemRoot
retained on Windows. This is not a security sandbox. Review scripts and their
imports, and treat arguments from the editor as untrusted input.

Save this example as `series.py` inside the trusted directory. In a scripted
playout, enter `series.py "Main series"` as the schedule command, replacing
`Main series` with a nonempty collection. Quoting preserves spaces.
The command runs without a shell.

```python
import sys
from etv_client import ContentCollection, PlayoutCount

def define_content(api, ctx, build_id):
    api.add_collection(build_id, ContentCollection(
        key="episodes", collection=sys.argv[1], order="chronological"))

def reset_playout(api, ctx, build_id):
    return ctx

def build_playout(api, ctx, build_id):
    while not ctx.is_done:
        previous = ctx.current_time
        ctx = api.add_count(build_id, PlayoutCount(content="episodes", count=1))
        if ctx.current_time <= previous:
            raise RuntimeError("Collection has no playable items")
```

ErsatzRS supplies the scheduling API and request models in-process to the
Python script. No generated network client, server URL or API key is needed.
`define_content` registers sources on each build. `reset_playout` runs on
reset only. `build_playout` uses the same timeline and continuation checkpoints
as Lua. The adapter implements scheduling calls, including collection, search,
show, playlist and marathon sources, content timing, guide groups, overlays,
pre-roll and skipping. It does not expose a general HTTP client.

The scripted schedule timeout defaults to 30 seconds and has a minimum of
10 seconds. Failed or timed-out scripts do not publish their candidate timeline. Health checks
report missing interpreter or schedule paths without printing the paths.

## IPTV streaming access

IPTV and HDHomeRun streams are unauthenticated. For remote access, use a VPN or an authenticated reverse proxy. If either `JWT__IssuerSigningKey` or `JWT:IssuerSigningKey` is set, remove it and restart ErsatzRS to enable streaming.

## Shared Plex servers

By default, Plex discovery includes only servers owned by the signed-in
account. To include all servers shared with that account, set the following
environment variable on the ErsatzRS server and restart it.

```text
ERS_ALLOW_SHARED_PLEX_SERVERS=true
```

The values `true` (case-insensitive) and `1` enable the option. All other
values, including `false`, `0` and an unset variable, leave it off.

Sign in under [Plex media sources](media-source-support.md#shared-plex-servers)
or wait for the next successful account refresh. Turning the option off
marks previously discovered shares as missing at that refresh. Their
libraries remain stored. Scans and connectivity checks for those servers
pause. To revoke access, change the permissions in Plex.

## Provider add-on credentials

ErsatzRS has no process-wide Trakt configuration. Provider credentials are
declared by installed add-ons and configured as environment-variable or file
references in **Settings > Add-ons**. The database stores only the reference
kind and reference name/path. See the [add-on package setting
contract](addon-packages.md#settings-and-panels) and [runtime environment
reference](addon-runtime.md#process-environment).

## Healthcheck binary

Release bundles contain `ersatzrs-healthcheck` (or
`ersatzrs-healthcheck.exe`). It checks the server readiness URL.

| Variable | Default | Purpose |
|---|---|---|
| `ERSATZRS_HEALTHCHECK_URL` | `http://127.0.0.1:8409/healthz` | Override the readiness target |

The Docker image uses this binary for its container health check.

## Local add-on repositories

In **Settings > Add-ons > Manage sources**, the advanced Git section shows
the profile-specific directory where ErsatzRS discovers operator-managed
checkouts. Repository credentials and Git configuration remain outside
ErsatzRS. **Install from file** accepts complete offline repository ZIPs.
Both paths require **Unknown sources**, which is off by default. See the
[add-on repository reference](addon-repositories.md).

## Database-backed settings pages

Use the admin UI for settings that can be loaded after database startup:

| Page | Examples |
|---|---|
| **Settings** -> **FFmpeg** | runtime paths, segmenter behavior, subtitle extraction, transcode limits |
| **Settings** -> **Logging** | global and subsystem log levels |
| **Settings** -> **HDHomeRun** | tuner and discovery settings |
| **Settings** -> **Scanner** | library refresh behavior |
| **Settings** -> **Playout** | playout build horizon and scheduling behavior |
| **Settings** -> **UI** | language, theme, and per-user Windows login startup |
| **Settings** -> **XMLTV** | guide days, time zone, and block behavior |
| **Settings** -> **Add-ons** | local checkout and offline-bundle sources, install/update state, readiness, manifest-declared settings, and the default remote stream processor |

These values live in the database and move with a database backup.

The Windows startup checkbox is the exception: it reflects
`HKCU\Software\Microsoft\Windows\CurrentVersion\Run` on the current machine and
is not persisted in the database. Linux automatic startup is configured by an
administrator through a service manager such as systemd.

## Secret handling

Treat these values as secrets:

- database passwords;
- Plex, Jellyfin, and Emby tokens;
- JWT signing keys and access tokens; and
- add-on values resolved through environment or secret-file references;
- reverse-proxy or session credentials.

Do not commit them, paste them into issue reports, or include them in
screenshots. The troubleshooting export redacts recognized secret-bearing
configuration and user information or secret query values in allowed environment
URIs, but review diagnostics before sharing them.

## Next channel configuration overlays

For channels using the optional Next engine, ErsatzRS passes generated profile
configuration first, then existing JSON overlay files in this order:

1. `next/channel-config-overlays/default.json` applies to every Next channel.
2. `next/channel-config-overlays/{channel_number}.json` applies to that channel
   number, for example `12.1.json`. Preview uses the same channel number.

The directory is under the application data root (`ERSATZRS_APP_DATA_DIR` when
set, otherwise the platform's local data directory followed by `ErsatzRS`).
Startup creates the directory without replacing operator files. It is separate
from disposable session output and generated playouts.

Next merges the files in order, so channel settings override defaults, which
override the FFmpeg profile. Relative paths in an overlay are resolved by Next
against that file's directory. Consult the channel configuration schema shipped
with your Next version for available fields. Every overlay must include a
supported `version` URI. The qualified Next 0.2.5 reader accepts channel schemas
0.1.0 through 0.1.4, including older normalization overlays. Review older
overlays before adding a version: a former
`"format": null` copy request must become `"mode": "copy"`, retaining a
supported `format` for transcoding items that cannot be copied. Unversioned
overlays are rejected rather than silently changing their encoding policy.
For example, this default overlay
sets the software deinterlacer's mode:

```json
{
  "version": "https://ersatztv.org/channel/version/0.1.0",
  "normalization": {
    "video": {
      "filters": { "bwdif": { "mode": "send_frame" } }
    }
  }
}
```

Generated Next configurations enable `fallback.show_error`. When Next substitutes
black video and silence for a schedule gap or failed item, it burns the reason
into that video, including when ordinary subtitles use Convert mode. This is
independent of selected programme or library fallback captions. To keep plain
black emergency fallback, set an overlay to:

```json
{
  "version": "https://ersatztv.org/channel/version/0.1.0",
  "fallback": { "show_error": false }
}
```

Changes take effect when the next engine session starts, including after an idle
session has stopped. Existing sessions are not restarted by editing a file.
Malformed configuration causes Next startup to fail; it is not silently ignored.
Missing files leave profile settings unchanged. A qualified indexed reader uses
schema 0.1.4 and an application-owned playout directory. Overlays may change
encoding settings but must retain its generated `playout.folder` and
`playout.layout`; remove a stale playout redirect instead of redirecting the
indexed owner. Older readers keep complete-file publication. Native-engine channels do not
read these overlays. Subtitle and audio overrides are explicit operator choices;
omit those fields to preserve the channel's selections.

The Next runtime health check inspects active overlay files for readability and
JSON-object syntax and a compatible schema version. Inspection is limited to
1 MiB per file and five seconds in
total; exceeding those limits reports incomplete validation, not an engine
configuration limit. Next remains responsible for schema validation and the
merged configuration at session startup.

## Next FFmpeg reports

Next sessions always receive the application-data `ffmpeg-reports` directory,
including when the native FFmpeg reports setting is unset or disabled. Next
uses temporary in-flight reports and retains diagnostic dossiers for failures;
normal successful completion removes the temporary report. This applies to
ordinary playback and preview. Configuration overlays retain their later
precedence, including an explicit report-directory override.

Next error dossiers may include FFmpeg arguments, source URLs, playout items and
channel configuration, including private media paths or credentials. Review
these files before sharing them. Next owns report generation and retention.
The existing FFmpeg Reports health warning continues to describe the native
opt-in setting, which can retain reports for all native transcodes.
