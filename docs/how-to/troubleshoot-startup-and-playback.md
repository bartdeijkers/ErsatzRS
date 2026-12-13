# Troubleshoot startup and playback

Use this guide when the admin UI does not open, a library will not scan, or a
channel will not play.

## Start with readiness

From the ErsatzRS host, request:

```bash
curl --verbose http://127.0.0.1:8409/healthz
```

- `200 OK` means database startup and the FFmpeg runtime are ready.
- `503 Service Unavailable` means startup completed far enough to serve HTTP,
  but a readiness requirement failed.
- Connection refused usually means the process stopped, uses another address,
  or could not bind port `8409`.

For Docker, inspect container state and logs:

```bash
docker ps --all --filter name=ersatzrs
docker logs ersatzrs
```

## Use the support pages

When the admin UI opens, use these pages in order:

1. **Support** -> **Health Checks** for database, schema, FFmpeg, media,
   schedule, provider, and runtime readiness.
2. **Support** -> **Logging** for server and background-task messages.
3. **Support** -> **Troubleshooting** to inspect a media item, schedule,
   playout, channel, or in-app TSDuck MPEG-TS result.

Copy only redacted diagnostics. Do not publish provider tokens, database URLs
with passwords, private media paths, or playlist URLs containing access tokens.

## Preview music-video credits

Open a music video's playback troubleshooter from its media details. Choose a
**Music Video Credits Template**, select the streaming engine and FFmpeg profile,
and click **Play**. The template replaces the selected subtitle for this preview;
audio selection is preserved. **(none)** keeps normal subtitle selection.

Use **Seek Seconds** to check the card's timing later in the video. After playback
finishes, **Download Results** includes the template and generated ASS alongside
FFmpeg reports. These preview choices do not change channel or playout settings.

## Install TSDuck for MPEG-TS diagnostics

The **Troubleshooting** page's MPEG-TS result and the manual playback gate in
`scripts/e2e/tsduck-playback-gate.sh` both need [TSDuck](https://tsduck.io/).
It is a developer- and operator-side tool only and is not bundled with ErsatzRS
(see [ADR 0013](../adr/0013-tsduck-mpeg-troubleshooting.md)). The diagnostic
service detects `tsp --version` at runtime; a missing TSDuck reports
`NotAvailable` and never fails startup or `/healthz`.

TSDuck is not in the Ubuntu apt repositories, so install the upstream `.deb`
directly. For other platforms, download the matching artifact from the
[releases page](https://github.com/tsduck/tsduck/releases/latest).

On WSL or Ubuntu 24.04 (amd64):

```bash
# Resolve the latest ubuntu24 amd64 deb URL from the GitHub releases API
URL=$(curl -sL https://api.github.com/repos/tsduck/tsduck/releases/latest \
  | grep -oE '"browser_download_url": *"[^"]+\.deb"' \
  | sed 's/.*"\(http[^"]*\)"/\1/' \
  | grep -E 'tsduck_.*ubuntu24_amd64\.deb')

curl -fL -o /tmp/tsduck_amd64.deb "$URL"

# Use apt-get install (not dpkg -i) so runtime deps resolve: libcurl, libsrt, ...
sudo apt-get install -y /tmp/tsduck_amd64.deb
```

Verify the install:

```bash
tsp --version        # e.g. "version 3.44-4676"
tsanalyze --version
```

## Resolve common startup failures

### Port 8409 is already in use

Stop the conflicting process or set another listen address:

```text
LEPTOS_SITE_ADDR=0.0.0.0:8410
```

Update the Docker port publication and IPTV client URLs to match.

### FFmpeg download or validation fails

ErsatzRS requires the supported FFmpeg 9.x runtime with required filters such
as `drawvg` and `zscale`. Normally it downloads a matching managed runtime.

Check internet access, release-asset availability, filesystem permissions, and
free disk space. If you supply your own runtime, set both FFmpeg and ffprobe
path overrides and verify the binaries belong to the same build.

See the [configuration reference](../reference/configuration.md) for the exact
runtime-selection settings.

### Database or migration health fails

Do not delete or edit migration records to force startup. Back up the state
directory, then inspect the exact schema health result. Unknown migrations can
mean the database came from a newer build; checksum mismatches can mean the
binary and database migration history do not match.

## Resolve library scan failures

1. Confirm the path is visible from the ErsatzRS process.
2. For Docker, inspect the configured container media root. For the `/media`
   example from the installation guide, run
   `docker exec ersatzrs find /media -maxdepth 3 -type f`.
3. Confirm the container or service account can read the files and directories.
4. Open the library row's **Search Media** action after the scan.
5. Troubleshoot an imported item to inspect its resolved path and ffprobe data.

## Resolve a channel that does not play

Check the chain from source to output:

1. The media item is available and has a readable media version.
2. The collection, playlist, search, or other schedule source returns items.
3. The schedule has saved items.
4. The channel has a playout.
5. **Playout Detail** contains active or upcoming items.
6. The channel is enabled and has an FFmpeg profile.
7. The selected hardware acceleration is available, or the profile uses
   software encoding.

Then test both outputs directly:

```text
http://127.0.0.1:8409/iptv/channel/1.m3u8
http://127.0.0.1:8409/iptv/channel/1.ts
```

IPTV and HDHomeRun streams are unauthenticated. For remote access, use a VPN or an authenticated reverse proxy. If either `JWT__IssuerSigningKey` or `JWT:IssuerSigningKey` is set, remove it and restart ErsatzRS to enable streaming.

After reproducing the failure through **Support** -> **Troubleshooting**, select
**Download Results** and attach the redacted archive to a support report. Review
the archive before sharing it and keep raw credentials or media paths out of
the report.

If software playback works but hardware playback fails, switch the channel to a
software FFmpeg profile, restart the stream, and inspect health results for the
hardware probe.

## Recover a published teletext guide

1. Open **System → Health** and find **TV-guide maintenance**. Follow the
   channel link to check page availability, the latest successful refresh,
   the last known failed attempt and the next attempt. An older installation
   may have no failure timestamp. A publication records an accepted design.
   Only an active output with confirmed delivery proves transmission.
2. Allow an automatic retry for a changed source, a programme transition,
   a timeout or temporary storage, worker or capacity pressure. Each channel
   gets a turn. Investigate sustained overdue work and check the guide source
   and configured capacity. Repeated attempts never extend the stale limit.
3. For **Review required**, inspect the published selection, installed
   add-on, current profile and pending edits. Choose **Recheck maintenance**
   once if the cause has cleared or an older installation has no detailed
   reason. This queues normal validation for the displayed revision. It
   cannot enable an add-on, replace a newer draft or publish a new design.
   If review returns, correct the conflict and check and publish the intended
   design. Leave deliberately disabled selections off.
4. During **Static pages only**, tune the temporary opening page. Independent
   pages retain their published text. Pages with dynamic fields or navigation
   to missing pages are excluded. The original guide and opening page return
   after a verified refresh. If no pages remain, check authorization and the
   [output indicators](../reference/teletext-admin-ux.md#guide-maintenance)
   before changing the publication.

## Resolve a subtitle encoding failure

If Health reports **Subtitle encoding**, or playback reports invalid UTF-8:

1. Use **Support** -> **Troubleshooting** to identify the affected programme.
2. Determine the subtitle's original encoding. Preserve its original bytes.
3. Convert a copy to UTF-8, or add a `.charset` companion containing the correct
   encoding label beside the local subtitle.
4. Run Health again and restart the affected stream. The cache follows changed
   source bytes and resolved encoding automatically.

The [subtitle text reference](../reference/subtitle-text.md) defines declaration
syntax, precedence, supported sources and preflight limits.

## Resolve portrait video that plays sideways

A copied MPEG-TS stream cannot carry the source container's display rotation.
The **Source Orientation** health check names affected items and channels.

Apply one of these fixes:

1. Give the channel a transcoding FFmpeg profile. The rotation is then baked in
   and every client is correct.
2. Have the client request the fMP4 HLS variant
   (`/iptv/channel/<number>.m3u8?mode=segmenter-fmp4`), which keeps the display
   matrix. This only helps clients you control.

## Resolve a rendered but unresponsive admin UI

If pages render but buttons and dialogs do nothing, the browser hydration bundle
may not match the server binary.

- Use an official archive without replacing its `site/` or `public/` folders.
- Recreate a Docker container from one image tag instead of mixing assets.
- Hard-refresh the browser after updating.
- Check browser requests under `/pkg/` for missing JavaScript or WASM files.

The [release-bundle reference](../reference/release-bundle.md) lists the assets
that must stay together.
