# Build your first channel

This tutorial takes you from a new Windows installation to a playable channel.
You will start the Windows release archive, scan a small local movie library,
create a collection and schedule, and open the resulting stream.

You will finish with a working example of the main ErsatzRS path:

```text
media source -> library scan -> collection -> schedule -> channel -> playout
```

This is a learning path rather than an exhaustive operator reference.

## Before you begin

You need:

- Windows x86-64;
- the current `ersatzrs-<tag>-win-x64.zip` release archive;
- a directory containing at least one movie that FFmpeg can read;
- port `8409` available on the host; and
- internet access during the first startup so ErsatzRS can acquire its managed
  FFmpeg 9 runtime.

## 1. Start ErsatzRS

1. Extract the complete release folder from the zip to a stable location.
2. Run `ErsatzRS.exe` from that folder.
3. Keep the tray icon running. The launcher starts the server in the
   background.

If Microsoft Defender SmartScreen appears, first confirm that the archive came
from the official ErsatzRS release page. Do not bypass the warning for an
archive from another source.

The first start can take longer because the server downloads and validates the
managed FFmpeg runtime. Check readiness from PowerShell:

```powershell
Invoke-WebRequest -Uri http://127.0.0.1:8409/healthz -UseBasicParsing
```

The command should return HTTP status `200`. Use the tray menu's **Open Web
UI** action, or open <http://127.0.0.1:8409>, after it succeeds. If it does not
succeed, select **Show Logs** from the tray menu and wait for the managed
FFmpeg setup to finish.

### Set up media on a new server

On a new server, Home opens the **Setting up ErsatzRS** dialog. To follow
the manual steps below, choose **Set up later** or press Escape. **Resume
setup** reopens the saved step on Home, including after a restart. Without
JavaScript, use the same forms directly on Home and choose **Set up later**
to pause.
On an existing installation, choose **Start setup** to open the wizard
manually.

To use the wizard for steps 2 and 3, follow these instructions.

1. Select the server language, choose **Save and continue** and select
   **New install**.
2. Review **Default profile location**. Choose **Create new profile** for
   a fresh installation. If a profile already exists, choose **Use existing
   profile** to keep its settings and libraries.
3. Enter `Tutorial Movies` as the name and select **Movies**. Under **Library
   Paths**, enter the full paths to your movie folders as seen by the server,
   one per line. Choose **Add and scan**.
4. Use **Refresh** to check progress. You can repeat the form for each extra
   library. To connect a media server, open **Emby**, **Jellyfin** or **Plex**,
   connect and select libraries there, then choose **Back to setup** to
   return to the media step.
   Provider sign-in and library selection require JavaScript.
5. Choose **Finish setup**. Your saved libraries stay in place and queued
   scans continue. Open **Media** → **Movies** and confirm the movies appear,
   then continue with step 4. A fresh profile has no channels yet.

### Choose a portable or separate profile

At the profile step, use **Choose another folder**. Enter `profile` to keep
the profile next to the server executable, or enter an absolute path on a
local drive. Select **Check location** and verify the full path before
choosing whether to create or reuse a profile. Choose an empty folder or
a recognizable ErsatzRS profile. Network shares and parent paths (`..`)
are unsupported. If deployment settings fix the profile location, only the
current profile is available.

To start over at an existing location, expand **Overwrite with a new profile**,
read the warning, check the confirmation box and choose **Overwrite with a
new profile**. ErsatzRS retains the previous profile as a backup. A switch
or replacement takes effect after a normal server restart. Reopen Home to
continue. A newly created profile opens at media selection. Reusing an
existing profile preserves its settings. See [startup configuration](../reference/configuration.md)
and [backup and restore](../how-to/back-up-and-restore.md) before moving an
installation.

### Import or restore

If you're migrating from another server, choose **Import from ErsatzTV/Tunarr**
to reconnect its folders or providers. For a compatible ErsatzTV graphics
element, open the graphics editor, paste the YAML from the exported file and
select **Import**. Review the result before saving. There is no automatic
database, channel or schedule conversion.

For an existing ErsatzRS backup, **Restore/Repair Previous ErsatzRS install**
opens diagnostic links and offline instructions. The wizard cannot replace or
repair an open database. Follow the [backup and restore guide](../how-to/back-up-and-restore.md)
before copying any data.

## 2. Add a local movie library

In the navigation drawer:

1. Expand **Media Sources** and select **Local**.
2. Select **Add Library**.
3. Enter `Tutorial Movies` as the name.
4. Select **Movies** as the media kind.
5. Enter the full path to your movie directory in **Library Paths**.
6. Select **Add**.

Enter one directory per line when the library spans several folders.

## 3. Scan the library

1. Open **Media** -> **Libraries**.
2. Find `Tutorial Movies`.
3. Select its **Scan Library** refresh action.
4. Wait for the scan indicator to finish.
5. Open **Media** -> **Movies** and confirm that your files appear.

If the scan finishes without media, confirm the directory still exists and is
readable by the Windows account that started ErsatzRS.

## 4. Create a collection

1. Open **Lists** -> **Collections**.
2. Select **Add Collection**.
3. Name it `Tutorial Movies` and save it.
4. Open the new collection.
5. Use the member search to add two or more scanned movies.

A collection is a reusable content source. A schedule decides how and when to
draw items from that source.

## 5. Create a schedule

1. Expand **Scheduling** and open **Schedules**.
2. Select **Add Schedule**.
3. Name it `Tutorial Schedule`.
4. Save the schedule. ErsatzRS opens its schedule items.
5. Select **Add Schedule Item**.
6. Choose **Collection** as the collection type.
7. Select `Tutorial Movies`.
8. Choose **Shuffle** as the playback order.
9. Leave the item's **Smart Shuffle** section set to **Off**.
10. Choose **Flood** as the playout mode.
11. Save the schedule items.

`Flood` keeps selecting content from the collection to fill the available
timeline. Later, you can combine fixed start times, duration limits, filler,
watermarks, stream overrides, and Smart Shuffle rules.

## 6. Create a channel and attach the schedule

1. Open **Channels** and select **Add Channel**.
2. On a new installation, keep the suggested number `1`. Name the channel
   `Tutorial Cinema`, keep the default FFmpeg profile and select **Add Channel**.
3. Open **Scheduling** → **Playouts**.
4. Select **Add Playout** → **Classic Schedule**.
5. Select channel `1 - Tutorial Cinema`.
6. Select `Tutorial Schedule` as the program schedule.
7. Select **Add Playout**.

Return to **Playouts**, select the row, and confirm that **Playout Detail** lists
scheduled media. A newly created or refreshed playout can take a moment to fill.

## 7. Play the channel

Open the HLS stream in VLC or another compatible player:

```text
http://127.0.0.1:8409/iptv/channel/1.m3u8
```

The MPEG-TS form is:

```text
http://127.0.0.1:8409/iptv/channel/1.ts
```

For an IPTV client, use the complete playlist and guide URLs:

```text
http://127.0.0.1:8409/iptv/channels.m3u
http://127.0.0.1:8409/iptv/xmltv.xml
```

Replace `127.0.0.1` with the ErsatzRS host name or LAN address when the player
runs on another device.

## 8. Check system health

Open **Support** -> **Health Checks**. Resolve error-level results before relying
on the channel. Use **Support** -> **Logging** for runtime messages and
**Support** -> **Troubleshooting** for media, schedule, playout, and channel
diagnostics.

You now have the complete minimum channel pipeline. Return to the
[documentation home](../README.md) to choose the next task, or use the
[reference index](../reference/README.md) when you need exact contracts.
