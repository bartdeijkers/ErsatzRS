# ADR 0148: Discover declared sidecars for an on-air media item

## Status

Accepted 2026-12-10

## Implementation

Implemented (local host and add-on source, 2026-12-10)

## Context

A fresh installation assigns new library IDs. Programme titles can identify several
editions. An add-on needs to locate companion files for the exact media item that
the guide captured. Teletext producers have no direct database connection.

## Decision

An add-on requests the versioned media sidecar capability and declares the filename
suffixes it reads alongside its existing media-read permission. The host resolves
the owning local library, media versions and adjacent regular files. It supplies
only the requested sidecar paths. File contents, interpretation and rendering belong
to the add-on. The generic resolver takes a media ID and declared suffixes.

The first consumer boundary is the captured segment in the bound output channel of
an admitted teletext v3 invocation. The host verifies the current occurrence and
half-open segment, scopes discovery to its local library and bounds the result.
The authorised paths are injected after package admission. A caller cannot provide
its own sidecar list. Checksums and databases from earlier installations play no role.

## Consequences

The ordinary scan and channel binding enable discovery, including for time-shifted
channels. A missing file can appear on the next capture. Multiple versions can
return multiple paths. The producer decides whether their contents agree. Earlier
packages keep their existing wire data. New suffix permissions become visible on
review and participate in permission expansion checks.

## Alternatives Considered

A portable lookup table or package access to the host database would put
installation-specific identity handling in each content producer.

## References

- [Add-on package contract](../reference/addon-packages.md)
- [Teletext host and producer boundaries](0121-teletext-pages-transport-and-addon-contract.md)
- [Add-on compatibility within a host major](0147-keep-addons-compatible-within-a-host-major-version.md)
