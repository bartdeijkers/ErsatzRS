# Runtime architecture

This page explains the current running shape of ErsatzRS. It deliberately does
not mirror the Cargo workspace: crates and modules are code boundaries, while
C4 containers are applications and data stores.

## System context — ErsatzRS

```mermaid
flowchart LR
    Admin[Media administrator] -->|configures sources, schedules, channels, and add-ons| System[ErsatzRS]
    Viewer[Viewer] -->|watches linear channels through a client| Client[IPTV, HLS, or HDHomeRun client]
    Client -->|loads playlists, guide data, and streams| System
    Adapter[Jukebox adapter] -->|submits viewer requests and reads status| System
    Sources[Local media and provider systems] -->|supply files and metadata| System
    System -->|retrieves metadata and media| Sources
    Admin -->|clones a checkout or uploads an offline bundle| Repository[Local add-on repository]
    Repository -->|supplies validated package files| System
    System -->|starts versioned capability operations| Addon[Installed add-on executable]
    Addon -->|returns health, metadata, or media bytes| System
    System -->|probes and transforms media| MediaTools[FFmpeg and ffprobe]
    System -->|supervises selected-engine playback| Next[ErsatzTV Next executable]
    Next -->|opens session-bound media and graphics| System
    Next -->|transcodes selected tracks| MediaTools
```

ErsatzRS owns channel construction, scheduling, guide projection, streaming,
administration, and the persisted application model. Media providers, user
libraries, client applications, and operator-managed add-on repositories remain
outside that ownership boundary. The product-facing routes and supported source
types are listed in the [HTTP](../reference/http-endpoints.md) and
[media-source](../reference/media-source-support.md) references.

## Container view — ErsatzRS

```mermaid
flowchart LR
    Admin[Administrator browser]
    Adapter[Jukebox adapter]
    Client[IPTV / HLS / HDHomeRun client]
    Sources[Media files and provider systems]
    Repository[Operator-managed checkout<br/>or offline bundle]
    Addon[Installed add-on<br/>external child application]
    Next[ErsatzTV Next<br/>external child application]
    MediaTools[FFmpeg and ffprobe<br/>external child applications]

    subgraph ErsatzRS[ErsatzRS software system]
        Launcher[Windows tray launcher<br/>native application]
        Web[Web host<br/>Axum + Leptos application]
        Scanner[Scanner CLI<br/>Rust application]
        Health[Healthcheck CLI<br/>Rust application]
        Database[(Application database<br/>SQLite)]
        State[(Managed state<br/>packages, add-on data/cache, logs)]
    end

    Admin -->|admin HTTP and hydrated UI| Web
    Client -->|playlist, guide, and stream requests| Web
    Launcher -->|starts, stops, and opens| Web
    Health -->|probes readiness| Web
    Web -->|reads and writes configuration, media, schedules, and playouts| Database
    Scanner -->|reads and writes scanned media state| Database
    Web -->|reads media and metadata| Sources
    Scanner -->|scans files and provider metadata| Sources
    Web -->|stores packages and runtime state| State
    Scanner -->|reads installed package state| State
    Adapter -->|authenticated HTTP requests and SSE| Web
    Admin -->|updates checkout or uploads bundle| Repository
    Web -->|scans manifests and package files| Repository
    Web -->|starts bounded capability operations| Addon
    Scanner -->|starts list and play operations| Addon
    Web -->|probes and transcodes media| MediaTools
    Web -->|supervises process and publishes configuration/playouts| Next
    Next -->|authenticated internal media and graphics callbacks| Web
    Next -->|runs configured media tools| MediaTools
    Scanner -->|probes media| MediaTools
    Addon -->|may invoke managed tools| MediaTools
```

The web host embeds the long-running scheduler, scan workers, local repository
discovery, and streaming lifecycles; those are not separately deployed containers. The
scanner executable is a separate one-shot application. The Windows launcher is
a real application only on Windows, and the healthcheck binary is a small
readiness client.

Installed add-ons, Next and media tools cross an external child-process boundary;
they are not ErsatzRS crates or dynamically loaded libraries.
Next is an integrated alternative to the native FFmpeg pipeline. The host retains
selection, source ownership, session admission and process cleanup; Next consumes
published channel/playout data and uses the configured FFmpeg runtime. Internal
callbacks use the host's loopback listener, with session-bound access, separately
from public streaming and management routes. [ADR 0095](../adr/0095-native-pipeline-instead-of-ersatztv-next-engine.md)
owns engine selection and runtime availability; [ADR 0102](../adr/0102-isolate-http-listener-route-surfaces.md)
owns listener isolation. Acquisition/default and platform acceptance remain in
the [catch-up record](../progress/parity/upstream-baseline-catch-up.toml).

The database owns local-source, installation, setting, media, schedule, and
playout state; the managed state directories own immutable packages and
per-add-on data. [ADR 0051](../adr/0051-application-boundary-and-composition-root.md)
owns the application/composition-root decision, and
[ADR 0066](../adr/0066-repository-backed-add-ons.md) owns the add-on process
boundary, as amended by [ADR 0081](../adr/0081-use-local-addon-repositories.md)
for local acquisition. [ADR 0080](../adr/0080-standardize-on-sqlite.md) owns the SQLite-only
database boundary; the database file stays on one host and is not shared by
active-active servers.

## Evidence and excluded future state

The current view is grounded in the executable entry points, web composition
root, scanner integration, SQL migrations, and process-spawn paths in this
source tree. The repository node is operator-managed input, not a network
service or an ErsatzRS-owned Git process.

An independent jukebox adapter submits requests through the management listener
and follows the event stream. The host persists requests in SQLite and matches
playback evidence to each scheduled item. A compatible Next worker supplies
private segment observations. See the [video-jukebox API](../reference/video-jukebox-api.md)
and [ADR 0141](../adr/0141-video-jukebox-request-contract.md).
