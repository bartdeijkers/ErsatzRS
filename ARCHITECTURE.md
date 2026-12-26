# Architecture

ErsatzRS is a Rust workspace that ports ErsatzTV behavior while keeping crate
boundaries explicit.

## Workspace

```text
crates/
  ersatzrs-time/      Jiff-backed time values and compatibility codecs
  ersatzrs-addon-contract/ versioned add-on and channel package documents, runtime and NDJSON wire DTOs
  ersatzrs-domain/    entities, enums, value objects
  ersatzrs-core/      business logic, playout scheduling engines, repository traits
  ersatzrs-hwprobe/   native OS/GPU capability probes behind a safe API
  ersatzrs-platform/  dependency-light operating-system integrations
  ersatzrs-ffmpeg/    FFmpeg argument and filter-graph builders
  ersatzrs-infra/     sqlx repositories, migrations, provider clients
  ersatzrs-app/       use-case handlers
  ersatzrs-scheduler/ background scheduling worker (queue, ticks, retries)
  ersatzrs-web/       axum + Leptos host, IPTV, HLS, HDHR, API routes
  ersatzrs-scanner/   scanner binary
  ersatzrs-healthcheck/ readiness-probe binary
  ersatzrs-launcher/  Windows-only system-tray launcher (no-op on other targets)
  xtask/               validation, progress, focused-check, and read-only runtime-audit tooling
migrations/       sqlx migrations
assets/           drawvg source templates, VGS scripts, and related assets
```

## Dependency Rules

Direct workspace dependencies are:

| Crate | Direct ErsatzRS dependencies |
|---|---|
| `ersatzrs-time` | none |
| `ersatzrs-addon-contract` | `ersatzrs-time` |
| `ersatzrs-domain` | `ersatzrs-time` |
| `ersatzrs-core` | `ersatzrs-domain`, `ersatzrs-time` |
| `ersatzrs-hwprobe` | none |
| `ersatzrs-platform` | none |
| `ersatzrs-ffmpeg` | `ersatzrs-domain`, `ersatzrs-hwprobe` |
| `ersatzrs-infra` | `ersatzrs-addon-contract`, `ersatzrs-core`, `ersatzrs-domain`, `ersatzrs-ffmpeg`, `ersatzrs-time` |
| `ersatzrs-app` | `ersatzrs-addon-contract`, `ersatzrs-core`, `ersatzrs-domain`, `ersatzrs-time` |
| `ersatzrs-scanner` | `ersatzrs-addon-contract`, `ersatzrs-core`, `ersatzrs-domain`, `ersatzrs-ffmpeg`, `ersatzrs-infra`, `ersatzrs-time` |
| `ersatzrs-scheduler` | `ersatzrs-app`, `ersatzrs-core`, `ersatzrs-ffmpeg`, `ersatzrs-infra`, `ersatzrs-time` |
| `ersatzrs-web` | `ersatzrs-addon-contract`, `ersatzrs-app`, `ersatzrs-core`, `ersatzrs-domain`, `ersatzrs-ffmpeg`, `ersatzrs-infra`, `ersatzrs-platform`, `ersatzrs-scanner`, `ersatzrs-scheduler`, `ersatzrs-time` |
| `ersatzrs-healthcheck`, `ersatzrs-launcher` | none |
| `xtask` | `ersatzrs-addon-contract` |

Rules:

- `ersatzrs-time` supplies Jiff-backed time values and existing wire encodings
  without application, storage or add-on dependencies (ADR 0138).
- `ersatzrs-domain` depends only on the shared time values.
- `ersatzrs-addon-contract` is dependency-light and owns only versioned public
  add-on and channel package data contracts. The offline channel validator
  in `ersatzrs-infra` owns archive and image decoding (ADR 0152).
  The contract crate does not load packages or depend on application,
  storage, web, scanner, or FFmpeg crates.
- `ersatzrs-core` owns traits and business rules, not sqlx or HTTP clients.
- `ersatzrs-hwprobe` is the only non-launcher crate allowed to use small,
  platform-guarded native FFI for hardware capability enumeration. It exposes
  safe value objects to `ersatzrs-ffmpeg`; command generation must not contain
  native FFI directly.
- `ersatzrs-platform` owns dependency-light safe operating-system adapters that
  need focused native tests. Its Windows startup adapter uses the safe `winreg`
  API and returns an explicit unsupported result on every non-Windows target.
- `ersatzrs-infra` implements repository and provider traits from `ersatzrs-core`.
- `ersatzrs-app` coordinates use cases and depends on traits, not concrete storage.
- `ersatzrs-app` must not depend on adapter/runtime crates; the native
  `ersatzrs-web` host is the composition root that injects core-port
  implementations into application services. See
  [ADR 0051](docs/adr/0051-application-boundary-and-composition-root.md).
- `ersatzrs-web` owns HTTP, Leptos, IPTV, HLS, and HDHomeRun endpoints.
- `ersatzrs-web` follows the folder boundaries in
  [docs/reference/web-crate-structure.md](docs/reference/web-crate-structure.md):
  `host` for runtime, `transport` for IPTV/HDHomeRun-style protocols, `api` for
  plain axum admin APIs, and `admin` for the Leptos UI.
- `ersatzrs-scanner` discovers local files, runs probes, reports progress and
  processes Remote Stream manifests before queued definitions. The CLI and
  web host bind the core `LocalScanRepository` to `SqliteLocalScanRepository`
  in `ersatzrs-infra`. The adapter owns SQL, transactions, claim validation
  and SQLite contention retries. The scanner publishes a playlist sidecar
  only after membership and refresh intent commit. Only successful publication
  and resolution can suppress pending work for removed files.
- Both entry points use the same managed provider adapters. Architecture lint
  checks the scanner library and CLI for direct queries, transactions and row
  decoding. The scanner uses SQLx only for test fixtures.
- `ersatzrs-core` owns the storage-neutral playout scheduling traits,
  policies, engines (Block, Classic, Scripted, YAML, External JSON) and their
  dispatch in `playout_builder.rs` (ADR 0051).
- `ersatzrs-scheduler` is the native background worker: it consumes durable
  work and owns ticking, queue consumption, maintenance, retries, locking and
  shutdown. Its runtime integration depends on application, FFmpeg,
  infrastructure, and SQLx types as shown in the table above.
- `ersatzrs-ffmpeg` owns FFmpeg argv and filter-graph construction, and consumes
  safe hardware capability rows from `ersatzrs-hwprobe`.
- `ersatzrs-launcher` is the Windows-only system-tray launcher. Its real logic
  is under `#[cfg(windows)]`; on every other target it compiles to a no-op
  `main`. It is the single crate that opts out of the workspace
  `unsafe_code = "forbid"` lint for a few small Win32 FFI calls (see
  [AGENTS.md](AGENTS.md) for the documented exception).
- Cycles are forbidden.

## Porting Rule

ErsatzRS is a port, not a greenfield redesign. Read the ErsatzTV source first,
preserve behavior by default, and document deliberate deviations through ADRs.

## Runtime Boundaries

The private-period platform policy in [AGENTS.md](AGENTS.md#supported-platforms)
requires Linux x64, ARM64, ARMv7 and Windows x64. macOS x64/ARM64 build, package,
runtime and acceptance work is deferred by maintainer decision (2026-10-26),
not accepted. Existing code, guards, artifacts and evidence remain; resumption
requires explicit permission and no macOS runners or services may be started.
[ADR 0121](docs/adr/0121-teletext-pages-transport-and-addon-contract.md#runtime-and-platform-contract)
owns the corresponding teletext acceptance boundary. Functional requirements
and the independent full-engine gate before production 9B remain unchanged.

- FFmpeg is invoked through `tokio::process::Command`.
- No libav bindings are allowed without a new ADR.
- FFmpeg 9.x is the supported runtime line; older and unverified future major
  versions are rejected at startup.
- SQLite is the sole supported database backend. The web host and scanner may
  share one database file on one host; active-active servers and database files
  on network filesystems are unsupported. See
  [ADR 0080](docs/adr/0080-standardize-on-sqlite.md).
- Add-ons are detached-signature-verified packages started as child processes;
  no native or Rust dynamic-library ABI is loaded into ErsatzRS.
- `ersatzrs-infra` owns repository trust, immutable package storage, settings
  projection, content verification, and bounded invocation. `ersatzrs-web` is
  the composition root and owns automatic catalog refresh and administration.
- The separate official add-ons repository is an external software system. Its
  private Ed25519 signing key never belongs to this workspace or the runtime
  database.

## Streaming engines

[ADR 0095](docs/adr/0095-native-pipeline-instead-of-ersatztv-next-engine.md)
owns the integration of ErsatzTV Next alongside the native FFmpeg pipeline.
The web host supervises the external Next process, publishes channel/playout
configuration and serves session-bound media and graphics through authenticated
internal callbacks. Both engines reuse host selection and source ownership;
their supported output and subtitle capabilities need separate verification.
Release and Docker packaging stage pinned Next artifacts. The accepted
automatic-availability condition for new-channel and standalone-preview defaults
is distinct from implementation acceptance; existing engine selections remain.
The native runtime and graphics contracts above remain in force. Current
acquisition/default acceptance and platform limitations are tracked in the
[catch-up parity record](docs/progress/parity/upstream-baseline-catch-up.toml).

## Runtime views

The current [System Context and Container views](docs/explanation/runtime-architecture.md)
model runnable applications and data stores rather than crates. They include
the add-on child-process boundary. Video-jukebox adapters use the host's HTTP
API and event stream. The scheduler and existing playout workers share the
durable request ledger through the host, as described in
[ADR 0141](docs/adr/0141-video-jukebox-request-contract.md).

## Teletext authoring boundary

[ADR 0123](docs/adr/0123-level-2-5-teletext-and-external-editor-workflows.md)
extends the planned generic engine through EN 300 706 Level 2.5 with a correct
Level 1/1.5 fallback and QTeletextMaker TTI/sidecar interchange. The existing
unpublished base encoder/composition is partial implementation, not enhanced
acceptance. Domain types own checked pages/resources; application commands own
validation, drafts and explicit publication; infra owns durable state and addon
trust; the native host composes transport and admin/browser delivery. Version
enhanced addon payloads explicitly. Stream and preview use the same validated
model. Import cannot alter a live generation or installed package.

Presentation, themes, declared custom zones and generated guide content remain
addon-owned under ADR 0122. A versioned external sidecar preserves these bindings
and exact page/subpage/navigation identities; imported authority is checked
against the host. QTeletextMaker is an optional external design tool, not a
server rendering process. Client/decoder evidence records versions and coverage;
Kodi is optional, and TSDuck transport evidence alone cannot accept Level 2.5
display. Independent synthetic engine acceptance precedes the sole production
TV-guide addon, whose reference stays NOS TV-guide pages 200–299.

## UI Boundary

Leptos is the UI framework. Start server-rendered and add hydration only where
the user workflow needs interactivity.
