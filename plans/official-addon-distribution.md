# Official add-on distribution and Sources design

## Status and ownership

Phase 9 teletext (`p9b-02`) and Phase 10 video jukebox (`p10b-02`)
are complete. OAD-01 through OAD-03 are complete. OAD-04 started on 2026-12-02. Milestones `oad-01` through
`oad-04` in [structured progress](../docs/progress/milestones.toml) own the
acceptance criteria and evidence. [ADR 0118](../docs/adr/0118-bundle-and-refresh-official-addon-repository.md)
owns the product decisions.

The [HTML/CSS design artifact v0.1](../docs/reference/ui/design-artifacts/addon-sources/LOCK.md)
was explicitly locked by the maintainer on 2026-10-09. Further refinements may
proceed as new revisions while other phases are implemented; preserve v0.1.
Design work does not make an implementation milestone In progress. Do not
publish this behavior as current user documentation before delivery.

## User outcome

An operator starts ErsatzRS with the official repository already available,
receives refreshed official offers without repeated uploads, can disable
automatic repository updates, and can still install an unknown-source add-on
or repository ZIP. Technical Git/storage details do not obstruct those tasks.

## Baseline reviewed on 2026-12-02

- Startup scans local checkouts with Unknown sources enabled. Both uploading a
  bundle and installing an offer currently pass through the unknown-source gate.
  Official installation therefore needs application-owned provenance throughout
  discovery and installation. Keep the saved opt-out separate from ownership
  of the repository ID: after removal an operator must still be able to
  import a newer offline ZIP from the same publisher under Unknown sources.
  A link to an unavailable source must never pick another source implicitly.
  See `host/bootstrap.rs` in the web crate and `crates/ersatzrs-infra/src/addons.rs`.
- Reuse the existing ZIP validation, immutable installed snapshots, explicit
  legacy package adoption and source-removal preservation tests. Whole-source
  adoption, durable first-run identity and coordination between filesystem
  promotion and database writes still need coverage. The legacy JSON catalog
  client uses a different format from the published repository ZIP.
- The Sources page already shows source kind, local scan time, errors, upload
  feedback and a Browse action after repository import. It still has two
  JavaScript-only file pickers, a checkout path shown as code and different
  removal confirmation behavior for native and hydrated forms. Update the
  assertions in `tests/e2e/addons.spec.ts` that require the old interactions.
- The stable [v0.13.2 repository ZIP](https://github.com/bartdeijkers/ErsatzRS-addons/releases/tag/v0.13.2)
  is publicly downloadable. GitHub supplies its digest as release asset metadata.
  The four manifests admit host 1.4.0 and exclude 1.5.0. The tag contains
  the repository license separately. The two merged jukebox add-ons await a
  later add-ons release. Repeat compatibility checks when the host version changes.
- The native release paths (including Windows recovery) and the main Docker
  release image already ship `assets/` beside the executable. The alternative
  `docker/Dockerfile` runtime stored the catalog under `/app/assets` and also
  needs the official snapshot under the executable directory. Carry the
  exact published ZIP (about 1 MiB), its identity and tag-matched license
  under `assets/official-addons/`. This reuses the ordinary offline packaging
  path. Each bundle update adds a binary revision to Git. Keep the expected
  digest in host-owned metadata so changes in a writable profile cannot grant
  official trust. OAD-04 records the four-target packaging and runtime evidence.
- The current detail page already separates browsing, reviewing permissions,
  installing and enabling. Use the selected offer's permissions for install or
  update, and the installed manifest's permissions for enablement. The existing
  install command takes the repository and add-on IDs and resolves the revision
  after submission. A background refresh can otherwise change what the operator
  approved. Carry the reviewed offer fingerprint through confirmation and the
  final storage write. Show stale review as a recoverable change in the offer.
- The managed Next downloader demonstrates size and time limits. The FFmpeg
  release client already understands GitHub asset digests. Both acquire
  executables; the official catalog must refresh only offers. Local maintenance
  already coalesces startup/daily work and uses expiring, owner-fenced claims
  (`addon_tool_maintenance.rs`). Reuse the applicable HTTP and coordination
  behavior while keeping tool and catalog policy independent. Add source
  freshness to the existing add-on Health projection.
- The channel editor and teletext element editor already use native multipart
  forms, and both add-on import endpoints already parse multipart. Use one
  native form. Detect and validate the ZIP before any installation: routing
  straight to the existing individual-package upload would install it before
  the v0.1 review step. Bind confirmation to the reviewed bytes. Reuse the current
  Sources import feedback, permission review on the package details page and
  the native disclosure primitive for Advanced Git. As on the jukebox forms,
  render the localized result on the destination after a POST redirect. Existing browser coverage for
  source removal proves that installed packages survive. Its single-click
  no-JavaScript expectation must change to exercise the required confirmation
  and cancellation instead.

## Implementation sequence

| Milestone | Work boundary | Depends on |
|---|---|---|
| `oad-01` | Compatible bundled source, provenance, first-run defaults and existing-profile adoption | `p9b-02`, `p10b-02` |
| `oad-02` | Persisted automatic repository update policy and bounded refresh | `oad-01` |
| `oad-03` | Implement locked Sources v0.1, localized UI and preserved ZIP/Git workflows | `oad-02` |
| `oad-04` | Integrated packages, migration, failure recovery and preservation proof | `oad-03` |

### OAD-01: Bundle and initialize

1. Revalidate public distribution, release assets, manifest host-version ranges,
   per-RID entrypoints and external tool requirements at the completed Phase 10
   baseline. Select a compatible stable bundle by exact version and digest.
2. Stage the same tested repository snapshot and notices into every supported
   native package and relevant Docker image. Keep the add-ons repository
   independent; do not vendor its mutable working tree into runtime execution.
3. Introduce an application-owned official-source identity/provenance path using
   existing validation and storage. Uploaded content cannot grant itself trust.
4. Initialize through profile-owned writable storage. Distinguish a new profile
   from an existing profile with newly absent fields. Seed the official source
   enabled and automatic updates On once, retaining later choices and contents.
5. Specify existing-profile adoption before migration code: no ID collision,
   replacement of operator checkouts, settings loss, downgrade or silent trust
   promotion. Keep explicit source removal/disablement durable across upgrades.

The current install paths intentionally refuse source changes and some duplicate
identities. Extend them deliberately for reviewed official adoption; do not
bypass these checks by rewriting IDs or toggling the global trust gate.

### OAD-02: Refresh published repository contents

Use the published repository bundle and the smallest suitable existing HTTP,
validation and background-work capabilities. A remote Git checkout, private
credentials, general plugin marketplace and generic updater framework are out
of scope. Arbitrary third-party online repositories are not required here.

The host polls persisted eligibility after startup. Successful checks are due
daily, with one minute between manual checks. Failed checks back off for 5,
10 and 20 minutes plus jitter, then daily, respecting a longer publisher delay.
One attempt has a two-minute deadline and at most six downloads totalling
128 MiB.
Only published compatible stable releases are candidates by default.

Persist source policy, last attempt, last successful check, installed repository
identity and enough due/retry state for restart safety. Reuse existing bounded
workers and admission controls; serialize automatic, manual and import/adoption
operations for a source. Use validation and revision fencing before atomic
promotion; cancellation or process death must leave the last complete source
usable and allow bounded cleanup/recovery. Disabling automatic updates prevents
new scheduled work and fences a pending promotion; define cancellation behavior
for an already admitted manual check separately.

Keep source/catalog refresh, installed add-on upgrades, and native yt-dlp tool
updates separate. The toggle changes only repository refresh. Define an allowed
official origin/redirect policy and integrity/provenance verification; a checksum
downloaded beside an archive detects corruption but is not an independent
publisher signature. Do not label an unsigned source cryptographically verified.

Expose useful source errors and stale-check state through the existing Health
engine. A temporary network failure must not imply installed add-ons are broken,
block startup or interrupt playback. Automatic Off is intentional configuration,
not a warning by itself.

### OAD-03: Sources administration

Use the locked v0.1 artifact before production UI work. Reconcile it with any
shared-shell, component or localization changes delivered in Phases 9 and 10.

The design contract includes:

- An official-source region with visible availability, bundled/downloaded
  version, automatic-update toggle, last successful check and manual action.
- A visible Install from file region for both add-on and repository ZIPs, with
  local trust controls, contextual validation, pending/error/success states and
  a direct next action after a repository import.
- A subordinate manual Git region: labelled read-only server checkout path,
  copy affordance, clone/pull guidance and an accurately named Rescan action.
- Explicit source kind and freshness; zero known updates is not proof that an
  old offline bundle is current. Expand ambiguous enabled/installed counts.
- Remove source wording that explains installed packages/settings survive,
  with equivalent confirmation and cancellation in hydrated and no-JS flows.
- Readable helper text, visible focus, persistent labels, reachable actions,
  responsive reflow and every supported culture. Keep controls and announced
  states stable across hydration.

Locked v0.1 selects a single ZIP picker with validated package-type detection,
not a new manifest format or a reason to remove support for either ZIP kind.
Changing that interaction requires a new explicitly accepted design revision.
Add-on IDs, local paths and hashes belong in supporting details unless needed
to resolve a concrete conflict.

### OAD-04: Integrated acceptance

Execute the canonical milestone acceptance against exact package and bundle
identities. Reuse evidence that remains valid. Inspect all supported package
layouts and run platform-appropriate first-run/upgrade checks; record missing
native evidence explicitly rather than borrowing unrelated phase exceptions.
Test Docker with fresh/persistent profiles and read-only installation files.

Validate offline bootstrap, preserved opt-out after restart/application upgrade,
manual refresh, fault/cancellation recovery, source adoption and both ZIP kinds.
Prove a repository refresh leaves running package bytes, enablement, settings,
saved lists, publication and playback unchanged. Select ordinary smoke and any
playback-sensitive gates from the actual diff; do not waive the repository's
final closeout or packaged acceptance contracts.

For the playback-during-refresh trial, seed the isolated upgrade profile from
the published v0.13.0 ZIP (1,020,877 bytes, SHA-256
`c19f3e38db590b2f268481779167f0f94843f382272a1071ca199b8b3902f7bd`).
It includes yt-dlp 0.11.14. Start continuous playback before requesting a check
from Sources. Record the promoted catalog digest, generation and offer change
(v0.13.2 supplies yt-dlp 0.11.16), together with the decoded output across the
promotion on the same connection. The immutable installed package is measured
separately. Updating a last-check timestamp alone cannot demonstrate promotion.

## Design revision policy

The artifact README owns preview commands, review prompts and revision procedure;
LOCK.md pins the accepted v0.1 reference. Create further design drafts in a new
sibling artifact directory instead of changing locked files. Change
the ADR/milestone agreement only for an explicitly accepted scope decision.
Use an isolated worktree for simultaneous design and runtime coding, and merge
only the reviewed design paths; release publication requires separate authorization.

## Open decisions and exclusions

- No affirmative choice to preinstall/enable yt-dlp was recorded. The accepted
  baseline enables the repository only. Revisit executable defaults only if
  the maintainer explicitly requests them; package readiness is separate.
- Existing profiles adopt the bundled repository through a reviewed Sources action.
  The official updater uses the public GitHub releases API and digest-pinned assets.
- General third-party online catalogs, signing-key infrastructure, new native
  tool maintenance, automatic executable upgrades and a shell redesign are not
  part of this plan.
- Design draft approval, implementation completion, exact-SHA CI, native package
  acceptance and release publication remain distinct gates.

## Resume commands

```bash
cargo xtask progress milestones --id p9b-02 --full
cargo xtask progress milestones --id p10b-02 --full
cargo xtask progress milestones --feature official-addon-distribution
cargo xtask progress parity --feature official-addon-distribution --full
cargo xtask progress milestones --runnable
```

Use the first open OAD milestone and its recorded evidence to resume work.
