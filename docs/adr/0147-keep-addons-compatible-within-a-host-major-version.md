# ADR 0147: Keep add-ons compatible within a host major version

## Status

Accepted 2026-12-08. The maintainer decided that ErsatzRS releases within major
version 1 always stay backward compatible with add-ons; breaking changes for
add-ons are allowed again only in version 2.

## Implementation

Implemented (2026-12-08) — official add-on manifests end their host range at
`<2.0.0`, and an add-on repository test guards that bound.

## Context

Until ErsatzRS 1.4.0, every host minor release was paired with an official
add-on release that raised each manifest upper bound by one minor (`<1.3.0`,
`<1.4.0`, `<1.5.0`). Operators therefore had to update their add-ons before
each host upgrade, and every host release waited on an add-on repository
release. The host matches `host_version` as a SemVer requirement against its
own version, so a minor cap rejected add-ons that still worked.

## Decision

Within a host major version, ErsatzRS keeps the add-on contract backward
compatible: manifest schemas, capability versions, wire records, launcher
behavior, settings and permissions that a 1.x host accepts stay accepted by
every later 1.x host. New behavior arrives as new optional fields, new manifest
schema versions or new versioned capabilities; existing ones keep their meaning.

Official add-ons therefore declare `host_version = ">=<minimum>, <2.0.0"`. The
lower bound stays the first host that provides what the add-on uses. A host
release no longer requires an add-on release. Only ErsatzRS 2.0 may remove or
change an add-on contract; add-ons then raise their upper bound after they are
verified against that major.

## Consequences

- Operators update an add-on once to the uncapped package; later 1.x host
  upgrades no longer require updating add-ons first.
- A host change that would break an installed 1.x add-on is a release blocker,
  not an add-on update. Contract removals wait for 2.0 or remain as
  compatibility paths until then.
- Packages published before this decision keep their minor caps; operators
  replace them by installing the uncapped versions.
- The bundled official repository snapshot under `assets/official-addons/`
  refreshes to the first add-on release with the uncapped ranges.

## Alternatives Considered

- Keep the per-minor caps: rejected, because every host release then needs an
  add-on release and an operator update for unchanged add-ons.
- Accept any host version (`*`): rejected, because a 2.0 host may break
  add-ons and should not run them unverified.

## References

- [Add-on packages](../reference/addon-packages.md)
- [Publish a release](../how-to/publish-release.md)
- [ADR 0066](0066-repository-backed-add-ons.md)
- [ADR 0118](0118-bundle-and-refresh-official-addon-repository.md)
