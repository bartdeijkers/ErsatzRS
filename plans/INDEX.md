# Future implementation plans

The authoritative work queue is [structured progress](../docs/progress/README.md):
use `cargo xtask progress next` and `cargo xtask progress milestones --runnable`.
Milestone TOMLs own acceptance, evidence, blockers and delivery history; parity
TOMLs own feature status and debt. Decisions belong in ADRs.

Keep a standalone plan only for future implementation detail that does not fit
comfortably in its TOML record. Every milestone status may omit `plan`; when
present the link must resolve to an existing file here. Transfer unique history
and evidence before pruning a completed or superseded plan. Do not infer
acceptance from implementation notes or from the presence of a release.

## Current corrective and acceptance work

- [Automatic add-on publication](automatic-addon-publication.md) — AMM-P-01.
- [Windows candidate hardening](windows-beta-release-hardening.md) — remaining package and release acceptance.

## Future feature and engineering detail

These plans include proposals and deferred work, not blanket implementation approval.

- [Stitch admin design rollout](stitch-admin-design.md) — apply the revised visual language to twelve admin views while preserving existing tasks, routes, server-rendered forms and playback.
- [Full CI performance](full-ci-performance.md) — measured browser, build and runtime bottlenecks, staged trials and full-run verification.

- [Domain-scoped PR CI](domain-scoped-pr-ci.md) — rolled out through PR #121 and verified with full CI. The ten-PR cohort missed the 15–30 minute target (milestone `dci`); the maintainer-requested follow-up selects browser specs per admin page and moves the full run to weekly (section 12, milestone `dci-browser-evidence`, complete 2026-12-01); server functions without a reviewed area and the application shell are narrowed in section 13.
- [Local replacement workflow](addon-list-replacement-ux.md) — discovery, suggestions and reverse assignment; bulk matching remains a product choice.
- [Teletext](teletext-support.md) — Phase 9: independently accept the complete Level 1/1.5 engine and shared gates, retaining implemented Level 2.5 as experimental with remaining enhanced acceptance Deferred until a new maintainer task; then one NOS TV-guide 200–299-inspired addon in ErsatzRS-Addons. Generic TTI/metadata, profiles/themes/zones and shared admin/Lua remain required; QTeletextMaker is optional (ADRs 0120/0122/0123).
- [Channel teletext Page atlas](teletext-redesign/atlas.html) is the locked design for the channel editor. Verify the reference from its directory with `sha256sum -c DESIGN-LOCK.sha256`.
- [Video jukebox](application-layer-and-video-jukebox.md) — Phase 10 complete. Milestones p10a-01 through p10b-04 retain the acceptance evidence, including configurable request cooldowns.
- [Official add-on distribution and Sources design](official-addon-distribution.md) — OAD-01 through OAD-03 completed catalog distribution, refresh and Sources administration. The maintainer withdrew OAD-04.
- [Upstream catch-up](upstream-catch-up.md) — UCU-13–15 through fixed v26.12.0, ordered pending ledger and explicit Native-engine preservation; original triage remains in [the seed plan](ErsatzRS_catchup.md).
- [Hardware residue](phase-8-hardware-residue.md) — deferred hardware-dependent proof and Vulkan decision.
- [Prebuilt Docker images](docker-prebuilt-binary-images.md) — assemble release images from native artifacts.
- [Persistent Docker cache](docker-persistent-build-cache.md) — retain BuildKit work between attempts.
- [Sequential platform publishing](docker-sequential-platform-publishing.md) — per-platform images followed by manifest assembly.
- [Web server/WASM split](web-server-wasm-crate-split.md) — separate native server and hydration build roles.

## Navigation

The [Channel Packages source map](channel-packages.md) accompanies the
completed Phase 11 milestones under [ADR 0152](../docs/adr/0152-channel-packages.md).

Reusable design material lives in the
[UI reference](../docs/reference/ui/README.md), not in this directory.
The [contribution contract](../CONTRIBUTING.md),
[architecture](../ARCHITECTURE.md), [ADRs](../docs/adr/README.md), and
[documentation contribution guide](../docs/CONTRIBUTING.md) own project policy.
