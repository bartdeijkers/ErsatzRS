# Deliberate deviations from ErsatzTV

ErsatzRS preserves ErsatzTV behavior by default. Deliberate deviations must be
listed here and backed by ADRs.

## Shared Plex server discovery

[ADR 0157](../adr/0157-shared-plex-server-discovery.md) records the explicit
ERS opt-in and connection selection for shared servers. It also explains
why Emby and Jellyfin load libraries before committing a connection.

## IPTV client stream selection

[ADR 0156](../adr/0156-iptv-client-stream-selection.md) explains why explicit
TS playlists pin the transport in each URL and how ERS script and instance
names preserve existing installations.

## First-run setup and empty channel list

ADR [0149](../adr/0149-first-channel-setup.md) records the optional setup
wizard on Home. ErsatzTV seeds channel 1 in
`$ERSATZTV_SRC/ErsatzTV.Infrastructure/Data/DbInitializer.cs:122`.
ErsatzRS keeps the default profile and leaves the lineup empty until an
operator creates a channel. Upgrading or reopening a database preserves
existing channels and settings.

## Television folder preview

ADR [0108](../adr/0108-preview-television-folder-discovery.md) records bounded,
read-only preview of the scanner's television discovery, explicit layout
diagnostics and portable media-container candidates. The owning milestone
tracks implementation and acceptance; source media and library state are never
published by preview.

## HTTP callback listener partition

ADR [0102](../adr/0102-isolate-http-listener-route-surfaces.md) records the
accepted UCU-07 row-110 decision to keep private callback routes on a dynamically bound
loopback listener in the existing host process. This preserves upstream's
loopback-only callback invariant when public listeners bind specific network
interfaces, while retaining existing private path names and Next capability
checks. The owning milestone records implementation and verification;
milestone window gates and cross-platform CI remain separate obligations.

## Streaming SponsorBlock cuts

The accepted M-01A direction uses server-side interval streaming instead of
mandatory full-file preparation. Skip-induced playback underruns are not an
acceptable tradeoff. M-01B adds explicit list-level Download ahead modes,
including new-videos-only preparation. These remain planned, not implemented
runtime behavior.

ADR: [0087](../adr/0087-stream-sponsorblock-intervals-without-playback-underruns.md)

The official yt-dlp add-on prefers native executable capabilities throughout
the remaining AMM work. Its media transfer belongs to yt-dlp, not a custom
host CDN adapter; the host retains scheduling, final encoding and bounded
playback reserve. This replacement is still awaiting runtime acceptance.

Transfer decision: [0088](../adr/0088-prefer-native-yt-dlp-transfer-and-capabilities.md)

## drawvg graphics instead of external renderer

ErsatzRS uses FFmpeg `drawvg` instead of recreating ErsatzTV's external
graphics-renderer process. `drawvg` executes VGS scripts, not SVG documents, so
the older SVG-template wording in implementation notes represents a remaining
graphics follow-up rather than a packaging/runtime decision.

ADR: [0005](../adr/0005-drawvg-graphics-engine.md)

Follow-up ADR: [0008](../adr/0008-ffmpeg-8-1-runtime-and-multi-arch-images.md)

Current runtime ADR: [0063](../adr/0063-ffmpeg-9-runtime-and-profile-options.md)

## Managed first-party FFmpeg runtime

ErsatzTV relies on its separate `ErsatzTV-ffmpeg` build project. ErsatzRS uses
the same separation of responsibilities through the first-party
`ErsatzRS-ffmpeg` repository, but adds an application-side runtime manager that
can download, validate, update, and report the selected FFmpeg and ffprobe pair
at startup.

Application archives and container images do not bundle FFmpeg. Normal release
tags can publish Linux and Windows archives plus a multi-architecture container
image; the current beta line publishes only the Windows archive. macOS remains
a supported build target but is not published by the active application
workflow. First-party runtime packages must not enable `--enable-nonfree`,
bundle the CUDA toolkit, include libnpp, or include non-redistributable codecs
such as libfdk_aac.

ADR: [0008](../adr/0008-ffmpeg-8-1-runtime-and-multi-arch-images.md)

FFmpeg 9 package-line revision:
[0063](../adr/0063-ffmpeg-9-runtime-and-profile-options.md)

## Explicit FFmpeg and ffprobe runtime checks

ErsatzRS fails startup when `ffmpeg` or `ffprobe` is missing, not on the
supported FFmpeg 9 major, or lacks required CPU/drawvg/text/codec and output
option capabilities. The admin FFmpeg profile
hardware list uses the startup capability report instead of probing
`ffmpeg -hwaccels` per request.

GPU acceleration support is advertised from what the runtime image actually
reports, using both FFmpeg hardware accelerators and encoder names. The admin
FFmpeg profile editor preserves a saved hardware value even when that value is
not available in the current runtime report, so imported profiles can still be
inspected and corrected. Vulkan remains a runtime/image capability used by the
FFmpeg toolchain and filters; it is not exposed as an FFmpeg profile
`HardwareAccelerationKind` because ErsatzTV does not define a Vulkan profile
enum value. Host GPU access remains an operator responsibility: NVIDIA requires
container GPU runtime support, while VAAPI and Vulkan require `/dev/dri`
device passthrough. The `linux/arm/v7` image is CPU-only for this slice.

ADR: [0008](../adr/0008-ffmpeg-8-1-runtime-and-multi-arch-images.md)

Current version and option contract:
[0063](../adr/0063-ffmpeg-9-runtime-and-profile-options.md)

## FFmpeg 9 frame synchronization and NVENC profile options

ErsatzTV emits the removed `-vsync` option and represents NVENC low-latency
choices as combined preset aliases. ErsatzRS targets FFmpeg 9, emits
`-fps_mode`, and stores NVENC preset and tune independently. Legacy `llhp` and
`llhq` profiles are migrated and also translated at the playback boundary.
Future FFmpeg majors require an explicit compatibility review.

ADR: [0063](../adr/0063-ffmpeg-9-runtime-and-profile-options.md)

## Global subtitle language preferences

ErsatzTV has a global default audio language but requires subtitle language
preferences on each channel or schedule item. ErsatzRS adds optional global
default and fallback subtitle languages. Built-in playback uses item and
channel preferences first, then the global default, and tries the global
fallback before selecting no subtitle. With both settings unset, existing
unfiltered subtitle selection is unchanged.

ADR: [0052](../adr/0052-global-subtitle-language-preferences.md)

## Collapsed initial schema

ErsatzRS starts from one initial sqlx schema based on the final ErsatzTV model
instead of porting every historic EF migration.

ADR: [0004](../adr/0004-collapsed-initial-schema.md)

## sqlx instead of EF Core

ErsatzRS uses explicit SQL through sqlx. ADR 0006 records the original backend
choice and its historical optional-MySQL context; ADR 0080 now makes SQLite the
sole supported backend.

ADR: [0006](../adr/0006-sqlx-over-sea-orm.md)

Current database ADR: [0080](../adr/0080-standardize-on-sqlite.md)

## SQLite instead of MySQL or MariaDB parity

ErsatzTV supports client-server MySQL deployments. ErsatzRS is a single-host
media server and standardizes on SQLite so every migration, health check, and
release path receives the same proof. The web host and scanner can share one
local database file, but active-active servers and network filesystems are not
supported. SQLite-only binaries reject MySQL/MariaDB URLs explicitly. The
maintainer confirmed that no user deployment used the retired optional
backend, so no operator conversion procedure is required.

ADR: [0080](../adr/0080-standardize-on-sqlite.md)

## SQL-backed search without Elasticsearch

ErsatzRS keeps search in process and SQL-backed for the parity target. The core
search parser/evaluator preserves the Lucene-style behavior needed by
scheduling, smart collections, and admin search, but ErsatzRS does not port
ErsatzTV's experimental Elasticsearch backend.

ADR: [0009](../adr/0009-sql-backed-search-and-no-elasticsearch.md)

## Dedicated smart collection composition

ErsatzTV saves a search as a smart collection through a modal on `/search` and
later exposes only the collection name in its editor. ErsatzRS keeps global
search focused on results and common shallow filters, then carries the same
canonical query into a dedicated smart-collection composer. The composer uses
ALL/ANY/NONE group cards for ordinary queries and a focused child-group view
only when the query is genuinely nested. Search, scheduling, and persisted
smart collections continue to share one canonical query contract.

ErsatzRS also lets operators keep named advanced-query drafts for later recall
and modification. These saved searches are separate from smart collections and
therefore do not refresh membership or playouts until the operator explicitly
saves a smart collection.

ADR: [0083](../adr/0083-separate-search-discovery-from-smart-collection-composition.md)

## Collection and playlist item playback overrides

ErsatzTV stores preferred audio and subtitle settings on channels, program
schedule items, and generated playout items, but not on `CollectionItem` or
`PlaylistItem`. ErsatzRS adds optional playback override columns to those rows so
an admin can save a movie in a reusable collection or playlist with a specific
named audio track, such as commentary.

ADR: [0048](../adr/0048-collection-item-playback-overrides.md)

## Direct Remote Stream pipelines and per-card playlist actions

ErsatzTV exposes script producers through an internal loopback HTTP endpoint.
ErsatzRS connects producer stdout directly to the managed FFmpeg or ffprobe
stdin so producer ownership, cancellation, and error handling remain in one
process lifecycle. Provider processes are selected by an installed add-on
identity; raw command strings in Remote Stream YAML are no longer accepted.

The Remote Streams card menu also exposes Add To Playlist directly. ErsatzTV's
pinned list offers only the per-card Add To Collection action even though its
shared collection type already defines Remote Stream playlist entries.

ADR: [0057](../adr/0057-direct-remote-stream-pipelines-and-playlist-actions.md)

Live HLS delivery can additionally request one provider-neutral 1080p-to-720p
quality fallback from a v2 add-on after measured under-delivery. A verified
fallback expires after 24 hours so the host periodically retries full quality;
provider-specific rendition selection remains in the add-on.

Adaptive delivery ADR:
[0084](../adr/0084-adapt-live-addon-quality-after-hls-under-delivery.md)

## Managed Remote Stream playlists

ErsatzTV supports one YAML definition per Remote Stream but has no contract for
enumerating an upstream series or playlist. ErsatzRS recognizes distinct
playlist manifests, executes only installed and enabled immutable add-ons with the
versioned list/play capabilities, owns generated definitions through a
versioned sidecar, and can maintain an ordered read-only playlist through an
explicit source marker. Playback resolves media URLs only when an item plays.

ADR: [0065](../adr/0065-managed-remote-stream-playlists.md)

## Local repository-backed add-ons

ErsatzTV has no repository-backed extension lifecycle. ErsatzRS uses detached
operator-managed Git checkouts or complete offline repository bundles,
immutable installed snapshots, manifest-rendered settings and panels, and
out-of-process capability calls. This replaces the earlier raw Remote Stream
script and named extractor configuration without introducing a native plugin
ABI or making ErsatzRS own Git credentials.

ADRs: [0066](../adr/0066-repository-backed-add-ons.md),
[0081](../adr/0081-use-local-addon-repositories.md)

## Provider lists through add-ons

ErsatzTV owns Trakt lists and their HTTP client directly in the host. ErsatzRS
uses one provider-neutral list contract: the host retains local matching,
refresh state, search, and generated playlists, while repository-installed
add-ons own provider access and configuration. The forward migration removes
the legacy Trakt tables and data rather than importing them into the new schema.

ADR: [0067](../adr/0067-move-provider-lists-into-addons.md)

## Selectable chapters for remote episodes

ErsatzTV stores provider chapters on media versions but does not turn
operator-authored markers for one remote episode into independently selectable
media. ErsatzRS retains the full episode and materializes each validated marker
as a child Remote Stream with whole-second playback bounds. URL recognition
and provider access belong to add-ons, not a provider-specific host adapter.
The original Schatkamer integration is historical: ADR 0092 retired its
official package while retaining these provider-neutral chapter contracts.

ADR: [0070](../adr/0070-schatkamer-url-sources-and-chapter-fragments.md)

Retirement: [0092](../adr/0092-retire-official-beeld-en-geluid-addon.md)

## Leptos instead of Blazor

ErsatzRS uses Leptos for the admin UI because the project is Rust-native.

ADR: [0002](../adr/0002-ui-framework-leptos.md)

## Platform-owned automatic startup

Windows automatic startup matches ErsatzTV's per-user login behavior while
registering the ErsatzRS tray launcher, so the notification-area lifecycle and
graceful **Exit** action remain available. The live HKCU registration is the
source of truth instead of a database flag.

Linux portable archives document the same service-manager ownership pattern as
Jellyfin packages, but do not let the web process install or enable privileged
systemd configuration. Operators install the documented unit explicitly.

ADR: [0059](../adr/0059-platform-owned-automatic-startup.md)

## Conservative local television identity

ErsatzTV matches local shows by title/year with an episode-path recovery
fallback. ErsatzRS retains that baseline but prefers exclusive top-level-folder
provenance and exact normalized NFO provider GUIDs, and it does not merge two
separate no-year/no-GUID folders by title alone. Full scans transactionally
split older collisions while preserving the largest hierarchy's existing ID
and references.

ADR: [0060](../adr/0060-local-television-folder-identity.md)

## Aggregate EPG and browser-compatible channel preview

ErsatzTV exposes channel preview only as a modal. ErsatzRS retains and improves
that quick workflow while adding `/channels/:id/watch` for a bookmarkable full
player and `/epg` for an aggregate, multi-channel lane guide. Both player
surfaces remain click-to-play and share one browser lifecycle. Administration
preview uses a separately registered H.264 eight-bit/AAC derivative so
Chromium and Firefox can decode it while normal IPTV/HLS continues to use the
persisted channel profile.

ADR: [0053](../adr/0053-dedicated-channel-watch-route-and-reusable-preview-modal.md)

Follow-up ADR:
[0054](../adr/0054-aggregate-epg-preview-and-isolated-browser-preview-pipeline.md)

## minijinja instead of Scriban for XMLTV channel-guide templates

ErsatzTV lets administrators override its bundled per-kind Scriban
(`.sbntxt`) XMLTV templates. ErsatzRS ports the same override-folder pattern
onto `minijinja` (Jinja2 syntax) since no Scriban-equivalent crate exists in
the Rust ecosystem, and follows this codebase's existing
`music_video_credits` bundled-template convention (defaults compiled into
the binary, no extract-to-disk startup step) rather than ErsatzTV's
`ResourceExtractorService`.

The bundled output also favors useful guide metadata over two upstream
omissions: movie icons fall back to thumbnail artwork when no poster exists,
and Remote Stream genres are emitted as `<category>` elements. ErsatzTV
already supplies those genres to custom templates but does not render them in
its bundled default.

ADR: [0058](../adr/0058-minijinja-xmltv-channel-guide-templates.md)

## Plain async handlers instead of MediatR

ErsatzRS uses plain async use-case handlers and constructor-injected traits instead
of recreating MediatR.

ADR: [0051](../adr/0051-application-boundary-and-composition-root.md)

## Cue-aware burned-subtitle seek rebase

ErsatzTV re-bases burned text-subtitle (SRT/ASS/WebVTT) cues for each HLS
work-ahead chunk restart via an ffmpeg `-ss`-seeked stream copy, which
silently drops any cue already displaying when the seek point lands mid-cue.
ErsatzRS instead normalizes local or HTTP(S) UTF-8/UTF-16 sources, rewrites
their cue timestamps directly, and clamps a straddling cue's start to the new
chunk's zero instead of dropping it, so the cue keeps showing for its
remaining visible duration. Inputs with unsupported syntax or encodings retain
the previous FFmpeg seek-and-copy compatibility path.

ADR: [0061](../adr/0061-cue-aware-subtitle-seek-rebase.md)
