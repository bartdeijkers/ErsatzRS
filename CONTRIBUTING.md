# Contributing

ErsatzRS starts as a solo-maintainer project, but the repository is structured as a
future public open-source project from day one. Contributions should leave a
clear trail: what changed, why it changed, how it was tested, and whether it
changes the ErsatzTV parity contract.

## Ground Rules

- Use English for repository content.
- Keep changes small and reviewable.
- Preserve ErsatzTV behavior unless an ADR records a deliberate deviation.
- Prefer contracts already in this repository over ad hoc decisions.
- Do not introduce secrets, tokens, private media paths, or personal library data
  into source, fixtures, logs, snapshots, or documentation.
- Do not commit absolute filesystem paths from a maintainer's machine
  (`/home/<user>/...`, `/Users/<user>/...`, `C:\Users\...`). Use repo-relative
  paths for ErsatzRS, and the documented `$ERSATZTV_SRC` env var for upstream
  ErsatzTV source — see [PORTING.md](PORTING.md).

## Development Setup

Rust `1.100.1` is the minimum supported toolchain and is selected automatically
by the checked-in `rust-toolchain.toml`. The baseline setup is:

```bash
rustup show
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
./run.sh test-closeout
cargo deny check
```

FFmpeg 9.x is required at runtime because ErsatzRS uses `drawvg` and the
FFmpeg 9 output-option contract. Startup code must fail fast for older and
unverified future major versions.

For the edit loop, install cargo-nextest using its
[official prebuilt-binary instructions](https://nexte.st/docs/installation/pre-built-binaries/)
and use `./run.sh test -p <crate>` for focused/local tests. Agent command hooks
reject direct `cargo test` invocations so the runner choice cannot silently
drift. The repository profile reports the complete failure set without retries
and marks tests slow after 60 seconds. Use `./run.sh test-closeout` for the
canonical local gate: it runs nextest across the workspace, then invokes Cargo
only for doctests. CI remains on its existing direct Cargo test selection.

After a coherent Rust edit batch, run strict Clippy on the affected crate.
After staging Rust changes and before committing, run
`python3 scripts/check_new_clippy_allows.py --base HEAD`.
New Clippy `allow` and `expect` attributes must be item-scoped with an inline
explanation or a Rust `reason = "..."` argument; CI checks the full push or pull
request diff. Broad lint groups and `#[allow(warnings)]` are rejected. Use
`cargo xtask clippy-ledger` to review existing exemptions separately. The
existing single-file formatting hook stays immediate.

## Workflow

1. Read the relevant contract first:
   - [STYLE.md](STYLE.md) for code.
   - [ARCHITECTURE.md](ARCHITECTURE.md) for crate boundaries.
   - [PORTING.md](PORTING.md) for ErsatzTV parity work.
   - [docs/how-to/testing.md](docs/how-to/testing.md) for test placement.
   - [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md) for documentation.
2. For porting work, read the ErsatzTV source before writing Rust.
3. Add or update tests at the narrowest useful level.
4. Update [CHANGELOG.md](CHANGELOG.md) under `[Unreleased]` for every notable
   user-visible, parity-contract, runtime/build, dependency, security, release,
   or documented behavior change.
5. Update the feature's `docs/progress/parity/<slug>.toml` when its parity
   status changes (see the `update-parity` skill), then run
   `cargo xtask progress check`.
6. Add an ADR when required by [docs/adr/0001-record-architecture-decisions.md](docs/adr/0001-record-architecture-decisions.md).

## Delivery claims

An engineering checkpoint is coherent, reviewed work with verification
appropriate to its changed behavior. It may be committed when authorized
while feature acceptance remains open.

Feature acceptance means every agreed user-visible requirement is proven by
the required evidence. Release acceptance means the integrated candidate
passes its required release gates.

Identify which claim is being made. Reuse applicable evidence when the relevant
code, inputs and assumptions remain unchanged; identify its tested revision or
artifact where relevant. Record unmet requirements without treating them as
passed. A checkpoint does not waive feature, PR or release gates.

Use the milestone-field convention in `skills/update-parity.md` for canonical
acceptance and evidence, and the Session Handoff format in
[AGENTS.md](AGENTS.md#session-handoff) for checkpoint reports.

## Commit Messages

Use Conventional Commits:

```text
type(scope): short imperative summary
```

Allowed types:

- `feat`
- `fix`
- `docs`
- `style`
- `refactor`
- `test`
- `build`
- `ci`
- `perf`
- `chore`
- `revert`

Preferred scopes:

- `domain`
- `core`
- `ffmpeg`
- `infra`
- `app`
- `web`
- `scanner`
- `docs`
- `ci`
- `deps`
- `release`
- `status`
- `addons`
- `e2e`
- `hls`
- `jukebox`
- `next`
- `plans`
- `porting`
- `progress`
- `scheduling`
- `teletext`
- `upstream`

`commitlint.config.cjs` enforces exactly this list; add a scope to both files
in the same change.

Examples:

```text
docs(porting): add ErsatzTV idiom mapping
feat(ffmpeg): add software pipeline argv builder
test(scheduling): snapshot yaml duration instruction
```

Map commit intent to changelog categories when writing the entry: `feat`
usually belongs under `Added`, `fix` under `Fixed`, behavior changes under
`Changed`, removals under `Removed`, deprecations under `Deprecated`, and
vulnerability work under `Security`. Breaking changes must be called out
explicitly in the relevant changelog entry.

## CI feedback and qualification

Development pushes and drafts run the small CI checks. A verified documentation-only
diff skips Clippy. Code changes retain workspace/all-target Clippy. Ready PRs
add checks for changed behavior, its consumers and integration boundaries.
Ordinary ready PRs run the required standard Chromium smoke set (route
contract, hydration startup and whole-app island hydration) for admin UI or
hydration changes. Affected specs listed in the summary can require source
checks without scheduling a browser or producing web assets. Use a focused
dispatch for other browser tests. Heavy and full qualification cover the
general and Level 1.5 suites in both browsers. `CI ok` remains
required; a draft cannot carry a passing merge check into its ready run.
Main pushes run small checks and report prior integration proof. A green small
run is not full/release acceptance. Weekly verification reuses a full result
only when the Next and general browser jobs also confirm capacity coverage.
Explicit full verification remains independent of scheduled and recovery runs.
Release candidates still require the exact-source full gate in
[BUILD.md](BUILD.md#release-candidate-ci-gate). See
[CI lanes](BUILD.md#ci-lanes) for ownership, fallback and runner details.

### Checkpoint delivery

Coordinate one integration owner for the shared integration branch (`main`),
across concurrent workstreams. Other contributors can prepare isolated changes
and continue independent local work while CI runs. Ownership does not grant
permission to commit, push or merge.

1. Before integration, refresh remote refs and inspect divergence. Preserve
   unique commits and unrelated uncommitted work; ahead/behind counts alone do
   not determine how to reconcile branches.
2. Prepare a coherent, reviewed checkpoint with appropriate local verification.
   A checkpoint may contain several commits; do not push after every integration
   commit merely because it exists.
3. Perform the authorized push or merge and record the candidate SHA and relevant
   CI run links in the existing PR or progress record. For integration checkpoints
   and candidates being qualified, wait for the relevant run's verdict before
   advancing the same branch with another checkpoint. This is not a waiting
   requirement for every ordinary development-branch push.
4. Inspect the required checks before advancing. Resolve failures; a cancelled
   run does not establish complete acceptance. Completed component evidence may
   be reused only under the existing source, input and assumption rules in
   [Delivery claims](#delivery-claims). Recover missing checks before claiming
   acceptance.
5. A demonstrably broken candidate may be superseded by a corrective checkpoint
   without waiting for its remaining checks. Record the failure and reason for
   superseding it; the replacement must satisfy its required checks. A queued or
   slow run alone is not grounds for this exception.

Keep pull requests moving (maintainer decision, 2026-11-20):

- Do not merge or rebase `main` into an open pull request unless GitHub reports
  a conflict or the change needs something only `main` has. The `main` ruleset
  does not require an up-to-date branch, and every update restarts the PR run.
- After two red runs of the same check on one pull request, stop rerunning it.
  Find out whether the cause is the change, a flaky test or the runner, record
  it in the pull request and fix or report it before starting another run.
- Put CI, workflow and runner-prerequisite changes in their own pull request,
  separate from feature and upstream catch-up work. Keep integration pull
  requests small, and do not stack other pull requests on an unmerged one
  unless they really depend on it.

Preserve qualification runs needed for acceptance. Small CI success remains
distinct from integration proof and exact-source release qualification; this
procedure changes neither their required gates nor delivery authorization.

## Labels

Labels describe a pull request or issue. Only `heavy-checks` starts CI; no
other label selects jobs or runners (the `ci.yml` trigger contract forbids it).

| Label | Set it when |
|---|---|
| `heavy-checks` | The pull request needs the full scope on top of its domain-selected checks: HDR/4K, colour pipeline, hardware acceleration or performance work, a broad runtime change, or when the maintainer asks. Ready PR revisions select full PR verification including Chromium and Firefox. Applying the label later starts [Heavy checks](BUILD.md#ci-runner-selection). HDR/4K colour filters and `ersatzrs-hwprobe` start it without the label. |
| `bug`, `enhancement`, `porting` | Issue templates apply them; keep them on the issue. |
| `dependencies`, `rust`, `github_actions` | Dependabot applies them; agents do not add them by hand. |
| `documentation`, `question`, `duplicate`, `invalid`, `wontfix`, `good first issue`, `help wanted` | GitHub defaults for triage; use them only to describe an issue or pull request. |

Do not invent new labels in a pull request; propose them here first.

## Pull Request Checklist

- The change is in English.
- The relevant contract files were followed.
- Tests were added or the absence of tests is explained.
- Snapshots were reviewed when generated output changed.
- `cargo fmt`, `cargo clippy`, `./run.sh test-closeout`, and `cargo deny check`
  have applicable passing results linked; reuse still-valid results rather than
  rerunning them to prepare this checklist. Identify any outstanding gate.
- `CHANGELOG.md` was updated.
- `docs/progress/` parity files were updated for ported behavior.
- An ADR is linked when the change affects architecture or deviates from
  ErsatzTV behavior.

## Review Expectations

Review accepted behavior, credible regressions and safety risks, unnecessary
machinery, and whether the evidence supports the completion claim.

Each blocking finding identifies the affected requirement or invariant, a
reproduction or credible failure path, user or operational impact, and the
smallest necessary correction.

Distinguish demonstrated defects from speculative improvements. Reject proposed
fixes that lack a supported problem or introduce unnecessary scope or machinery;
explain why. Style feedback should cite an existing contract.

After corrections, review the fixes and affected paths. Reopen settled areas
when new evidence or changed assumptions warrant it. Continue until actionable
serious defects are resolved; a fixed review count is not a completion rule.
