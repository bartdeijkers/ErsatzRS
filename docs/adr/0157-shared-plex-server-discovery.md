# ADR 0157: Shared Plex server discovery

## Status

Proposed

## Implementation

Implemented (Plex discovery and inventory refresh, 2026-12-27)

## Context

Plex can return owned servers, servers shared with the signed-in account
and other resources in one inventory. ErsatzTV checks a nonblank environment
value to include shares. That would enable discovery even for `false`.
A shared server may also list the owner's LAN address before remote addresses.

## Decision

Read `ERS_ALLOW_SHARED_PLEX_SERVERS`. Accept `1` or
case-insensitive `true` after trimming. Other values keep discovery limited
to owned servers. Apply this policy to PIN sign-in and periodic account
refresh before reconciling the inventory. Keep the existing per-server tokens.

For a shared server with remote addresses, prefer direct connections
over relays and exclude the owner's LAN addresses. A private address
can identify a different device on the receiving network. Preserve
LAN-only shares, unlabelled lists and the order for owned servers.
Keep an active connection while it remains eligible. Select at most one
active row per server. Remove withdrawn addresses on a successful inventory
because Next can probe inactive connections.

Emby and Jellyfin use a server address and API key. Both upstream save
handlers verify the server before queuing synchronization. ErsatzRS also
loads the library inventory before saving. A failed background request
could otherwise leave the editor reporting success with no libraries.
Keep network requests outside the write transaction and commit the
server identity, address, credential and inventory together. Resolve
credentials by address first and allow global fallback for a single
server only.

## Consequences

Opting out takes effect on the next successful discovery after restart.
Missing servers retain their media and credentials. Scans and connectivity
polls pause until the source returns. This setting does not revoke Plex
access. Address order does not guarantee reachability.

Saving an Emby or Jellyfin connection requires permission to read the
server information and library list. Each request has a five-second
timeout and a 4 MiB response limit. Use a direct address without redirects.

## Alternatives considered

Treating any nonblank value as consent risks enabling shares by mistake.
Choosing the first address on every refresh could replace a working
connection when Plex reorders its list.

## References

- [Configuration reference](../reference/configuration.md#shared-plex-servers)
- [ErsatzTV SystemEnvironment](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Core/SystemEnvironment.cs)
- [SaveEmbySecretsHandler](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Application/Emby/Commands/SaveEmbySecretsHandler.cs)
- [SaveJellyfinSecretsHandler](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Application/Jellyfin/Commands/SaveJellyfinSecretsHandler.cs)
- [PlexTvApiClient](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Infrastructure/Plex/PlexTvApiClient.cs)
- [SynchronizePlexMediaSourcesHandler](https://github.com/ErsatzTV/legacy/blob/v26.17.0/ErsatzTV.Application/Plex/Commands/SynchronizePlexMediaSourcesHandler.cs)
