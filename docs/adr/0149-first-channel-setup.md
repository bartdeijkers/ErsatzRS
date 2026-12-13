# ADR 0149: Optional server setup and an empty lineup on first use

## Status

Proposed

## Implementation

Implemented (2026-12-13). The HomePage entry in the
[hydration register](../progress/hydration.toml) tracks the first-run trial.

## Context

ErsatzTV initializes an FFmpeg profile and channel 1. Its dashboard offers
health checks and release notes. The original ErsatzRS setup wizard used
that channel for a shuffled movie schedule. The maintainer wants operators
to choose how to configure the server and to create channels independently.

## Decision

Keep the default FFmpeg profile and omit the upstream channel insertion.
Never delete or change an existing channel during initialization. Add Channel
offers number 1 for an empty lineup and retains the standard channel defaults.

Offer optional setup on Home. Seed the prompt preference during initial
migration of an empty database, including scanner-first starts. Leave an
existing database without the preference alone, even when it has no playout.
Expose **Start setup** on Home for manual use on existing installations.
Opening the wizard leaves the current language and media configuration intact.
Keep the existing `pages.first_channel_setup` key for compatibility. Older
active sessions resume at the installation choice and paused sessions stay
paused. Operators can leave setup at any time to use the ordinary dashboard.

On Home, render the active step once inside an open native dialog. A small
Leptos island promotes the same element to a modal after the server-rendered
form arrives. Reserve its position before hydration. Focus starts at the
title unless the operator has already focused a field. Escape submits the
same pause action as **Set up later** and returns focus to **Resume setup**.
Clicking the backdrop leaves the form intact. Without JavaScript, the open
dialog remains in the normal page layout. Pausing, finishing and waiting
for a profile restart leave the dashboard free of a modal.

After language selection, offer three paths.

- **New install** first checks the profile location, then uses the local
  library editor fields, normal path validation and scan queue.
  Operators can add multiple libraries with separate media
  kinds and paths. The existing Emby, Jellyfin and Plex editors own sign-in,
  discovery, library selection and path mapping.
- **Import from ErsatzTV/Tunarr** reconnects media sources and links to the
  existing editor for compatible ErsatzTV graphics YAML. Full database import
  and automatic conversion of channels and schedules are outside this flow.
- **Restore/Repair Previous ErsatzRS install** provides offline recovery
  instructions and links to current server diagnostics. The running process
  never copies, replaces or repairs a database through this workflow.

Determine whether the default location exists before bootstrap creates it.
Offer an existing profile for reuse, or require separate explicit confirmation
to replace it with a new one and retain a backup. A new location may be an
absolute local directory or a portable path relative to the server executable.
Show the resolved location for review. Keep the original relative path when
saving the selection. Explicit startup overrides fix the profile in place.

Recheck the reviewed destination and its identity before saving. Apply a
switch or replacement only on the next normal restart under the profile lock.
Block further wizard submissions while the restart is pending. A new profile
starts at media selection in the language selected during setup. Reuse
preserves the existing profile's language and configuration.

Use in-order SSR with native POST forms. Reject cross-origin submissions.
Serialize setup submissions on the host and reject stale steps, language
selections or library lists. Redirect to Home on success. Return profile
reviews and invalid folder input in an
uncached page without putting paths in query strings.
Keep the selected step on the server and reload actual library and provider
records after each action. Setup never creates channels, schedules or playouts.

## Consequences

- Operators can pause and resume in another browser or after restarting the
  server. Going back or finishing preserves each saved library. A failed
  scan can be retried without saving the same library again.
- A failed or interrupted initial migration can omit the optional invitation.
  The standard configuration pages remain accessible.
- A first playable channel requires explicit creation. Tests that need a
  sample channel must create one in their own fixtures.

## Alternatives considered

- Showing a wizard whenever a server lacks a playout would interfere with
  installations being restored or intentionally managed by hand.
- Repeating provider authentication in the wizard would duplicate credential
  handling and the existing PIN and connection workflows.
- A separate client-side wizard would duplicate progress and validation.
  Native forms preserve the same actions when scripts are unavailable.

## References

- `$ERSATZTV_SRC/ErsatzTV/Pages/Index.razor`
- `$ERSATZTV_SRC/ErsatzTV.Infrastructure/Data/DbInitializer.cs:122`
- `$ERSATZTV_SRC/ErsatzTV/Pages/LocalLibraryEditor.razor`
- [Setup workflow](../../crates/ersatzrs-app/src/onboarding.rs)
- [Profile selection and activation](../../crates/ersatzrs-web/src/host/setup_profile.rs)
- [Startup configuration](../reference/configuration.md)
- [Build your first channel](../tutorials/getting-started.md)
- [Back up and restore](../how-to/back-up-and-restore.md)
