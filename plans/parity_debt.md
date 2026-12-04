# Parity-debt work plan

Use this plan when resuming parity-debt work on `origin/main`. Deliver one
independently verified slice per PR until each actionable item is resolved or
its remaining prerequisite has a recorded closure condition.

## Select the next slice

Read the target branch's `AGENTS.md`, `CONTRIBUTING.md`, `STYLE.md`,
`PORTING.md`, `TEST.md` and `BUILD.md`. In a checkout based on the target
revision, use `cargo xtask progress next` and `cargo xtask progress gaps`
alongside the following records.

1. Open the existing A/B/C completion list in
   [the phase record](../docs/progress/phase.toml). Use its ordering and the
   current task scope. For each bucket A candidate, check the owning
   `docs/progress/parity/*.toml` entry for `resolved`, completed components,
   remaining work and required evidence. Select one open component that can
   proceed now. Update the existing records as its disposition changes.
   Bucket B records external prerequisites. Bucket C records maintainer
   deferrals. For example, PR153 resolved
   `addon-ytdlp-needs-auth-despite-cookies`, and the remaining
   `teletext-admin-recovery-flow` proof is in bucket B pending native Windows
   access. Earlier placement in the list does not reopen either item.
2. Before evaluating a debt item against ErsatzTV, read the **Pinned commit**
   from the target branch's [Pin table](../docs/automation/parity-baseline.md#pin).
   Verify that `git -C "$ERSATZTV_SRC" rev-parse HEAD` equals that full SHA.
   If they differ, use a clean checkout at the pinned revision, point
   `ERSATZTV_SRC` at it and verify again before reading the C# source. If the
   pin is unavailable, record that prerequisite and defer the comparison.
   Use only behavior present at the verified pin for ordinary parity work.
3. For `teletext-custom-pages-broadcast`, use the component checklist in the
   [teletext parity record](../docs/progress/parity/teletext-support.toml).
   Dynamic refresh (3b), Lua/Scripted intervals (3c) and subpage cycle timing
   have accepted component evidence. When this backlog is in scope, carry
   uploaded FastLinks into broadcast output, then complete part 4 before the
   remaining evidence packages. Part 4 requires an engine-rendered Level 1
   preview and import of applicable T42/EP1 X/26 and X/28 packets. Applicable
   Level 1.5 X/26 remains mandatory under the enhanced-only deferral. Part 3d
   requires native publication and an independently decoded stream with a
   refreshed custom page alongside TV-guide pages. Part 5 requires both no-JS
   and hydrated Playwright flows for the updated teletext specs, upload, field
   links and channel linking. Recheck each component's current disposition
   before starting it.

## Slice rules

- One debt item per PR, or one numbered sub-part of an item. Touch one domain
  where you can, so domain-scoped PR CI selects as little as possible. Do not
  mix a refactor with a behaviour change. Aim for small diffs, roughly 400
  lines or fewer excluding snapshots and fixtures.
- Before coding, write in the PR description: the debt id, the user-visible
  outcome, explicit exclusions, the smallest change, and a testable stopping
  condition.
- Each PR contains:
  - the change
  - focused tests (insta snapshots for FFmpeg argv)
  - a CHANGELOG [Unreleased] entry when the change is user-visible
  - every admin locale for any UI text
  - a health-check update when runtime or persisted state changes
  - the parity toml update: mark the item resolved, or narrow it to the exact
    remaining part
  - `cargo xtask progress check`
- Verification: `cargo xtask affected-checks`, then the smallest relevant
  `./run.sh test -p <crate> <filter>` and Clippy for the touched crates.
  Run `cargo xtask smoke` for playback-sensitive changes. Before claiming
  playback correctness, also run the required manual
  `scripts/e2e/tsduck-playback-gate.sh gate`, including for repairs that
  preserve the intended output, such as remote-stream EOF handling. Run
  Playwright for browser-visible changes. Keep full closeout out of the
  inner loop.
- Branch from current origin/main. Open the PR as a draft, mark it ready once
  local checks pass, and wait for required CI ok on the exact head before
  asking for a merge. Do not merge, push to main, or tag releases yourself
  unless explicitly authorized. Commit only what the slice needs.
- Cross-review: have Codex review each diff before reporting it done. Tag
  findings P1 (must-fix) or P2 (should-fix); fix P1 before ready, and record
  P2 as follow-up debt if it is out of scope.
- Never weaken an acceptance requirement or delete a debt entry to close it.
  An item closes only with evidence; otherwise narrow it with the remaining
  part stated.

## Stopping condition

- Every bucket A item is resolved on origin/main through merged PRs, or
  narrowed to a remainder that is explicitly moved to bucket B or C with a
  recorded reason.
- Bucket B and C items each carry an exact closure condition and are
  untouched otherwise.
- Temporary branches and worktrees from finished slices are removed per the
  Cleanup rules.
- Report per checkpoint using the Delivered / Evidence / Remaining blocker /
  Scope change format, leading with the debt ids closed.
