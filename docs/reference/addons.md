# Add-on platform reference

The local-source add-on host is implemented in the current source tree.
Repositories are acquired through operator-managed Git checkouts or complete
offline bundles; existing beta archives do not gain add-on support
retroactively.

## Supported capabilities

| Capability | Host behavior |
|---|---|
| `addon.check.v1` | Required for every executable package; reports readiness. |
| `tool.update.v1` | Runs permission-reviewed native-tool self-update with bounded version evidence; manifest v6 is required. |
| `remote-stream.list.v1` | Enumerates bounded Remote Stream playlist entries. |
| `remote-stream.list.v2` | Adds stable provider identity, availability, content kind, and rich sidecar metadata. |
| `remote-stream.list.v3` | Adds duration, artwork, and structured fragment parent/bounds fields. |
| `remote-stream.list.v4` | Adds provider-neutral `unknown`, `finite`, or `live` playback behavior. |
| `remote-stream.item.v1` | Enriches only retained full entries after host selection. |
| `remote-stream.item.v2` | Adds bounded provider-supplied timestamp/title chapter text. |
| `remote-stream.play.v1` | Produces media bytes for one Remote Stream URL. |
| `media-list.list.v1` | Enumerates a bounded provider list for local matching and optional playlist generation. |
| `media-list.list.v2` | Adds explicit item availability and provider-owned content classification. |
| `media-list.list.v3` | Adds duration, artwork, and structured fragment parent/bounds fields. |
| `media-list.list.v4` | Adds one strict rich metadata document for list/item review, song and image classification, and explicit primary/extra collection roles. |
| `media-list.list.v5` | Adds provider-neutral Remote Stream liveness without changing non-Remote-Stream records. |
| `media-list.list.v6` | Adds typed provider-neutral authentication, restriction, and unavailable reasons for item-scoped publication decisions. |
| `media-list.import.v1` | Pages overview discovery into durable host checkpoints and enriches exactly one committed item per bounded invocation. A package also declares the `media-list.list.vN` record schema it emits. |
| `media-list.options.v1` | Declares bounded, localized Boolean and enum list/item options for host validation, inheritance, persistence, and publication snapshots. It is declarative and cannot be invoked. |
| `teletext.pages.v1` | Produces unpublished base page drafts from the host's bounded read-only programme guide. |
| `teletext.pages.v2` | Adds authored declarations while retaining the base page model; enhanced-only support is experimental. |
| `teletext.pages.v3` | Retains the v2 service and adds versioned template/theme, editable-zone and dynamic-field metadata. |
| `jukebox.teletext-catalog.v1` | Adds the selected channel’s public jukebox codes and titles to its v3 page producer request. |
| `jukebox.viewer.v1` | Assigns stable codes and viewer text for a published jukebox collection. |
| `declarative-panel.v1` | Renders host-owned text, status, key/value, and link blocks. |

The host invokes supported capability versions. Viewer pages run on a host-owned
route. External jukebox adapters use the scoped management-listener request
and event endpoints. [Jukebox reference](video-jukebox-api.md)
Teletext production uses a separately bounded host invocation, selected channel
profiles and complete page validation. A successful response grants neither
publication authority nor a new package activation. Stream and preview use the
same accepted model; import remains a concept until explicit publication.

## Reference set

- [Package manifest, layout, permissions, and limits](addon-packages.md)
- [Local checkout, offline bundle, scan, and update contract](addon-repositories.md)
- [Invocation, environment, persistence, and lifecycle](addon-runtime.md)
- [Add-on media-list NDJSON contract](addon-media-lists.md)
- [Remote Stream playlist and NDJSON contracts](remote-stream-playlist-manifests.md)
