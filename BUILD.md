# BUILD

How to build, run, and iterate on ErsatzRS. The dev cycle is the bottleneck for
the port — keep this file accurate when you change profile flags, leptos
metadata, or `run.sh`.

For the test pyramid and Playwright playbooks, see [TEST.md](TEST.md).

## Prerequisites

- Rust `1.97.1` exactly, pinned in `rust-toolchain.toml` and required by the
  workspace `Cargo.toml`. CI, release jobs, and Docker builders use the same
  version.
- `cargo-nextest` for the required focused/local Rust test loop. Install a
  prebuilt release using the
  [official instructions](https://nexte.st/docs/installation/pre-built-binaries/).
  It is optional only for CI; the local closeout wrapper uses it before running
  Cargo doctests.
- `cargo install cargo-leptos --locked` (the web crate is built through it,
  not plain cargo, because of the SSR + WASM dual target).
- Network access for the first managed FFmpeg runtime download, or an explicit
  FFmpeg 9.x override/pre-placed managed runtime for offline work. Startup
  validates the managed `ErsatzRS-ffmpeg` runtime for `drawvg`, `zscale`, and
  required codecs and FFmpeg 9 output/NVENC options before serving. The local
  wrappers prefer the managed ErsatzRS-FFmpeg 9.1 pair in `~/.ersatzrs/ffmpeg/current/bin`.
  Set `ERSATZRS_APP_STATE_DIR` to change the state root or
  `ERSATZRS_FFMPEG_DIR` to select a package containing `bin/`.
- `SQLX_OFFLINE=true` is already set in `.cargo/config.toml`. The repo ships
  the `.sqlx/` cache so query macros compile without a live database.
- `wasm-bindgen-cli` is installed transitively by `cargo-leptos` and **must**
  match the `wasm-bindgen` crate version in the workspace lockfile. If
  hydration breaks after a `cargo update`, re-run
  `cargo install cargo-leptos --locked` to refresh the matching CLI.

## Quick reference

| Command          | What it does                                                |
| ---------------- | ----------------------------------------------------------- |
| `./run.sh`       | Alias for `dev`.                                            |
| `./run.sh dev`   | Build the scanner companion, then run the Leptos hot loop.  |
| `./run.sh check` | Fast inner-loop `cargo check` (no codegen/link); scope with `-p <crate>`. |
| `./run.sh test`  | Focused/local nextest run; requires explicit crate/filter arguments. |
| `./run.sh test-closeout` | One workspace nextest pass, then Cargo doctests. |
| `./run.sh build` | Build the scanner companion, then build and run the web host. |
| `./run.sh serve` | Build the scanner companion, then rebuild and serve once.   |
| `./run.sh seed`  | Apply `tests/fixtures/seed_admin.sql` to the SQLite db.     |
| `./run.sh log`   | `tail -F ersatzrs.log`.                                     |
| `cargo xtask affected-checks` | Recommend the narrow focused loop for the current diff. |
| `cargo xtask runtime-audit --db <path> --redact` | Audit runtime SQLite state without writing it. |

## Select checks from the diff

`affected-checks` turns repository-relative changed paths into recommendations;
it never executes them. With no paths it combines tracked and untracked working
tree changes. Pass paths to plan a smaller slice, or `--base` to include
committed branch changes:

```bash
cargo xtask affected-checks
cargo xtask affected-checks --base origin/main
cargo xtask affected-checks xtask/src/main.rs skills/rust-inner-loop.md
```

The output uses `./run.sh` on POSIX and `.\run.cmd` on Windows, keeps changed
packages in one Cargo graph, adds migration/hydration/architecture/progress or
playback gates only when their paths require them, and labels broad checks as a
one-time closeout. It is a deterministic starting point; public-contract or
behavior changes may still require consumer tests from the owning milestone.

## Audit a runtime SQLite database read-only

Use `runtime-audit` during incident diagnosis or Windows dogfood acceptance:

```bash
cargo xtask runtime-audit --db <ersatzrs-database-path> --redact
```

The command refuses to create or migrate a database and opens the supplied
SQLite file with read-only flags. It reports aggregate integrity, successful
migration version, Classic dated/undated anchor state, exact/overlapping playout
slots, failed build statuses, and episode/artwork join cardinality. `--redact`
hides the database path and replaces playout IDs with local ordinals; titles,
URLs, media paths, and channel names are never queried. Findings are diagnostic
and keep exit status zero; invalid arguments, unreadable/corrupt databases, or
missing ErsatzRS schema return failure.

Run `cargo xtask architecture-lint` after changing crate dependencies,
`ersatzrs-app`, or production admin data loaders. It enforces ADR 0051 and
requires the exact debt counts in `.architecture-lint-baseline.toml` to shrink
with migrated vertical slices.

On Windows, use [`run.cmd`](run.cmd) (or `pwsh -File run.ps1`) with the same
subcommands. See [Windows development](#windows-development) below.

For the longer commands (clippy, test, deny, snapshot review), see the
"Commands" block in [AGENTS.md](AGENTS.md).

`./run.sh dev`, `./run.sh build`, `./run.sh serve`, and
`cargo xtask parity-check` check `target/` size before starting expensive
build/test work and warn when it exceeds the 60 GiB `cargo clean` threshold.
When running broad cargo commands directly, check first with
`cargo xtask target-size`.

## CI runner selection

Clippy, dependency auditing and behavioral verification use the repository's
self-hosted Linux pool by default. Format runs on hosted Ubuntu. The small lane
also runs policy/documentation and commit-message jobs there. To run any branch manually on GitHub-hosted Ubuntu after
this workflow is present on `main`, dispatch it with:

```bash
gh workflow run ci.yml --ref <branch> -f runner=github-hosted
```

The Actions UI exposes the same choice under **PR checks → Run workflow**. Select the
target branch and choose `github-hosted`. Manually dispatched CI uses a
runner-pool-specific branch concurrency group, so hosted fallback can proceed
independently from automatic self-hosted CI. Routine pull-request labels do not
trigger CI; this prevents dependency automation from starting duplicate
full-suite runs while applying labels. GitHub-hosted jobs start cold and do not
share the local runner's Cargo cache. Hosted native builds omit test-profile
debug information and use LLVM's `lld` linker. All test execution jobs consume
the artifacts built by the selected pool's shared producer, rather than linking
separate hosted shards. Cargo tools are prepared in the build job; execution
jobs use its verified nextest/helper executables. The full test selection remains
intact. Hosted execution remains an explicit fallback rather than the default.

For a single delivery on GitHub-hosted runners, include `[github-hosted]` in
the same-repository PR title and the merge commit message. Automatic PR and
push checks then use the hosted pool even when local runners are online.

**Automatic hosted fallback.** Pull requests never use it: they always wait
for the self-hosted pool, so a pull request opened while the workstation is off
queues until its runners are back (maintainer decision, 2026-11-20; hosted
fallback builds took 47-70 minutes and lost runners). For other runs, when the
repository secret
`CI_RUNNER_STATUS_TOKEN` is set, a run that was not dispatched with an explicit
`runner` checks the runner status in Preflight. If no self-hosted runner with
the `self-hosted` and `Linux` labels is online, every later job of that
run uses GitHub-hosted runners instead of waiting in the queue; the run summary
shows a notice. The decision is taken once, when the run starts: a run already
waiting for a self-hosted runner does not move, and a runner that goes offline
mid-run does not move the remaining jobs. Listing runners needs repository
**Administration: read**, which `GITHUB_TOKEN` cannot be granted, so the secret
holds a fine-grained personal access token limited to this repository with only
that permission. Without the secret, or when the status call fails (for
example an expired or revoked token), CI keeps using the self-hosted pool: the
step never fails the run, and its job summary says that the fallback is
unavailable. Preflight warns two weeks before the token expires. Choose the
longest expiry that the token settings allow, and renew it when warned. Pull requests from forks never receive the secret
and therefore always stay on the self-hosted pool. Hosted runs are slower
(four vCPUs, cold Cargo cache) but are free for this public repository. Their build
first removes unused preinstalled toolchains, adds swap and disables incremental
compilation, because a full workspace test build does not fit a standard hosted
runner otherwise. Hosted Next engine runs install `libvpl2` and
`fonts-noto-cjk`, which the self-hosted runners carry.

**Capacity proofs.** A few cases prove a fixed real-time budget rather than
behavior and are CPU-bound: the Next 4K TrueHD late-PGS readiness budget of 30
seconds (about 35 seconds on four vCPUs) and the Playwright `channel-watch` case
that decodes three full-frame JPEG XL carriers in a native 1080p graph.
[`scripts/ci-capacity-proofs.py`](scripts/ci-capacity-proofs.py) lists them.
The Next and Playwright jobs run them only on a runner with more than four CPUs.
On a smaller runner they leave them out, add a notice, and list them in the job
summary as skipped. Their budgets are never relaxed. The self-hosted runners
and the weekly full run on `main` keep proving them; a change merged from a
hosted run is covered by the next weekly run on the self-hosted runners.
Weekly reuse requires an exact-tree full marker and a successful
`Confirm capacity coverage` step in Next and both general browser jobs.
Each step records that the complete selection ran without CPU exclusions.
A missing step, filtered replay or unavailable job record causes a fresh
weekly run. Older markers alone cannot suppress the weekly check.

**Heavy checks.** Ready PRs with the `heavy-checks` label or changes to HDR,
tonemap, colorspace or hardware probes run full verification in PR checks,
including affected Next candidate packages. Applying the label later starts
the Heavy checks workflow. Manual full and package qualification remain
available under Actions → Heavy checks.

To qualify the official add-on catalog in a release candidate, select the
pushed branch and its full commit SHA. Use the self-hosted release runners:

```bash
gh workflow run heavy-checks.yml --ref <branch> -f runner=self-hosted \
  -F qualify_packages=true -f expected_sha=<full-commit-sha>
```

The run retains the four complete host archives and per-platform runtime
reports as Actions artifacts. It tests Linux x64 and Windows x64 natively,
Linux ARM64 and ARMv7 under QEMU, and each Linux production image locally on
the runner. The ARM archive checks mount the extracted files read-only in
a pinned Ubuntu 24.04 environment with glibc 2.39. The separate production
image checks run the binaries built for Debian Bookworm inside that image.
The offline profile starts with the packaged Next runtime and a
previously provisioned managed FFmpeg. Each Linux job downloads its pinned
Next archive and web assets once. Both the host package and the production
image stage Next from that archive and verify it against the release manifest.
Release publication is a separate workflow.

Cancelling an ARM cross-build stops its Docker compiler. If the runner itself
disappears first, its next cross-build clears any compiler it left behind.
To find a surviving compiler before then, use
`docker ps --filter label=org.ersatzrs.release-run=<run-id>` on the release
host and stop the listed container for the cancelled job.

For a dependency-audit correction, use the existing workflow's focused mode:

```bash
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -F audit_only=true
```

This runs preflight, format/source-policy/workflow-selection safeguards and
`cargo deny check`. Its independent concurrency group preserves full CI already
running on that branch. Mixed focused modes are rejected, and an audit-only
success never proves full CI or skips a later full gate. Reuse unaffected
evidence and separately recheck behavior affected by the dependency correction.

IPTV and HDHomeRun streams are unauthenticated. For remote access, use a VPN or an authenticated reverse proxy. If either `JWT__IssuerSigningKey` or `JWT:IssuerSigningKey` is set, remove it and restart ErsatzRS to enable streaming.

Two self-hosted runners share one physical machine. Each runner runs its jobs
serially in its own workspace, so sharing build output across that runner's
jobs loses no wall-clock parallelism; the two runners do run jobs at the same
time. The `build` and `clippy` jobs use one shared `queue: max` group for
self-hosted compilation. An archive can compile the web library and its test
harness together. A second producer or all-targets Clippy can exhaust the
32 GiB host and swap during that peak. Queue both before allocating a runner.
Artifact verification, test consumers and the browser queue remain independent.
Hosted builds and Clippy use separate groups per job, run and attempt.
The build group assumes the current single host and should be reviewed when changing runner topology.

`ci.yml` sets a
workflow-level `CARGO_TARGET_DIR` pointing at `github.workspace`'s parent
directory, which
the runner creates once per repo and `actions/checkout`'s default `git clean
-ffdx` never touches (it only cleans inside the checkout itself). This lets
`target/` persist across every self-hosted job and run instead of being wiped
and restored through `Swatinem/rust-cache`'s remote cache service every time
— the `clippy` and artifact-build jobs on that path do not restore a remote
cache; execution jobs use the verified build artifacts instead; only the GitHub-hosted fallback still does, since its
VMs are ephemeral. If a self-hosted CI run ever looks inconsistent with its
diff (a false pass or fail that doesn't match the change), suspect a stale
persistent `target/` first: either dispatch the workflow with the
`reset_target_dir` input set to `true`, or manually remove the directory on
the runner. This is unrelated to the local interactive dev target-dir and its
stale-binary trap below — this mechanism only sets `CARGO_TARGET_DIR` inside
the GitHub Actions job environment and never touches `.cargo/config.toml`.

### Build once, execute tests in separate jobs

**Build CI artifacts** produces the application test/runtime inputs once for
all selected execution jobs on the selected Linux runner pool:

- A Rust artifact is produced only for selected Rust/Next/teletext consumers.
  It contains their nextest archive, the pinned nextest executable and CI
  helpers. Only Next runtime smoke consumers require the ordinary smoke server.
  When the same job builds the browser bundle with matching native flags, it
  copies the Leptos SSR executable into the Rust artifact before publication.
  The Leptos binary and default native build both select `ssr`. A regression
  test checks those features. Next-only builds and hosted builds with separate
  linker flags retain the locked native build. No smoke run uses a binary from
  the nextest build or a previous job's target directory.
- A web artifact contains one matched Leptos SSR server, WASM/JS, the complete
  site assets and CI helpers. It is produced only when browsers are selected;
  every selected Playwright job consumes that same matched product.

The CI producer removes the WASM custom `name` section before hashing and
packing the web artifact. Browser traces can therefore show function indices.
For symbol lookup, the producer uploads the original module for seven days
in a companion artifact with the same name and a `-debug` suffix. For a
recovery run, use the artifact from the original producer run and attempt.

The producer retains the native/test and Leptos build graphs as distinct build
products. Hosted native linker flags never reach the WASM build. General Rust,
Next and teletext jobs execute nextest archives without compiling again. The
former hosted cold-link test shards are unnecessary because linking belongs to
the shared build job. Playwright's prebuilt mode verifies the supplied bundle
and skips Cargo, Leptos, CSS generation and source-asset overlays. Ordinary local
runs retain the existing build path.

Each product has a versioned manifest with the exact source SHA, platform/libc,
toolchain/build flags and per-file hashes, sizes and executable status. Consumers
verify the checkout, expected product, complete inventory and contents before
execution. Wrong, missing, corrupt or incompatible artifacts fail; they do not
trigger a replacement build. The tar envelope preserves executable permissions.
Schema 2 declares `rust-tests`/`matched-web` and, when present, `smoke-server`
capabilities. Each consumer requires its capability before executable paths
are exported. Schema 1 remains readable with its original complete inventory;
it cannot be used to omit the smoke server. Ordinary browser scan fixtures use
the in-process scanner in the web host. Explicit external scanner acceptance
retains its separately supplied exact executable and opt-in prerequisites.
Artifact names include the producer run/attempt; consumers use its job outputs,
so a failed-job rerun can retain the original successful build while a newly
executed producer publishes a distinct artifact.

Self-hosted consumers first copy the exact producer archive through a shared local
cache. Its key includes the repository, source SHA, producer run and attempt;
its expected archive SHA256 comes from the producer's GitHub job outputs. A hit
is exposed only after an atomic copy matches that hash, then the normal
source/platform/file validation still runs. A missing or inaccessible local
cache uses the same GitHub artifact download; corruption is an explicit error.
GitHub-hosted jobs continue to use GitHub artifacts directly. Successful
failed-job reruns retain the original producer key and digest.

The default cache is the runner user's `.cache/ersatzrs/ci-artifacts` directory.
Same-host runners must use the same home filesystem, or the repository variable
`CI_LOCAL_ARTIFACT_CACHE` must name a shared dedicated directory accessible to
both. Different hosts without that storage safely fall back to download. Only
four producer groups are retained; pruning recognizes the helper's exact
ownership marker and preserves unrelated directories. Artifacts are still
uploaded to GitHub for fallback and diagnostics.

After publishing both immutable products, the self-hosted producer cleans its
inactive configured Cargo target when it reaches the repository's 60-GiB
threshold (or `ERSATZRS_TARGET_CLEAN_THRESHOLD_GIB`). This leaves room for
restoring and extracting tests; consumers use the preserved copies. The first
build-once trial grew this cache to 107 GiB on a 115-GiB runner volume and
required that cleanup before test extraction.

Native source-teletext cases retain the manual `ERSATZRS_NEXT_TELETEXT_PROOF_DIR`
contract for a single fresh directory. CI instead supplies an existing
`ERSATZRS_NEXT_TELETEXT_PROOF_PARENT` beneath the job diagnostics; each case
allocates a distinct retained child with the existing tempfile helper. Selecting
both modes is an error. This isolates parallel cases and preserves negative
fixtures without changing runtime inputs or assertions.

Every execution job retains its own database, runtime, port and diagnostics.
Runtime staging and all test selection, ignored/helper semantics and resource
limits remain in the execution jobs. Source fixtures use
`tests/support/manifest_dir.rs` to resolve the Cargo/nextest runtime package
directory before their original compiled fallback; relocated
web hosts use the execution checkout's manifest and the explicit site directory.
Format, Clippy, dependency and source-contract checks remain independent gates.
This Linux build-sharing arrangement is not native acceptance for other RIDs.

Focused dispatch builds only the required products: Rust for `test_only` or
`next_engine_only` or `teletext_only=1.5-rust`, web for `browser_only`, and both
for the other `teletext_only` modes or full
CI. The same-SHA failed-job rerun reuses its successful producer artifact; a new
revision needs a new verified build. Artifacts expire after seven days, after
which the producer must run again unless an exact retained local artifact is
available. Ordinary CI requires exact source identity. The explicitly selected
focused-recovery exception below permits only an unchanged runtime/test/config
tree with a small allowlist of CI orchestration and progress-document changes.

### Reuse verified artifacts for CI recovery

On the self-hosted machine, `reuse_artifacts` accepts a JSON object keyed by
`rust` and/or `web`. Each reference must supply the original 40-character
`source_sha`, immutable `cache_key`, archive `sha256`, exact `toolchain` string
and all four recorded `build_flags`: `RUSTFLAGS`, `CARGO_PROFILE_TEST_DEBUG`,
`LEPTOS_OUTPUT_NAME` and `LEPTOS_HASH_FILES`. Pass the JSON as an input value;
the workflow passes it to Python through `CI_REUSE_ARTIFACTS`, never as shell
source. Use the existing `teletext_only=1.5-rust` or `browser_only` selection to
recover the affected jobs without another artifact compilation.

The artifact provider only checks out source and verifies the pinned local
archives. It runs no Cargo compilation, tool installation, target reset, artifact
publication or cache pruning. Missing/corrupt archives fail closed; no rebuild
or alternative download starts. Consumers recheck archive hashes, the complete
file inventory and permissions, host/libc, toolchain, flags and original source
identity. The producer SHA stays in `build.json`; logs distinguish it from the
execution SHA. The helper rejects any changed runtime, test, dependency or
configuration input and permits only its explicit CI/docs path allowlist.

Empty local web-build environment values remain empty in the evidence; their
effective output name and hashing settings come from the identical producer
Cargo metadata. They must still match the expected `ersatzrs-web`, unhashed
Leptos bundle. Rust artifacts require the CI test-debug setting. Existing
locally qualified server/site components may be packaged once with truthful
component and build evidence; a warm cache or an old server with newer frontend
files alone does not establish a reusable matched build. Keep the referenced
immutable local cache group until all consumers finish.

Reuse requires self-hosted execution and no target reset. A focused recovery
keeps its existing scope and does not produce the required `CI ok` aggregate.
Full verification requires both Rust and matched-web references. The provider
also queries Cargo metadata offline and lists the archive with its verified
nextest executable, without running tests or compiling. Workspace membership
and nextest's all-features metadata catalog must match the current checkout.
Every library, binary and integration test target eligible under the current
default features must exist in the archive; the ordinary smoke server is
required too. A selected-package archive cannot satisfy this full-workspace
admission check. Missing coverage fails without rebuilding.

Full recovery executes every normal gate, including current runtime checks and
the required aggregate, against those verified products. CI-only runtime setup
corrections must be exercised by the new execution; earlier results with another
runtime do not become current proof. The original producer identity remains in
the manifest. A later push whose exact tree already passed full verification
uses that tested-tree marker to avoid a duplicate compilation and test run.

For a completed full self-hosted run, `resume_run` may name its run ID to retry
its failed checks while reusing successful unchanged checks. Supply the exact
`reuse_artifacts` references. Preflight verifies the original run and complete
job inventory through GitHub. It binds both digests to the successful local
publication steps or the verified artifact-reuse record, then compares the
clean source, artifact consumers, global flags and individual job definitions.
Changed native runtime, dependency, Rust-test, selector or embedded release-note
inputs cannot reuse results. A changed job definition requires that check to run
again. The explicitly qualified `ffmpeg-profiles.spec.ts` and
`local-library-scan-lifecycle.spec.ts` are evaluated from the current checkout
and are not compiled into Rust/server/WASM artifacts. Changing either
invalidates both general browser results, while unchanged Level1.5 browser
and native checks may retain their source-bound proof. Shared browser fixtures
and other application tests remain outside this exception.
When both original general-browser logs prove complete execution, recovery may
rerun only changed and failed spec files, using the existing browser filter.
Unchanged successful cases retain their original proof. Missing logs, incomplete
counts, unrelated projects or setup/global failures keep the full browser scope;
the exact log hashes and counts remain in the composed proof.
A successful ready PR can also supply `resume_run` evidence. Use the merge
SHA recorded by the artifact producer, which may differ from the PR head and
the final merge SHA. The gate requires the same Git tree, successful publication
of both referenced artifacts and matching job definitions. It imports only
successful jobs from the same attempt. For Rust and browser jobs that can
narrow their selection, the original job log must show the full scope. CI
executes any missing or narrower suite on the reused artifacts.

Only failed browser suite/project entries are selected when their execution is
unchanged. Format, dependency audit, commit lint, contract tests and complete
artifact verification still run; `CI ok` requires every remaining check and
records the imported successful-job IDs in the fully tested tree marker.
This is composed recovery evidence, not a newly executed complete test suite.

GitHub does not accept `workflow_dispatch` job checks as required pull-request
checks ([GitHub's rule](https://docs.github.com/en/enterprise-cloud%40latest/pull-requests/how-tos/merge-and-close-pull-requests/troubleshooting-required-status-checks)).
A ready PR can bridge a completed full proof from its head's direct
parent through the ordinary PR preflight. It requires the same repository,
successful full-tree marker, unchanged compiled/runtime/browser inputs, global
settings and every consumer/aggregate job definition. Only CI qualification
and the existing status-document exceptions may differ. Preflight runs the
qualification regressions before reporting the eligible PR check; missing or
incompatible proof retains the ordinary PR lane. This does not waive a gate or
turn a focused run into full acceptance.

The smoke runner accepts an explicitly selected server without rebuilding:

```bash
cargo xtask smoke --server-bin <verified-server> --next --keep-temp
```

A missing or invalid explicit server fails without falling back to Cargo.

### Managed FFmpeg in CI

Rust, Next, teletext and browser jobs use the published
[ErsatzRS-FFmpeg 2.1.1](https://github.com/bartdeijkers/ErsatzRS-ffmpeg/releases/tag/2.1.1)
pair based on FFmpeg 9.1. The CI provisioner requires the managed package
and verifies both tools before making them available on `PATH`. The general
Rust job generates a one-second clip for the real ffprobe extractor and
keeps application overrides unset so acquisition tests still cover normal
startup. Release bundle checks acquire the same tag in isolated state.

When updating the package, keep `DEFAULT_MANAGED_FFMPEG_TAG` and the workflow
pins aligned. Check the Linux x64 archive against the published manifest, then
verify both executable hashes independently before updating browser health
expectations. Run `python3 scripts/ci-build-artifacts_test.py` to check the
workflow contracts.

### Next engine CI check

The existing CI workflow reports **Next engine** as a separate job alongside
Test and the Chromium/Firefox Playwright jobs. It uses the selected runner pool
and the same tested ErsatzRS commit. General Test jobs exclude `next_engine::`
and the teletext selectors. The Next job runs its non-teletext component and
opt-in real-engine tests; named teletext cases move to the teletext jobs below
with their original runtime requirements. The ignored subprocess fixture remains
helper-only.
Local `test-closeout` still runs the complete ordinary workspace selection.

The pinned nextest runner uses a job-specific configuration derived from
`.config/nextest.toml`. Its wrapper gives each component a unique temporary
folder and fresh application data and state paths. This keeps channel reports
separate and lets the background-gap case run in the same archive extraction.
Runners with at least 24 available CPUs use two test slots. Smaller runners
use one. Fixed-budget cases reserve every slot when eligible. The full Next
selection checks JUnit for the background-gap case and every eligible capacity
case before recording success. Recovery selections retain their own filters.
Candidate checks and the two HTTP smoke runs still execute serially.

The job stages the published Next channel binary with the release staging
script, retains its origin/digest metadata, and provisions FFmpeg through the
production runtime manager (`provision_runtime` example, pinned release tag).
It then runs Next HTTP and preview smoke, including MPEG-TS refusal and idle
cleanup. Each smoke invocation selects a free loopback port immediately before
starting, and a job-specific temporary directory isolates its files from
Playwright and the live server. Test output, JUnit timings, host logs, runtime
identity and the ErsatzRS SHA are uploaded as `next-engine-<run>-<attempt>`.
A Linux job is not acceptance for the other supported platforms.

### Teletext CI checks

Heavy checks and full qualification run **Teletext 1.5** Rust and four serial
browser jobs covering **general** and **1.5** in Chromium and Firefox.
Ordinary ready PRs run one Chromium hydration smoke when the admin UI or its
hydration inputs change. Other browser checks can be requested on demand
(see [CI lanes](#ci-lanes)). **Teletext 2.5**
Rust and both **2.5** browser jobs are optional experimental checks, selected
only by explicit `teletext_only=2.5` or `teletext_only=all` dispatch. Push/PR and
normal dispatch do not schedule them. Tests/selectors remain intact, with
independent ports and diagnostic artifacts. This follows ADR0123's latest
2026-10-28 maintainer amendment; full2.5 client conformance is Deferred, not
accepted. A green default run proves only its revised required scope.
`scripts/ci-teletext-selection.py` owns the disjoint selectors. General Test
and Playwright jobs exclude the tests moved to these jobs. Rust integration
binary names are matched as well as test names, so unnamed tests in teletext
integration targets are retained on both runner pools.

Shared infrastructure and unclassified teletext tests default to the 1.5 job.
Generic authored-service and `teletext_profile_preparation` binary names do not
make every contained test enhanced-only. The standalone-base family stays in
1.5 even when a test name mentions forbidden optional resources; named enhanced
families remain in the optional 2.5 selector. Mixed/shared validation guards can
still exercise experimental data without establishing enhanced conformance.
The 2.5 job owns the named enhanced object/resource/DRCS/palette/panel/context
families, including their Level 1/1.5 fallback assertions. This is CI ownership,
not a claim that either level has passed product acceptance. A change to shared
validation, transport, preview, or fallback still requires applicable base/general
regressions; an explicitly selected experimental run can cover both levels. Existing
opt-in editor, decoder, client and native-platform acceptance remains opt-in;
this split does not turn unavailable prerequisites into CI successes.

Both Rust jobs preserve ordinary ignored-test behavior. Teletext tests moved
from the Next job retain that job's runtime staging and include-ignored
selection, while helper subprocess fixtures remain excluded. Each job retains
its source SHA, runtime identity, logs and separate workspace/Next JUnit reports.

To check a corrected revision without rerunning unrelated jobs:

```bash
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f teletext_only=1.5
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f teletext_only=2.5
# Run both levels and all four teletext browser jobs:
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f teletext_only=all
# Retry only the original Level 1.5 Rust job, including its existing Next tests:
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f teletext_only=1.5-rust
```

The `1.5` and `2.5` modes select their Rust job and both browser projects, after
the shared artifact producer. The `1.5-rust` mode keeps the complete existing
Level 1.5 Rust/Next selection and its runtime staging, but builds only the Rust
artifact and skips all browser jobs. A job rerun tests
its original SHA; dispatch tests the new branch revision. The title
`CI (Teletext only)` and separate concurrency group prevent a focused run
from cancelling or standing in for full CI. Focused modes are mutually
exclusive. On the shared host, wait for an existing run using the same suite
ports to finish before dispatching recovery. Record the new SHA, the targeted
results and the earlier unaffected checks; do not claim fresh full CI from a
targeted dispatch. For the same SHA,
GitHub's **Re-run failed jobs** also preserves already successful jobs.

## Release-candidate CI gate

Before creating any alpha, beta, or normal release tag, push the exact
candidate commit and verify completed, successful CI evidence for that SHA.
Local closeout checks and focused Playwright regressions are useful before the
push, but they do not replace this pre-tag gate.

```bash
candidate=$(git rev-parse HEAD)
git push origin HEAD
# Every CI run for the exact SHA, any event. No --limit 1: the newest run is
# not always the one that executed the gate (see below).
gh run list --workflow ci.yml --commit "$candidate" \
  --json databaseId,event,headSha,status,conclusion,url
gh run watch <run-id> --exit-status
gh run view <run-id> --json headSha,status,conclusion,url
# Per-job results: a Preflight-skipped run shows its gate jobs as skipped.
gh run view <run-id> --json jobs --jq '.jobs[] | "\(.name): \(.conclusion)"'
```

### Windows beta metadata exception

For consecutive numbered Windows betas on the same major, minor and patch
version, ordinary PR checks and the automatic release-candidate dispatch
first run `scripts/ci-beta-evidence.py`. The only permitted changes are the
workspace version, matching internal path versions and workspace lock entries,
`CHANGELOG.md` and `docs/progress/sessions.ndjson`. A full CI marker must
identify the exact first-parent tree and a successful same-repository run
with all required tests and capacity checks on the first attempt.
Missing evidence or any other edit retains normal selection.

Require successful Preflight, Format, Documentation links, Cargo deny, Clippy,
Commit lint and CI ok for the exact release commit. Check the
`Verified Windows beta test provenance` record in Preflight for the matching
candidate, base, versions, marker, workflow and job IDs. To verify an existing
green main push against the same rule, run the verifier from a trusted checkout
with the release commit checked out as HEAD and record its output on the PR.

```bash
GITHUB_REPOSITORY="$(gh repo view --json nameWithOwner -q .nameWithOwner)" \
  GITHUB_SHA="$(git rev-parse HEAD)" python3 scripts/ci-beta-evidence.py
```

This reuses results only. It never credits a new full run, reuses earlier
binaries or replaces the separate Windows draft build and downloaded-package
acceptance. Explicit full runs and the weekly suite keep their original scope.

### Full release verification

For all other candidates, create the release tag only when the evidence run reports the same full
`headSha`, `status: completed`, and `conclusion: success`, **and** its job
list shows `success` for `Format`, `Clippy`, the `Test` job(s) for its runner
configuration, `Teletext 1.5`, all four required `Playwright E2E` combinations
(general and Level 1.5 in Chromium and Firefox), `Next engine`, `Cargo deny`, and
`Documentation links`. A green workflow conclusion alone is not enough,
because skipped jobs do not fail a run. A `pr` or `skip`
[lane](#ci-lanes) run holds only part of this list; use a weekly or manually
dispatched full run on the candidate SHA as release evidence. A failed, cancelled, queued, or
in-progress run is not release evidence. Any commit or amend after the
successful run creates a new candidate SHA and requires new CI evidence before
tagging.

For the build requirement, accept either a successful `Build CI artifacts` job
or a successful `Verify reused CI artifacts` job with a successful `CI ok`.
For a reuse run, count successful checks recorded in the full gate's
`Verified reused check provenance` as well as freshly executed checks. The
provenance must identify the release SHA and cover any required check counted
from the earlier run.
If a previous full run already passed for the exact release SHA, use that
run as the evidence. Otherwise, set `candidate_branch` to the branch at the
release commit and select automatic release verification on the self-hosted
runner.

```bash
gh workflow run ci.yml --ref "$candidate_branch" -f runner=self-hosted -f release_candidate=true
```

For a two-parent merge, Preflight looks for successful same-repository PR runs
of `ci.yml` at the second parent. It recovers the tested merge SHA, local
cache keys and SHA-256 values from the original publication steps. Both the
Rust archive (full workspace and smoke server) and the matching web bundle
must verify on the runner. Only proven full-scope jobs from the same tree and
attempt can be credited. For example, Chromium smoke coverage and a skipped
Teletext matrix leave all four browser combinations and Teletext 1.5 pending.

If no eligible pair is available, the same dispatch builds fresh artifacts and
runs the full gate. After selection, a missing or changed archive fails the
run. Keep the cache available until all consumers finish. Omit
`release_candidate` for a fresh run or for explicit recovery. Release
selection cannot be combined with a target reset, a focused run, Next
candidate qualification or manual recovery inputs.

For [explicit recovery](#reuse-verified-artifacts-for-ci-recovery), pass the
immutable references and the completed run ID on a branch at the release SHA.

```bash
gh workflow run ci.yml --ref "$candidate_branch" -f runner=self-hosted \
  -F reuse_artifacts=@release-ci-artifacts.json -f resume_run="$previous_ci_run"
```

The JSON file supplies the original producer SHA, cache key, SHA-256, toolchain
and build flags for each artifact. Set `previous_ci_run` to the numeric ID of
the completed run that used those artifacts. Full verification checks the source and
workspace coverage before reusing the archived test binaries and matched web
bundle. It passes the full set of release checks by combining the recorded
results with any checks still due on the release SHA. Windows and Linux distribution packages have their own build and
verification in the release workflow.

Level 2.5 Rust and browser suites remain optional explicit dispatches for the
experimental enhanced features. They do not replace any required general or
Level 1.5 result and do not block the current release gate.

### Required `CI ok` check for `main`

`CI ok` remains the required PR merge check. It aggregates the selected jobs,
runs after failures/cancellations and rejects unintended skips. A draft runs the
small checks but deliberately fails `CI ok`; ready-for-review starts behavioral
verification. Documentation-only ready PRs run the small checks and may pass.
Root `CHANGELOG.md` edits count as documentation. CI checks that the file
exists and decodes as UTF-8 because the server embeds it. Changes to the
release notes code or served assets still select their own checks. The
changelog remains a build input for artifact reuse and release verification.
Focused recovery dispatches never establish the required aggregate.

The PR trigger has no path filter, so every PR reports its required check.
Selection is repository-owned, validated against the complete PR diff and
combined across all changed paths. Neither labels nor an agent's assertion can
waive tests. Add new gate jobs to `ci_ok.needs` and the selector's required set.

### CI lanes

| Workflow / lane | Trigger | Required work |
|---|---|---|
| **CI**, `light` | development push without a matching open PR | Format, Cargo deny, Commit lint, documentation/CI policy checks and workspace/all-target Clippy for changes outside documentation |
| **PR checks**, `light` | draft, documentation-only ready PR, or ready PR with no behavioral consumers | the same small checks; no test archives, server/WASM artifacts or runtime suites |
| **PR checks**, `pr` | ready code PR | small checks plus affected Rust/reverse-dependent tests, required integration domains and the standard Chromium smoke set for admin UI or hydration changes |
| **PR checks**, `light` | every push to main | small checks and an explicit report of prior exact-tree PR/full proof; no automatic full fallback |
| **Full verification**, `full` | Monday 01:00 UTC or explicit dispatch | every required general/base domain and Chromium/Firefox |
| `skip` | a qualified complete proof already covers the requested execution | reuse the existing proof; this is not fresh execution |

The small push entry is `.github/workflows/ci-fast.yml`; it delegates to the
shared engine in `ci.yml`. A matching open PR owns its checks, including drafts,
so the push entry does not repeat them. Opening a PR concurrently with a push
may still overlap small checks; no deduplication result counts as PR proof.
`converted_to_draft` cancels the superseded ready run and restores the small lane.

The independent `.github/workflows/full-verification.yml` entry delegates to
the same engine. Existing `ci.yml` manual full/focused recovery inputs remain
available. Quick, PR, weekly, full-manual and focused-recovery concurrency groups
are separate. Supersession uses the PR number or full Git ref, event, runner
pool and check mode. Two forks using the same branch name have separate
groups. A test-only recovery leaves full verification running. Weekly and
manual runs also have separate groups in the calling workflow.
Format uses hosted Ubuntu in every lane. For a development push or ordinary PR, its full Git
diff determines whether Clippy is needed. It checks both paths of a rename.
An empty or unknown comparison keeps Clippy. Documentation ownership follows
the domain selector, including structured progress records. Contributor instructions,
skill guides, and the reviewed package and tooling readmes also skip Clippy while
retaining their own contract checks. Served assets retain Clippy.
Full verification always includes Clippy (fresh or qualified recovery proof).

On a candidate revision, Format also audits the patched worker lockfile before
application builds and the four-platform candidate matrix start. Standalone
candidate dispatches run the same audit. Normal Next tests can start when their
Rust archive is ready. Candidate playback additionally requires successful
candidate packages from the same run.

**Reading CI feedback.** The `CI ok` summary links the first failed step and
the executed jobs. It reports elapsed time and summed runner minutes separately.
Rust and browser summaries show slow cases and local reproduction commands for
failed cases. Job logs and diagnostic artifacts remain available. The integration
owner can replay an attempt's summary with
`python3 scripts/ci-feedback.py jobs OWNER/REPO RUN_ID ATTEMPT LANE`.
For the 15–30 minute merge-readiness target, use the
[ten-PR measurement definition](plans/domain-scoped-pr-ci.md#8-performance-measurement-and-acceptance).

External Actions and reusable composite steps use full commit SHAs. Dependabot
maintains their version references. When updating Rust, the maintainer responsible
for the toolchain change also reviews the `dtolnay/rust-toolchain` action SHA,
which is excluded from automatic updates because that repository also publishes
compiler-version branches.

A successful PR records its tested merge tree. Main reports whether its tree has
completed successful PR/full proof, but runs only small checks either way.
Missing proof means unverified integration, including direct pushes; run full
qualification before release. A small green main run is never full acceptance.
Playwright still requires the matched SSR/WASM build and successful selected
Rust tests. The affected browser spec list is advisory on ordinary PRs.
Only a scheduled Chromium smoke needs a web artifact. Affected sources still
receive hydration lint. A spec-only change outside the smoke set keeps
progress, architecture and hydration checks in the light lane. This lane
does not publish behavioral proof. Full qualification and focused browser
recovery still require matched assets. Release qualification retains the
exact-candidate requirements above. Use the existing `ci.yml` full dispatch
for its source-bound recovery and proof tooling.

**Behavioral relevance.** A PR must test changed behavior, direct consumers and
the integration boundary where the credible failure becomes observable. Keep
browser proof for DOM/hydration/interactions and runtime proof for process,
streaming, subtitle/audio and timing boundaries. A shorter test can replace an
existing one only when it proves the same affected failure path. Test duration
alone cannot justify omission. Count compilation and queueing in latency.

Reviewed ownership limits unknown impact within a known domain; unknown global
impact keeps the full required fallback. Shared dependency reach retains native
reverse-dependent tests, but does not automatically require every browser flow.
The first reviewed foundation exceptions are teletext source modules in core
and domain (all base families plus playback), and the core watermark repository
port (watermark management plus playback/Next). Root exports, other foundation
files, additions and deletions remain broad. Regression tests enforce mixed-diff
unions, consumers and fallback. The weekly suite detects unexpected coupling;
known affected behavior must still pass before merge. The 15–30 minute ordinary
PR target remains a measurement goal, never a timeout that removes required tests.

Light PRs that edit progress records run the progress validator. Changes confined to shipped MPEG-TS wrappers and their bootstrap template definitions select playback, teletext runtime and native regression checks. Mixed bootstrap changes retain broad coverage. PR web builds run source hydration lint once. Full and focused browser matrices run the lint in their first job.

**Domain selection.** [`scripts/ci-domains.py`](scripts/ci-domains.py) maps the
pull request's changed paths to work:

- Rust tests: the touched crates and every crate that depends on them
  (nextest `rdeps(...)`). The build archives only those crates' test
  binaries (plus `ersatzrs-infra`/`ersatzrs-web` when the Teletext or Next job
  runs). Pure admin CSS, served scripts/assets, browser specs/helpers and the
  audited media presentation wrappers omit this archive and the Rust test job.
  Wrappers lose that exemption when their source shape gains native behavior.
  Mixed Rust modules and server functions keep native coverage. A selected
  general Rust filter that matches zero tests fails.
- The **Teletext 1.5** Rust job runs for teletext changes. The selector also
  reports affected base teletext specs, including cross-family consumers and
  the provider assertions in `teletext-decoder-health`. Heavy and full
  qualification execute the base suite in both browsers. Level 2.5 requires
  an explicit optional dispatch.
- **Automatic PR browser check.** Changes to admin pages, shared controls,
  served web assets, the web build or locked hydration dependencies run the
  standard admin smoke set (`SMOKE_SPECS` in `scripts/ci-domains.py`) in
  Chromium: `admin-route-contract.spec.ts` (every router page has hydration
  evidence), `hydration-startup.spec.ts` (startup with idle callbacks withheld,
  pending WASM and early navigation) and `island-hydration.spec.ts` (every
  island route returns HTTP 200 and hydrates without page errors). The set
  takes about a minute and contains no teletext-specific specs. It is required
  by `CI ok` when selected. Other ordinary PRs skip Playwright.
- `Next engine`: runtime/transport and shared pipeline inputs. The audited
  native audio-filter helpers do not select Next merely through FFmpeg crate
  membership; unknown reach still selects broad coverage.
  Changes confined to the add-on teletext page request or its existing tests
  select the contract crate, its Rust reverse dependents and Teletext 1.5.
  Changes to the shared add-on manifest or remote-stream contract also select Next.
- Preflight reports the affected general and teletext specs for targeted
  investigation and manual testing. A long list of affected specs still
  schedules at most the automatic standard smoke set. The full browser suites run
  during Heavy and full qualification.
- Admin page ownership is read from the sources by
  [`scripts/ci-browser-evidence.py`](scripts/ci-browser-evidence.py), not from
  a hand table. A spec belongs to the page modules whose routes it (or a helper
  it imports) names in `goto`, `href` or URL assertions, resolved through
  `admin/routes.rs`. A changed page file selects those specs, general and base
  teletext alike, instead of its whole area; a page helper, CSS module or
  shared primitive selects the pages that use its public items; a translation
  change selects the pages that show the changed `TextKey`s; a changed
  re-export or route line selects the items it names. The channel teletext
  page and its submodules keep their authoring, editor and runtime families.
  The application shell (`app.rs`, `layout/`, `style/`, hydration) selects the
  general specs that name an element id or `data-*` attribute only the shell
  renders, plus the hydration smoke set, which loads every route inside the
  shell; it no longer selects the base teletext browser suite. A shared
  primitive the shell uses selects those shell specs next to the pages using
  it. A server-function module without a reviewed area selects the pages that
  call it (and the shell specs when the shell calls it) instead of everything;
  modules with a reviewed area, teletext server functions and
  `server_fns/mod.rs` are unchanged. A module name several modules share
  counts only where the path before it fits. A module without a visible user,
  a shell that exposes no named element and a missing route table or base
  revision keep every required browser spec. A page that no spec names and
  no area claims selects only the hydration smoke set. A changed service or
  query module in `ersatzrs-app` or `ersatzrs-infra` without a reviewed area
  selects the pages of its admin users when every user of the changed public
  items (including crate-root wrapper methods) is admin code. A non-teletext
  machine API handler among those users adds the `ersatzrs-web` Rust tests
  instead (maintainer decision of 2026-11-11: no browser spec calls the API);
  any other user keeps everything. Repositories and other crates keep
  their area-wide selection. The evidence is static: a spec that
  reaches a page only by clicking, without naming its URL, is not selected for
  that page, and the weekly full run owns that residual risk.
- Build, toolchain and CI inputs, `ersatzrs-core`, `ersatzrs-domain`,
  migrations, shared Playwright infrastructure and any unmapped path select
  everything except the teletext checks (unless the change touches teletext), except the reviewed foundation ownership described above. New
  production inputs, deletions and unknown paths also retain
  this conservative fallback until ownership is reviewed. A new admin
  interface module (page, page helper, primitive or its CSS) is the exception:
  it is reachable only through a declaration, route or caller in the same
  change, so it is classified by its location like a modified file.

Preflight checks the complete paginated diff against the PR's event revision
before selecting jobs, including old paths of renames and added-file metadata.
Incomplete or stale metadata fails. Its summary shows domain reasons, filters
and product demand. `CI ok` checks an explicit required-job set against those
consumers; absent or inconsistent selection and unintended skips fail.
When a mapping proves too narrow, add
the missing path or spec to `scripts/ci-domains.py`; `scripts/ci-domains_test.py`
checks that every mapping names existing specs and crates, and that every
required spec has route evidence or a reviewed area. When a spec drives a page
without naming its URL, name the URL in the spec (for example with a
`toHaveURL` assertion after the click) so the evidence sees it.

Self-hosted browser jobs share one job-level concurrency group across PR,
full and recovery runs. GitHub queues them before assigning a runner, leaving
the other runner available for Clippy, audit and other work. `queue: max` retains
up to 100 pending jobs instead of replacing the previous pending job; running
jobs are not cancelled by this group. Overflow cancels the extra job and fails
required acceptance, rather than granting a pass. See
[GitHub concurrency](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency).
Explicit hosted jobs and automatic hosted fallback use run/attempt/matrix-specific
groups because their machines are independent. Matrix execution stays serial
within a run. Keep the host-wide TCP lock
([`scripts/e2e/host-lock.py`](scripts/e2e/host-lock.py), `127.0.0.1:18399`) as a
safety net for older workflow revisions and manual invocations. Those callers
can still make a new job wait inside a runner until all callers use the queue.
The scheduler group is repository-wide, not a reservation of one particular
physical runner; adding another browser host requires reviewing this grouping.

Actionlint 1.7.12 does not recognize the documented `concurrency.queue` field
([upstream issue 657](https://github.com/rhysd/actionlint/issues/657)). With that
version, lint using only the exact known-schema diagnostic exclusion below;
`scripts/e2e/host-lock_test.py` and `scripts/ci-build-artifacts_test.py` check
`queue: max`, noncancellation
and the evaluated self-hosted/hosted group identities. All other syntax,
expression and shell diagnostics remain fatal. Remove the exclusion when the
installed linter supports the field.

```bash
actionlint -ignore '^unexpected key "queue" for "concurrency" section\.' .github/workflows/ci.yml .github/workflows/ci-fast.yml .github/workflows/full-verification.yml
```


Open work-in-progress pull requests as drafts: follow-up pushes then cost the
fast lane only, and **Ready for review** starts the `pr` lane.

### Small and skipped runs are not full evidence

A green main run executes small checks and may point to earlier exact-tree PR
or full proof. Record both its provenance and the original behavioral evidence;
never count skipped jobs as fresh passes. For release qualification, find a
completed full run for the exact candidate SHA and inspect every required job
listed above, including the artifact check for the selected build method. The existing source-bound PR-proof and failed-job recovery tools
accept full runs dispatched directly through `ci.yml`; the weekly reusable
workflow is independently visible full-suite evidence, not a direct recovery
producer for those tools.

## Windows beta build measurements

The Windows beta tag and the read-only **Measure Windows beta build** workflow
use the same [build action](.github/actions/windows-beta-build/action.yml).
The manual workflow runs on `main` only. It builds and checks a disposable ZIP
on the Windows runner and has no publishing step. The tag workflow alone can
stage a draft. Keep all [downloaded ZIP checks](docs/how-to/publish-release.md#accept-and-publish-a-windows-beta-draft).

The action verifies the pinned tools before each use. Only the trusted Windows
release runner should write the following sibling directories of its checkout.

- `.windows-beta-tools` holds the two pinned tools and local SHA-256 stamps.
  A missing or mismatched tool is reinstalled with its locked dependencies.
- `.windows-beta-build-v1` holds Cargo intermediates per build variant through
  `CARGO_BUILD_BUILD_DIR`. The output directory stays at the workflow's
  `CARGO_TARGET_DIR`. The checkout must start without a prior site or Windows
  release directory. For a cold measurement or suspected corruption, move
  the relevant cache aside while the runner is idle. Monitor disk usage and
  prune obsolete caches between runs.

The native build uses a temporary detached checkout of the exact source SHA.
Only that copy's web library is restricted to `rlib`. The frontend keeps the
WASM target, rebuilds CSS explicitly, and merges public assets before the
server and site are verified together. A tag build uses four native Cargo jobs
and two frontend jobs, falling back to sequential two-job builds when less
than 32 GiB is available or the memory reading is unavailable.

Windows beta tags and manual builds default to `thin`. The four native
programs use ThinLTO and eight codegen units, including during sequential
builds. The frontend and other release workflows keep their existing profiles.

For a comparison, use the manual workflow on a fixed revision. Select
`optimized` for full LTO with the native `rlib` only or `baseline` for full
LTO with both native library formats. Select two, four or six native jobs
and use `serial` to disable overlap.
Compare runs with equivalent cache state and machine load. The summary records
elapsed time, the individual build durations and settings. The native job log
includes per-target completion times and Cargo freshness. Compare runtime
performance and validate playback before changing release compiler settings.

### Initial Windows measurements

One run per configuration on a 12-core Ryzen 9 5900X with 64 GiB RAM,
Rust 1.100.1 and the application sources from `6b1d8a34`. Durations are
minutes and seconds. Warm runs kept dependencies and forced workspace
recompilation with fresh output directories.

| Step | Before | After | Time saved |
|---|---:|---:|---:|
| Pinned tools, install vs verify | 16:57 | <1 s | 16:57 |
| Cold native build, two jobs, omit unused DLL | 93:38 | 76:09 | 17:29 |
| Sequential native and frontend, two jobs, cold vs warm | 94:02 | 84:18 | 9:44 |
| Warm build, overlap frontend and native | 84:18 | 70:50 | 13:28 |
| Warm parallel, two vs four native jobs | 70:50 | 67:44 | 3:06 |
| ThinLTO and eight codegen units | 67:44 | 24:13 | 43:31 |

The cold sequential estimate adds the separate native and frontend (17:53)
measurements. Six native jobs with full LTO took 69:22. The estimated tool
and compilation time fell from 128:28 with cold caches to 24:13 with warm
caches and ThinLTO. A first run must populate the caches. The totals exclude
queueing, tests, staging and uploads. Short playback probes cannot establish
equivalent runtime performance under load.

## Windows development

Windows contributors use [`run.ps1`](run.ps1) — a PowerShell 7+ port of
`run.sh` — invoked through the [`run.cmd`](run.cmd) shim so the same `dev` /
`build` / `serve` / `seed` / `log` subcommands work from any shell.

```powershell
.\run.cmd            # alias for `dev`
.\run.cmd dev        # build scanner companion + cargo leptos watch
.\run.cmd check -p ersatzrs-core
.\run.cmd test -p ersatzrs-core scheduling
.\run.cmd test-closeout
.\run.cmd build      # build scanner companion + web bundle, then run
.\run.cmd serve      # build scanner companion + cargo leptos serve
.\run.cmd seed       # seed the SQLite db from tests/fixtures/seed_admin.sql
.\run.cmd log        # Get-Content -Wait equivalent of tail -F
```

`run.cmd` calls `pwsh` (PowerShell 7+); install it with `winget install
Microsoft.PowerShell` if it's not on PATH.

`run.ps1` uses the managed `ffmpeg.exe` and `ffprobe.exe` under
`%USERPROFILE%\.ersatzrs\ffmpeg\current\bin` by default. To use a different
pair, set `ErsatzRS_FFMPEG__PATH` and `ErsatzRS_FFPROBE__PATH`.

`run.ps1 seed` shells out to the `sqlite3` CLI; `winget install
SQLite.SQLite` (or any other source of `sqlite3.exe` on `PATH`) covers the
prerequisite.

`cargo xtask smoke` always overrides the web listener to
`127.0.0.1:8409`. The ephemeral smoke executable therefore remains local and
does not require an interactive Windows Firewall approval.

## Dev loop (`run.sh dev`)

The wrapper first runs an incremental build of the `ersatzrs-scanner` binary in
the same Cargo target directory as the web host. The maintenance scheduler can
then launch that sibling binary for automatic library refreshes instead of
skipping due scans. `cargo leptos watch` subsequently recompiles the SSR binary
and the WASM bundle on every save and triggers a browser LiveReload via the
`reload-port = 3001` websocket configured in
`crates/ersatzrs-web/Cargo.toml` `[package.metadata.leptos]`.

- Edits inside `crates/ersatzrs-web/src/` rebuild in seconds.
- Edits inside `ersatzrs-infra`, `ersatzrs-core`, `ersatzrs-ffmpeg` trigger a
  full SSR binary relink — that takes longer (~20–60s warm).
- CSS edits go through `stylance` via `build.rs`. Save the `.module.css`,
  watch picks it up, the bundle regenerates into `public/bundle.css`.

If the browser does not auto-refresh, check that nothing else is bound to port
`3001` and that the page was loaded via `cargo leptos`'s server (not a stale
`cargo run --bin ersatzrs-web` from a previous session).

### Rerun only Rust tests after a fixture repair

A GitHub job rerun uses the original revision. To check a new revision while
reusing unaffected checks, dispatch the existing workflow with `test_only`:

```bash
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f test_only=true
```

This runs the general `Test` job, including progress and architecture validation,
but excludes the separately owned teletext and Next tests. Unrelated jobs are
skipped. Both runner pools execute the same archived workspace selection.
The run is titled `CI (Test only)` and cannot suppress a later full CI run through
the duplicate-run check. It is scoped test evidence, not full CI acceptance.
When deliberately preserving earlier checks, `[skip ci]` on the repair commit
prevents the automatic full PR run; the manual dispatch still checks that commit.

### Qualify the row 305 worker alongside full application CI

Run the full suite on the combined candidate branch:

```bash
gh workflow run ci.yml --ref integrate/ucu16-rows-297-305 -f runner=github-hosted -f qualify_next_candidate=true
```

CI packages the reviewed Next source for Linux x64, ARM64, ARMv7 and Windows
x64 one at a time. The Next engine job verifies the Linux package receipt,
exercises playback and checks that the troubleshooting ZIP contains the invalid
scheduled item and its outcome. The general Chromium job exercises the streaming
JWT migration. Packages stay attached to the run for 14 days. Managed worker
promotion is a separate decision under ADR 0135.

### Rerun only Next engine checks after a fixture repair

For a correction confined to the Next engine gate, dispatch its existing job:

```bash
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f next_engine_only=true
```

For the isolated subtitle-NUL fixture failure, add `-f next_case_set=subtitle-nul`
and the verified Rust `reuse_artifacts` reference. This selects exactly
`real_native_next_nul_extraction_and_existing_cache_preserve_selected_captions`
with its unchanged assertions and retains runtime staging plus both subsequent
Next playback smoke checks. It does not repeat the other passing Next tests.
The nondefault case set requires `next_engine_only=true`, uses a separate
concurrency group, and appears as `CI (Next subtitle-NUL recovery)`. The default
`next_case_set=all` preserves the complete selection.

The run is titled `CI (Next engine only)`. It runs the unchanged Next runtime
staging, regression tests and playback checks, while skipping unrelated jobs.
Its concurrency group is separate from normal CI, so it cannot cancel a full
run still executing on the same branch. Do not combine `next_engine_only` with
`test_only`: that dispatch fails before checkout or compilation.

A job rerun checks its original SHA; this dispatch checks the selected branch's
new SHA. Record both revisions when retaining unaffected earlier evidence, and
repeat any checks invalidated by the correction. This focused run cannot suppress
a later full run through Preflight and does not establish full green CI or
satisfy the exact-candidate release gate above.

### Retry the failed browser cases on a corrected revision

Use the default bounded recovery mode to run all 15 current cases per selected
browser in the Block preview, teletext authoring and editor specs. Run complete serial groups
so failures are rechecked with their predecessors and any followers that did not
run after the original failure, including both TCP publication cases.

```bash
gh workflow run ci.yml --ref <branch> -f runner=self-hosted -f browser_only=both
# Use browser_only=chromium or browser_only=firefox to recover just one project.
# Run the general Playwright suite on demand in both browsers:
gh workflow run ci.yml --ref <branch> -f browser_only=both -f browser_case_set=general
# Retry only the error-slate and real H.264/AAC preview cases:
gh workflow run ci.yml --ref <branch> -f runner=self-hosted \
  -f browser_only=chromium -f browser_case_set=channel-preview
# Retry only the complete Level 1.5 Firefox suite after runner interruption:
gh workflow run ci.yml --ref <branch> -f runner=self-hosted \
  -f browser_only=firefox -f browser_case_set=teletext-1.5
# Retry the two runtime failures and nine interrupted serial followers only:
gh workflow run ci.yml --ref <branch> -f runner=self-hosted \
  -f browser_only=chromium -f browser_case_set=teletext-runtime
```

This runs the selected browser jobs with the existing matched Leptos build,
pinned runtime staging and isolated application runner. The default `fixtures`
case set with `both` runs 30 cases; `channel-preview` runs two per selected browser.
`teletext-1.5` reuses the complete ordinary Level 1.5 suite filter, including
its serial groups, without selecting general or Level 2.5 cases.
`teletext-runtime` selects 11 exact current cases from source-caption delivery
and restart-flow: source-caption choice, active Next viewers, two localized
MPEG-TS settings cases, two shared-profile generation cases, the ordinary-URL
external-client case and four per-output delivery cases. Existing platform,
browser and external-client prerequisites remain unchanged; listed cases are
not necessarily executed when those prerequisites are absent. Other authoring,
editor and already-passing lifecycle cases are excluded. Each set runs
through the existing matrix with `max-parallel: 1`, preserving serial execution
and avoiding resource contention between browser projects. Heavy and full qualification require four
general/1.5 browser jobs. Level 2.5 is available by explicit dispatch. The `CI (Browser recovery)` title identifies
partial evidence and cannot suppress full CI through Preflight. Its
browser-specific
concurrency group preserves other running gates and case sets. On a shared host, wait for an
existing job of the same project to release its port before starting recovery.
Combining this mode with `test_only`,
`next_engine_only` or `teletext_only` fails before checkout or building.

Record the repaired SHA and the earlier full run when reusing unaffected
results. Browser recovery is scoped evidence; it does not establish full
green CI or satisfy the exact-candidate release gate.

## Inner-loop strategy (don't recompile the source 5×)

A single task often runs five *different* compilation graphs — and because Cargo
keys its cache on `(features × targets × profile × check-vs-build)`, each one
re-runs `rustc` over everything that differs. This is expensive on any disk,
and was especially brutal during the period this project's `target-dir` was
overridden to the `/mnt/f` (9p) scratch mount (see "Performance baseline"
below) — no such override is committed today, so `target-dir` resolves to the
default `./target` unless you add one yourself:

1. `cargo run --bin ersatzrs-web` — native binary.
2. `cargo clippy --workspace --all-targets` — adds test/example targets.
3. `cargo leptos build` — the `wasm32` target, an entirely separate triple.

Keep the edit loop cheap by **not** flipping configurations while iterating:

- **Logic/crate work:** `./run.sh check -p <crate>` (skips codegen *and*
  linking — linking the big binary to 9p is a major cost). Use `./run.sh test
  -p <crate>` as the required focused/local runner; append a test filter
  when one regression is sufficient. The checked-in `.config/nextest.toml`
  keeps running after failures, retries nothing, and reports tests slower than
  60 seconds in the final summary. Large teletext carousel/output fixture suites
  share a single nextest test-group slot in local and CI profiles: each complete
  500-display service retains several GiB of semantic preview state. Other test
  suites keep their normal concurrency. The self-hosted Test job uses four
  test slots. The [Next engine job](#next-engine-ci-check) uses at most two
  slots for isolated components. Both jobs execute archived tests. Avoid
  overlapping local heavy builds with CI builds because
  multiple web-crate compilers can exhaust the shared machine's memory and swap.
- **UI work:** `./run.sh dev` (`cargo leptos watch`) — keeps the SSR binary and
  WASM bundle in lockstep; never pair a standalone `cargo leptos build` with a
  separate `cargo run` while iterating.
- Run the full gate (`cargo clippy`, `./run.sh test-closeout`, `cargo leptos
  build`, `cargo xtask parity-check`) **once at
  closeout**, not per edit.

The agent edit hook formats a single Rust file when it can identify one. Run
`cargo xtask affected-checks` after a coherent edit batch, then run strict
Clippy on the affected crate with `cargo clippy -p <crate> --all-targets -- -D warnings`
before closeout. Do not run Clippy from a per-edit hook: it compiles a crate and
can repeatedly check unfinished intermediate edits. After staging Rust
changes and before committing, run `python3 scripts/check_new_clippy_allows.py --base HEAD` to check
new Clippy exemptions in the working tree. The CI Format job applies the same
policy to the full push or pull request diff. New `#[allow(clippy::...)]` and
`#[expect(clippy::...)]` attributes must be item-scoped and carry an inline
`//` explanation or a `reason = "..."` argument. Broad lint groups and
`#[allow(warnings)]` are rejected. Existing exemptions remain outside this diff
check; `cargo xtask clippy-ledger` tracks the existing inventory.

Nextest does not run doctests. `./run.sh test-closeout` therefore runs nextest
for unit/integration/binary tests and then uses Cargo only for workspace
doctests. Direct agent `cargo test` commands are blocked by the checked-in
Codex/Claude hooks; use the wrappers so focused testing cannot drift back to
Cargo. CI runs the same nextest selection through the `ci` profile
(`cargo nextest run --profile ci --workspace --lib --bins --tests`, ADR 0090),
which additionally writes a JUnit report so per-test durations are available as
a build artifact. Neither the local nor the CI selection runs doctests; only
`./run.sh test-closeout` adds them.

After a failed workspace run and focused recovery, use
`./run.sh test-closeout --doctests-only` (Windows:
`.\run.cmd test-closeout --doctests-only`) to execute the remaining doctest
component. This does not run unit/integration tests or claim a complete closeout.
Link the original run, focused recovery and doctest results when reusing
unaffected evidence; repeat any checks invalidated by the correction.

The closeout deliberately uses the sole supported SQLite graph. Historical
dual-backend feature combinations are not part of current development or
release acceptance.

### Optional: sccache (recommended if your target-dir sits on a slow disk)

[`sccache`](https://github.com/mozilla/sccache) caches *dependency*
compilations on a fast disk, so the unavoidable config switches above read
cached objects instead of recompiling `sqlx`/`leptos`/`mlua`. This matters most
if your own `target-dir` override points at a slow mount (as `/mnt/f` (9p) did
during the period referenced above) — with the current default `./target` on
ordinary local disk, the win is smaller but still real for the config-switch
cost described above. Local workspace crates keep incremental compilation;
sccache only caches the cacheable (dependency) units.

It is **opt-in and machine-local** — deliberately *not* added to the repo's
committed `.cargo/config.toml`, so CI runners and other contributors are never
forced to install it.

Do **not** force it via a machine-global `[build] rustc-wrapper`: that applies
the wrapper to *every* cargo process by every tool/user/sandbox on the machine,
including agents (e.g. Codex) whose environment cannot reach the cache owner's
`0700` cache dir — their builds then fail with permission errors. Scope it to
where it is usable instead:

- `./run.sh` enables sccache for its subcommands automatically when `sccache` is
  on `PATH` (it runs as the cache owner).
- To also cache the manual closeout gate (clippy and `./run.sh test-closeout`),
  `export RUSTC_WRAPPER=sccache` in your own interactive shell (`~/.bashrc`).
- Keep only the cache location in your global `~/.cargo/config.toml` `[env]`
  (inert unless `RUSTC_WRAPPER=sccache` is set), pointed at fast ext4, not the
  9p scratch disk:

  ```toml
  [env]
  SCCACHE_DIR = "/path/on/fast/ext4/sccache"
  SCCACHE_CACHE_SIZE = "30G"
  ```

Check it is working with `sccache --show-stats` (compile requests climb; cache
hit rate rises once the same dependency/feature union is built a second time).

`test` and `test-closeout` put the managed pair first on `PATH` and set
test-specific tool paths. They leave the application's runtime selection
unset for tests of managed acquisition. `check` does not select media tools.
If the pair is unavailable, ordinary Rust tests can still run. Start the server
with `./run.sh serve` or `.\run.ps1 serve` to acquire the managed package
before running media checks. Normal server startup retains managed
updates. Disposable test servers default to release `2.1.1` for acquisition.
Explicit tool paths take precedence. Ignored-only media tests require the
pair and export both tool paths for fixtures that need them.

For commands outside the wrappers, use `scripts/test-ffmpeg.sh cargo xtask smoke`
or `scripts/test-ffmpeg.sh ffprobe -version`. This requires the managed 9.1
pair or an explicit override and also sets the isolated server's paths.

## Profile tuning

The workspace `Cargo.toml` has these dev profile blocks (added so the dev loop
is usable, not blazingly fast — it's still a Rust + WASM project):

```toml
[profile.dev]
opt-level = 0
debug = "line-tables-only"     # smaller debuginfo, faster link
split-debuginfo = "unpacked"   # Linux only
incremental = true

[profile.test]
debug = 0                      # keeps the Windows web-test PDB below its limit

[profile.dev.package."*"]
opt-level = 1                  # all deps -O1: dev runtime ~2-5x faster

[profile.dev.package.mlua]
opt-level = 0                  # vendored Lua C build is slow; -O1 buys little

[profile.dev.package.sqlx-macros]
opt-level = 0

[profile.dev.package.ersatzrs-web]
debug = 0                      # keeps the native web rlib below MSVC's 4-GiB limit
```

Trade-offs:

- `opt-level = 1` for all transitive deps adds **~30s to a clean build** but
  makes mlua/sqlx/leptos runtime much snappier in dev. Worth it for the
  watch loop.
- `split-debuginfo = "unpacked"` shrinks the resulting `target/` and speeds
  up linking on Linux. On other OSes, drop or change this line.
- Test binaries omit debug information because it is not needed to determine
  outcomes and the large `ersatzrs-web` harness otherwise exceeds MSVC's PDB
  size limit on Windows. Panic messages and nextest diagnostics remain intact.
- The `ersatzrs-web` workspace package also omits debug information in dev
  builds. Its native RLIB exceeds MSVC's 4-GiB archive limit even with line
  tables only; dependencies retain their normal dev line tables.
- `target/` will be larger than before — the per-package optimisation level
  generates more codegen artifacts. Run `cargo clean` when `target/` grows
  beyond 60 GiB; between cleanups, use
  `cargo install cargo-sweep && cargo sweep --time 30` to prune stale
  artifacts while preserving the warm cache.

## Cross-compiling

**Private-period exception (maintainer decision, 2026-10-26):** only the three
Linux targets and Windows x64 are required. macOS x64/ARM64 build, crossbuild,
package, toolchain-installation and acceptance/runtime work is deferred; do not
start macOS runners or paid services. The macOS recipes below are retained for
future use only after explicit maintainer permission. A visibility change alone
does not authorize resumption. Existing macOS artifacts and evidence remain
unverified within their recorded scope. See [AGENTS.md](AGENTS.md#supported-platforms).

**Native ARM execution (maintainer decision, 2026-10-26):** until suitable
hardware becomes available, ARM64/ARMv7 operation is provisionally assumed from
retained build/package/emulation evidence. Actual native execution is deferred,
not verified. Keep both ARM build/package/emulation and CI coverage intact;
Docker/QEMU on an x86-64 host remains emulation and cannot close the retained
native proof obligation. The availability date is unknown.

ErsatzRS targets the same six RIDs as ErsatzTV (`linux-x64`, `linux-arm64`,
`linux-arm`, `osx-x64`, `osx-arm64`, `win-x64`). Targets are installed on
demand: CI installs the matching target per matrix cell, and locally you add
them with `rustup target add`.

For the targets the host can't compile natively, use
[`cross`](https://github.com/cross-rs/cross). Configuration lives in
[`Cross.toml`](Cross.toml). `cross` requires a working Docker or Podman, and
its containers ship the target stdlib already so no `rustup target add` is
needed when cross-building.

```bash
cargo install cross --git https://github.com/cross-rs/cross --locked

# Linux ARM64 (linux-arm64)
cross build --workspace --target aarch64-unknown-linux-gnu

# Linux ARMv7 (linux-arm)
cross build --workspace --target armv7-unknown-linux-gnueabihf

# Windows x86-64 (win-x64) — uses MinGW for cross-from-Linux verification.
# Native Windows CI runners use the MSVC target instead.
cross build --workspace --target x86_64-pc-windows-gnu
```

macOS targets are **not** supported by `cross`. After explicit permission to
resume, use a real native host with the reviewed deployment baseline:

```bash
cargo build --workspace --target aarch64-apple-darwin   # osx-arm64
cargo build --workspace --target x86_64-apple-darwin    # osx-x64
```

Notes:

- The workspace uses `reqwest` with `rustls-tls` only; no OpenSSL native libs
  are needed, so the default `cross` images work without `pre-build` apt
  packages.
- `SQLX_OFFLINE=true` is exported via [`.cargo/config.toml`](.cargo/config.toml)
  and passed through `Cross.toml`'s `passthrough` list. The shipped `.sqlx/`
  cache is required.
- `cargo-leptos` and the WASM hydration bundle are **only** built on the
  Linux host that ships the release. The other RIDs ship the SSR binary
  plus the prebuilt `target/site/` assets from that host build.

## Docker image builds

The Dockerfile uses BuildKit cache mounts and builds the local runtime image in
three build steps:

1. Use the current stable Rust slim image, matching the CI/release toolchain,
   then install the `wasm32-unknown-unknown` target and the pinned web asset
   tools. Copy only workspace manifests, `Cargo.lock`, `rust-toolchain.toml`,
   and `.cargo/config.toml`, then create temporary placeholder crate sources
   inside the image and run the release build for `ersatzrs-web` and
   `ersatzrs-healthcheck`. This fills Docker-managed Cargo registry/git and
   target caches keyed by manifests and lockfiles, then discards the placeholder
   workspace crate artifacts and fingerprints.
2. Copy the real workspace source and run the same release build again. Source
   edits then reuse the Docker-managed target cache, rebuild only the affected
   workspace crate graph, and copy the two shipped binaries out of the cache
   mount into `/workspace/target/release` for the runtime image.
3. Build the Leptos frontend with the same pinned toolchain used by the release
   workflow (`stylance-cli 0.8.2`, `cargo-leptos 0.3.6`,
   `wasm32-unknown-unknown`, `cargo leptos build --release --frontend-only
   --lib-features hydrate`) and verify that `public/bundle.css` plus
   `target/site/pkg` exist before the runtime stage is assembled.

Do not commit host-local Cargo cache paths or sccache settings into the
Dockerfile. The image build keeps `SQLX_OFFLINE=true` through
`.cargo/config.toml`, preserves the release profile, and copies
`ersatzrs-web`, `ersatzrs-healthcheck`, `site/`, and `assets/` into the runtime
stage. `cargo-leptos` already copies the `assets-dir` (`public/`) contents into
the top level of the site root alongside `pkg/` (`[package.metadata.leptos]
assets-dir = "public"` in `crates/ersatzrs-web/Cargo.toml`), so `site/` is
already the single merged admin-UI directory — the image does not ship a
separate `public/` copy. The Leptos runtime environment is set to
`LEPTOS_SITE_ROOT=/usr/local/bin/site`, `LEPTOS_SITE_PKG_DIR=pkg`, and
`LEPTOS_OUTPUT_NAME=ersatzrs-web` so the SSR binary references the bundled
hydration scripts. Managed FFmpeg is not bundled in the image; startup uses the
same state-directory download/update path documented in
[Configuration Reference](docs/reference/configuration.md).

The normal release bake target uses `Dockerfile.release` and consumes the
accepted release web-assets artifact rather than compiling frontend tools under
emulation. Its pinned Rust 1.100.1 Bookworm builder runs on the build host and
cross-compiles the three Linux targets with the same Bookworm GCC/sysroot
toolchains used by `docker/next-source.Dockerfile`. Keep the default SSR features,
SQLX offline mode, single Cargo worker, codegen units 16, LTO disabled and
unhashed Leptos output. Each target has a separate BuildKit target cache; both
dependency priming and the real build use the selected Rust target explicitly.
QEMU remains available for ARM runtime-image assembly and acceptance, which is
emulation rather than native ARM execution.

If a tagged image build fails, the existing `release-docker-recovery.yml` may
apply a corrected Docker recipe to the immutable accepted application tag. It
retains the original source, lockfile, matching web assets and pinned Next
distribution, and records both the application and recipe revisions in image
labels. Require the tagged source's complete applicable CI contract; optional
experimental Level 2.5 jobs do not become recovery prerequisites. Verify the
actual three-platform output and startup before publishing the application
draft. If the maintainer already published the archives, the explicit
`published_release` input accepts only the current latest stable release. Do not copy ordinary archive binaries into Bookworm without qualifying
their strong GLIBC imports: a newer build host can produce incompatible ELFs.

For application release 1.2.0 only, the maintainer deferred Docker image
building, publication and image acceptance on 2026-11-03. The three Linux
archives and Windows x64 retain their required package/runtime/CI gates. Keep
the corrected recipe and original image-timeout evidence; this exception does
not accept an untested image or require registry credentials for that release.

## Compile-cost notes

The two crates that dominate cold build time:

- **`mlua` with `vendored` (in `ersatzrs-core`)** — compiles Lua 5.4 from C.
  Required (controlled scripted-scheduling runtime). The C compile runs once
  per profile per target; switching profiles invalidates the cache.
- **`sqlx`** — declared once in `[workspace.dependencies]` so all four crates
  (`ersatzrs-infra`, `-web`, `-scanner`, `-scheduler`) share a single sqlx
  compilation with feature union `runtime-tokio,sqlite,migrate,uuid,macros`.
  `sqlx-macros` is held at `opt-level = 0` because optimisation buys nothing
  for proc-macro crates.

Common things that look like a "rebuild bug" but aren't:

- Touching anything in `ersatzrs-core` triggers an mlua relink path. This is
  expected — the Lua VM lives in `ersatzrs-core`.
- Editing a `.module.css` only regenerates the stylance bundle; if the page
  doesn't reflect the change, hard-reload the browser (cache).
- Adding a feature flag to any crate that pulls in `sqlx` recompiles sqlx
  with the new feature union. Keep features behind `[workspace.dependencies]
  sqlx` whenever possible.

## Common errors

| Symptom                                          | Likely cause                                            | Fix                                                                                       |
| ------------------------------------------------ | ------------------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `failed_to_cast_marker_node` in browser console  | Hydration DOM shape mismatch (conditional rendering).   | See [TEST.md](TEST.md) hydration rules — replace `cond.then(...)` with `style:display`.   |
| `wasm-bindgen` version mismatch                  | `wasm-bindgen-cli` and crate drifted after `cargo update`.| `cargo install cargo-leptos --locked`.                                                  |
| `cargo leptos: command not found`                | cargo-leptos not installed.                             | `cargo install cargo-leptos --locked`.                                                    |
| Server starts but admin buttons do nothing       | Page's interactive body is `#[component]`, not `#[island]`, OR the SSR binary and WASM bundle disagree on hashing (see "Hydration build consistency"). | See [TEST.md](TEST.md) hydration playbook; for the build-consistency case run `scripts/release/verify-web-bundle.sh`. |
| `failed to read hash file` panic / blank admin UI after release | "wasm checksum mismatch": server expects hashed `/pkg` names the bundle lacks. | See "Hydration build consistency" below.                                |
| `SQLX_OFFLINE`-related compile errors            | `.sqlx/` cache out of date after schema changes.        | `DATABASE_URL=sqlite://./tmp.db cargo sqlx prepare --workspace`.                          |
| FFmpeg missing / wrong version at startup        | Managed download disabled/failed and no compliant override or `PATH` runtime exists. | Re-enable downloads, pre-place the managed runtime, or set `ErsatzRS_FFMPEG__PATH` / `ErsatzRS_FFPROBE__PATH`. |

## Hydration build consistency (the "wasm checksum" trap)

The Leptos SSR server binary and the WASM hydration bundle **must come from a
consistent build**, or the admin UI silently fails to hydrate (buttons/dialogs
dead, lists non-interactive) even though the page renders. This has broken
several releases. Two distinct failure modes:

1. **Separate builds.** `cargo leptos build` produces a matched binary + WASM.
   Building the server separately (`cargo build --bin` / `cargo run --bin`
   after `cargo leptos build`) can yield a binary that is hydration-incompatible
   with that WASM. The dev recipe `cargo leptos build` then `cargo run --bin`
   works only because the binary defaults agree; prefer `./run.sh dev`
   (`cargo leptos watch`) or `./run.sh serve`, which keep them in lockstep.
   Debug cargo-leptos 0.3.6 also enables `--cfg erase_components` for both
   sides. A plain Cargo server lacks that flag: pairing it with the erased
   frontend can load every asset successfully and still fail on missing
   hydration marker nodes. Match component-erasure settings as well as source,
   features and server-function hash keys when assembling native candidates.
   The asset-presence gate does not replace an actual hydrated interaction.
2. **File-hashing mismatch ("wasm checksum mismatch").** cargo-leptos can hash
   `/pkg` asset filenames (writing `site/pkg/hash.txt`). If the WASM build and
   the running binary disagree about hashing, the server emits
   `/pkg/ersatzrs-web.<hash>.{js,wasm}` URLs the bundle does not contain (or
   panics with `failed to read hash file`). Hashing is pinned **off** in
   `crates/ersatzrs-web/Cargo.toml` (`[package.metadata.leptos] hash-files =
   false`) and in `.github/workflows/release.yml` (`LEPTOS_HASH_FILES: "false"`
   on **both** the web-assets and binaries jobs). Keep those in agreement.

**Structural gate:** `scripts/release/verify-web-bundle.sh` boots a built server
binary against a site-assets directory and fails if any `/pkg` asset the shell
HTML references does not resolve (HTTP 200). The release workflow runs it against
the real release artifacts (linux-x64) before publishing, so a checksum mismatch
fails the release instead of shipping. The gate binds only to loopback, defaults
to port 18479, and refuses an occupied port before starting a candidate. Set
`ERSATZRS_VERIFY_PORT` to another free port when needed. Windows cleanup resolves
the Git Bash process to its native PID and stops that candidate's process tree.
Run the offline port regressions with
`python3 scripts/release/test-verify-web-bundle.py`; on native Windows, use
Python with `BUNDLE_TEST_BASH` pointing to Git Bash's `bash.exe`. Under
Git Bash/MSYS it keeps POSIX paths for shell cleanup but converts every path
passed to the native Windows server into drive-letter form, so its temporary
SQLite database and assembled site are usable without a Firewall prompt. Run it
locally against any bundle:

```bash
ERSATZRS_WEB_BIN=target/release/ersatzrs-web \
ERSATZRS_SITE_ROOT=target/site \
  scripts/release/verify-web-bundle.sh
```

Heavy and full qualification run the required Playwright admin E2E suites
through `scripts/e2e/playwright-e2e.sh`, as one job per
suite and browser (see [TEST.md](TEST.md)). The wrapper first regenerates `public/bundle.css` with the
pinned Stylance CLI, because a clean checkout paired with a persistent Cargo
target can reuse the web build-script result without recreating that generated
file. After `cargo leptos build`, it synchronizes the complete authoritative
`crates/ersatzrs-web/public/` tree into the discovered site root and verifies
the CSS, preview bridge, and vendored Hls.js assets. This also keeps a
persistent Cargo target from reusing `site/pkg` without the configured
`assets-dir`. For a narrower island-only local smoke, use
`scripts/e2e/hydration-smoke.sh`. Release CI always keeps the structural web
bundle gate above.

## Performance baseline

Record measurements here when you change profile flags or `run.sh`. Format:
`<date> — <command> — <cold s> / <warm s>`.

### Focused test-runner pilot (2026-07-18)

With the all-features test binaries already warm (`cargo test --workspace
--all-features --lib --bins --tests --no-run` took 0.77s), two passing runs of
each runner produced:

| Runner | Run 1 | Run 2 | Mean |
| --- | ---: | ---: | ---: |
| `cargo test --workspace --all-features --lib --bins --tests --no-fail-fast` | 16.20s | 18.10s | 17.15s |
| `cargo nextest run --workspace --all-features --lib --bins --tests --no-fail-fast` | 6.23s | 4.91s | 5.57s |

Nextest 0.9.140 ran 914 tests across 51 binaries with 11 skipped. It was about
3.1x faster for this warm execution slice, but saved only about 11.6 seconds in
absolute terms. That supports the focused/local workflow while leaving CI and
the doctest-capable closeout on `cargo test`.

### Docker dependency layer cache (2026-06-26)

The 2026-06-25 healthcheck closeout measured
`docker build --target runtime` spending `24m02s` in the single in-container
Rust release build after the full source tree was copied. The Dockerfile now
primes Docker-managed Cargo registry/git and target caches before copying
source.

2026-06-26 — `docker build --target runtime --progress=plain -t
ersatzrs-docker-cache-proof .` — `1458.13s` / `7.52s` after a source-only
`ersatzrs-healthcheck` edit. The source-only rebuild reused the manifest prime
step and rebuilt only `ersatzrs-healthcheck` (`2.55s` Cargo time).

### Linker investigation (negative result, 2026-05-17)

> These numbers were measured when `target-dir` was the default `./target` on
> ext4. `target-dir` was later moved to the `/mnt/f` (9p) scratch disk, where
> small-file I/O is ~20–100x slower, so cold/warm costs are now dominated by
> disk I/O and config-switch recompiles — see "Inner-loop strategy" above for
> the current mitigation (sccache + one-config loop). The linker conclusion
> still holds; the baseline figures below do not.

The reported "10+ minute" builds are the **cold-rebuild path forced by an
oversized `target/`** (observed at 102–136 GB), not a linker problem — on a
healthy ext4 `target/` the cold cost is ~2.5 min and warm rebuilds are seconds.
Keep `target/` pruned: run `cargo sweep --time 30` routinely (prunes only
artifacts older than 30 days, preserves the warm cache) and reserve the heavy
`cargo clean` for when `target/` exceeds 60 GiB or when reclaiming all space.
See the disk-space note in
[CLAUDE.md](CLAUDE.md).

## Optional Next engine artifacts

Release archive staging requires Python 3.12 and access to the exact public
Next distribution selected by the canonical shared manifest,
`scripts/release/next-patches/manifest.json`. The UCU-12 managed pin selects
[Next v0.2.3 rs.6](https://github.com/bartdeijkers/ErsatzRS-next/releases/tag/next-54c6cb9-ersatzrs.6)
for Linux x64, ARM64, ARMv7 and Windows x64 in `bartdeijkers/ErsatzRS-next`.
macOS retains the original published rs.4 archives, URLs and five-patch identity;
its newer builds and acceptance remain explicitly deferred. The four rs.6
archives add copied-caption source-outpoint and selected-audio metadata fixes
to those five reviewed inputs under ADRs 0117 and 0128. All selected archives
are checksum-verified. Each archive records source, original/prepared lock,
patch and payload hashes. Application adoption acceptance is tracked separately
in the UCU-12 milestone; publication alone does not establish it.
The dependency assets are publicly downloadable without credentials. Package
staging verifies the pinned checksums and provenance; it never rebuilds Next.
`scripts/release/stage-next.py --rid <rid> --output <stage>/next` stages the
`ersatztv-channel` executable, its MIT license and `origin.json`. Archive
packaging then moves the executable (with `.exe` on Windows) to the package
root beside ErsatzRS, retaining only license/provenance in `next/`.
Windows packages also require `libvpl.dll` and `libvpl-LICENSE.txt` from the
same verified Next archive beside `ersatztv-channel.exe` at the package root.
Missing or invalid companions fail staging before the destination is published.
Linux ARM64 also stages the private `librockchip_mpp.so.1`, both licence texts,
README and API header from the same archive. Exact hashes, sizes and complete
inventory are required. The worker loads this owned library and checks real
codec readiness; unavailable hardware falls back to software. Native Rockchip
hardware acceptance remains explicitly unverified.
It checks archive and license SHA-256 values pinned in source and records
the selected asset, full pinned source revision and license hash. Staging rejects
an artifact whose revision differs from the canonical manifest's
`upstream_revision`, even when upstream replaces the mutable develop release.
Review upstream changes, validate the selected runtime and update the pin.
Application releases still require their own acceptance and green exact-SHA CI;
dependency publication needs its explicit maintainer authorization. Missing artifacts, invalid checksums or missing
licenses fail packaging. A new accepted snapshot requires new pinned hashes.
All six supported RIDs use the same upstream source and prepared lockfile.
Per-platform overrides retain the complete older macOS version, release tag
and patch list; acquisition, cache identity, Health and staging resolve these
together. macOS rs.4 does not contain the two rs.6 corrections. Source and
lockfile hashes are pinned alongside archive hashes; altered provenance
fails staging. Reproduction instructions are below. The former unmodified
ARMv7 source helper remains available for future patch retirement, but refuses
the active patched pin. Ordinary application packaging downloads existing
artifacts and never rebuilds Next. Docker runs from the host without mounting
its socket in a container.
Run `python3 scripts/release/test-stage-next.py` for offline
archive, provenance and failure-path regressions.

Docker builds use a separate build-host Python stage and copy the channel
executable into `/usr/local/bin`, retaining license/provenance under
`/usr/local/bin/next`; Python is not added to the runtime image. Bake
passes `VERSION` as `NEXT_RELEASE_REFRESH` for explicit cache refreshes;
archive hashes remain fixed. Before a Docker build, stage the snapshot on the
host using the exact current tag (not a mutable upstream release):

```sh
gh release download next-54c6cb9-ersatzrs.6 \
  --repo bartdeijkers/ErsatzRS-next --dir .next-snapshot
```

The gitignored directory is copied only into the staging layer; runtime
images receive the selected executable, license and provenance. For repeated manual builds of the same
version, use `--no-cache-filter next-official` with buildx, or change
`--build-arg NEXT_RELEASE_REFRESH=<build-id>`.

Engine selection and process supervision follow
[ADR 0095](docs/adr/0095-native-pipeline-instead-of-ersatztv-next-engine.md).
Current playback acceptance and approved platform debt are recorded in the
[structured progress records](docs/progress/README.md); a successful artifact
staging test does not prove playback acceptance.

### Temporary Next source corrections (ADRs 0116 and 0117)

The reviewed dependency retains the live RTSP buffering and scheduled-image
lifetime corrections. Each patch has independent upstream retirement criteria;
application milestone and release gates remain separate. Prepare its exact
reviewed source with:

```sh
python3 scripts/release/prepare-next-source.py \
  --source-archive tmp/next-source.tar.gz --output tmp/next-reviewed-source
python3 scripts/release/test-prepare-next-source.py
python3 scripts/release/test-package-next-source.py
```

The source archive must match `scripts/release/next-patches/manifest.json`.
Preparation checks the source archive, Cargo.lock and each patch SHA-256,
applies patches without fuzzy context fallback, and writes
`ersatzrs-source.json`. Build all platform packages from this same source with
the recorded distribution version; preserve source/patch provenance, licenses
and Windows companions. A prepared source tree alone does not prove package
or playback acceptance.

For UCU-11's v0.2.2 source, the versioned review manifest is
`scripts/release/next-patches/v0.2.2/manifest.json`. The existing preparation,
packaging and macOS source workflow apply. Both explicitly authorized macOS
jobs pass in source-candidate run 38542065540. The maintainer separately approved
publication of the exact six-RID `next-4a0b59a-ersatzrs.1` dependency release;
all 20 assets pass anonymous download/checksum checks. The canonical shared
manifest selects these published packages. Integrated Linux/Windows acquisition,
managed restart, bundled startup, decoded playback and required local UCU-11
gates pass. Remote push and associated CI follow acceptance, with failed specific
CI jobs retried individually. Application release remains separate;
approved hardware/ARM/macOS application debt remains explicitly unverified.

For UCU-10's v0.2.1 successor, the reviewed source manifest is
`scripts/release/next-patches/v0.2.1/manifest.json`. Pass it with `--manifest`
to both source preparation and packaging. Its exact Windows companion hashes
apply only to that reviewed source. UCU-10 adopted all six verified packages;
that delivered main integration remains distinct from local UCU-11 development.
The separately authorized `next-7f75012-ersatzrs.1` dependency release remains
public; all20 assets pass anonymous download/checksum acceptance and real
Linux/Windows cold acquisition. Use
`stage-next.py --snapshot-dir` with the verified package directory for offline
staging. Future dependency publication still requires maintainer instruction.
The existing macOS candidate workflow can select this manifest through its
`review_manifest` input. Dispatch, push and publication still require the
maintainer's instruction; choosing a source manifest does not run CI.

Package the built executable and license directory with
`scripts/release/package-next-source.py`; supply the generated source provenance,
RID and build's exact `rustc --version`. It verifies licenses, patch provenance
and Windows companions, records each payload hash, and refuses to overwrite an
existing archive. The candidate macOS workflow builds both supported targets
and uploads artifacts without publishing a release. macOS binaries receive an
ad-hoc signature for loader integrity; rebuilt executables do not inherit the
upstream publisher's signing/notarization identity.

Reproduce a Linux payload with host Docker and a directory containing the
checksum-pinned `source.tar.gz`:

```sh
docker buildx build --file docker/next-source.Dockerfile \
  --build-context next-source=tmp/next-source-input \
  --build-arg NEXT_TARGET=armv7-unknown-linux-gnueabihf \
  --output type=local,dest=tmp/next-source-output .
python3 scripts/release/package-next-source.py \
  --payload tmp/next-source-output \
  --source-provenance tmp/next-source-output/ersatzrs-source.json \
  --rid linux-arm --output tmp/next-packages \
  --rustc "$(cat tmp/next-source-output/rustc-version.txt)"
```

The same recipe accepts `x86_64-unknown-linux-gnu` and
`aarch64-unknown-linux-gnu` with their corresponding package RIDs. It builds
only the Next channel executable, keeps the upstream lockfile, uses the
reviewed Rust/Bookworm base and checks the GLIBC 2.36 ceiling. Windows uses
the prepared source with the manifest's `rust_toolchain` (1.100.1 for new
builds) and MSVC:
`cargo +1.100.1 build --locked --release --all-features --target x86_64-pc-windows-msvc --bin ersatztv-channel`.
Use the explicit compiler selection for source builds and provenance
(`rustc +1.100.1 --version`): an upstream `rust-toolchain.toml` may select a
different compiler whose cross-target standard libraries were not installed.
Set `ETV_VERSION` to the prepared provenance's `distribution_version`, and
package the resulting executable and source license with the exact verified
`libvpl.dll` and `libvpl-LICENSE.txt` companion hashes enforced by the packager.
The previous unmodified ARMv7 helper refuses a patched pin to prevent
accidentally shipping an unpatched executable under the new distribution.

For an unpublished reviewed candidate, add
`--build-arg NEXT_REVIEW_MANIFEST=v0.2.2/manifest-sourceout-candidate.json`
to the Docker invocation and pass the same manifest under
`scripts/release/next-patches/` to the packager's `--manifest` option. The default
still selects the accepted distribution. Candidate packaging does not change
managed runtime selection or authorize publication.
The existing macOS candidate workflow also exposes this reviewed manifest as
a manual input. An authorized run using it builds both macOS candidate
artifacts; workflow dispatch, remote source transfer and publication still need
explicit maintainer authorization. Adding the choice does not run a job.

For every Next revision update, first prepare the comparison with
`--unpatched` and run the existing
`real_next_direct_http_and_rtsp_preserve_audio_and_source_clock` and
`real_next_rtsp_handoff_preserves_tracks_and_stops_padded_audio_at_video_eof`
application regressions. Review the upstream diff and run compatibility
acceptance. When an equivalent upstream correction passes, remove the patch
from the build and manifest, return to verified official artifacts where
available, and resolve ADR 0116's retirement debt. Retain the regression tests.
If upstream still fails, record the new unpatched evidence and explicitly
review the patch for that revision; changing the source pin alone is rejected.

For package cleanup, retain the accepted snapshot, current candidate and any
artifacts required by release recovery or the chosen rollback. Check references
and active processes first; verify duplicate payload hashes before deleting
their local copies. Remove a published dependency snapshot only after no
retained consumer requires it. Test logs and provenance remain useful even
after obsolete binaries are removed.

## Intel container userspace verification

The Docker `intel-media` stage builds the matched, checksum-pinned sources in
`docker/intel-media-sources.json` on Debian Bookworm. It is independent of the
Rust/WASM graph and uses two build jobs by default. Only `linux/amd64` receives
Intel libraries; the ARM stages produce no Intel binaries. Shared libraries
are stripped before copying them into the runtime. Build tools remain in the
intermediate image. Native installs still use their host GPU drivers.

After changing this stack, verify its loading in the production runtime base:

```bash
docker build --platform linux/amd64 --target intel-media -t ersatzrs-intel-build:test .
docker build --platform linux/amd64 --target runtime-base -t ersatzrs-runtime:test .
docker build --platform linux/amd64 -f docker/verify-intel-media.Dockerfile .
```

Repeat `runtime-base` builds for the release Dockerfile and the supported ARM
platforms. For the alternate `docker/Dockerfile`, use the probe's
`--target loader-check`: its existing Mesa Vulkan packages depend on Python,
whereas the default probe additionally requires the minimal runtime to omit it.
The loader probe checks the shipped driver, VAAPI, Gmmlib, dispatcher
and QSV runtime without adding build dependencies to the runtime image. This
proves packaging and symbol resolution; hardware acceptance additionally needs
an exposed render device, successful application capability/health checks and
a decoded hardware transcode. Source device IDs alone do not prove playback
on a particular GPU. The full application image retains the existing matched
SSR/WASM and managed FFmpeg verification requirements.
