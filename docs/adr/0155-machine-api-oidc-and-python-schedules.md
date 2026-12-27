# ADR 0155: General API, optional OIDC and operator-owned Python schedules

## Status

Proposed

## Implementation

Implemented in the management host, application commands and scripted scheduling driver.

## Context

The maintainer requested all 19 operations in ErsatzTV's general OpenAPI
document, built-in browser sign-in and Python scripted playouts. ADR 0103
separates browser and machine authentication. Existing Lua playouts and
anonymous IPTV access must continue to work.

## Decision

Keep the ErsatzRS machine key and management listener boundary. Use existing
application commands for scan and playout work. Release idle SQLite caches
for the memory endpoint because Rust has no managed garbage collector.
Enable browser OIDC by explicit configuration. Run only operator-installed
Python schedules with a build-local interface to the existing scheduling
engine. Preserve Lua as the default.

This supersedes only the proxy-only login decision in ADR 0103. A fixed
public origin binds the callback and unsafe browser requests to a configured
HTTPS deployment. Authorization code exchange uses PKCE, a browser-bound
single-use state and nonce. Use the existing HTTP stack and `jsonwebtoken`
with a provider-bound verification algorithm. The evaluated `openidconnect`
release brings back chrono (ADR 0138) and an RSA version rejected by the
workspace audit.

Python runs in a separate process with build-local pipes. The supplied
`etv_client` adapter calls the same scheduling primitives as Lua, without an
HTTP listener, network credential or second timeline implementation. Limit
script selection to a canonical operator-owned root. This is a trust boundary
for file selection, not isolation from the operating system.

## Source map

ErsatzTV v26.17.0, `5af9a8265a10c4eed60f5bdba1c2bfc883cba1ac`.

- `ErsatzTV/Controllers/Api` and `ErsatzTV/wwwroot/openapi/v1.json` define
  routes and request models. Channel Mapper, GetPlayoutIdByChannelNumber,
  QueueLibraryScanByLibraryId, QueueShowScanByLibraryId, GetResolutionByName
  and ReleaseMemory map to web handlers, application commands and repository
  queries. Session stop uses the normal worker registry.
- `ErsatzTV/Startup.cs`, `OidcHelper.cs`, `AccountController.cs` and
  ConditionalUiAuthorizeFilter map to the host's management router.
- `ErsatzTV/Pages/ScriptedPlayoutEditor.razor`, ScriptedPlayoutBuilder,
  ScriptedScheduleController and `scripts/scripted-schedules/entrypoint.py`
  map to the existing command field, resolver, timeline and checkpoint path.

## Consequences

A configured identity provider and trusted local interpreter are optional
operator dependencies. Neither machine credentials nor OIDC credentials
belong in scheduling scripts.

## Alternatives considered

Exposing browser forms as a machine API would couple integrations to the UI.
A second scheduling engine would duplicate timeline and checkpoint logic.

## References

- [Machine API policy](0103-separate-machine-api-from-browser-actions.md)
- [Pinned source](../automation/parity-baseline.md)
