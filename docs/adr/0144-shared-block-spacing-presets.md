# ADR 0144: Link Block items to shared Smart Shuffle presets

## Status

Accepted on 2026-12-04.

## Implementation

Implemented (Block editor, Block scheduling repository and SmartShufflePreset migration, 2026-12-04).

## Context

Operators want to reuse a named set of spacing rules across blocks and edit it once.

## Decision

Store the existing Smart Shuffle policy under a unique editable name and a stable
database ID. A Block item may reference that ID. A scheduling build resolves the
current policy, and a Block copy retains the reference. Existing item-specific
and inherited rules continue to work. Preset updates check the editor revision
to prevent another operator's changes from being overwritten.

## Consequences

Editing a shared preset affects subsequent builds for its linked items. Existing
published airtime follows the ordinary Block refresh and preservation policy.
