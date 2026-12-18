# ADR 0151: Retain add-on list option schemas by digest

## Status

Proposed

## Implementation

Implemented (migration 202612180728, 2026-12-18).

## Context

An add-on can extend its options while keeping the same capability ID.
The original unique index prevents registration of the second definition.
Replacing the original definition would change how existing drafts and
published lists interpret their sparse overrides and inherited defaults.

## Decision

Key each immutable definition by add-on ID, capability ID and schema digest.
Keep existing row IDs and foreign keys. A new list uses the installed
declaration. Reading or refreshing an existing list leaves its binding intact.
An explicit option save or admitted publication can bind a compatible
extension to the draft after rechecking the installed declaration in the
write transaction. Keep the original list and item overrides. Undo restores
the edited values within the adopted version.

Permit presentation changes, additional enum choices and new keys. Retain
every existing key, type, scope, applicability, target operation, default,
preparation requirement and enum value. A conflict leaves the draft unchanged.
Published revisions retain their original definitions. Never send new
defaults to an operation on behalf of an old publication.

## Consequences

The store keeps one row per distinct definition even across reinstalls.
Incompatible updates require a compatible package or an explicit future
conversion. The migration changes only an index and preserves existing data.

## Alternatives Considered

- Replacing a definition in place would reinterpret historical publications.
- Requiring a new major capability for every label change would prevent
  compatible package upgrades.

## References

- [ADR 0085](0085-broaden-addon-list-lifecycle-and-provider-options.md)
- [Option editor](../../crates/ersatzrs-app/src/addon_media_list_options.rs)
