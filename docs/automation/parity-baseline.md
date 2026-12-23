# ErsatzTV parity baseline (pinned)

Parity gaps are measured against a **fixed ErsatzTV upstream snapshot**, not
against ErsatzTV's moving `main`. This pin is the single source of truth for
"how far ErsatzRS has to reach." The [daily progress
routine](daily-progress-routine.md) and every generated [goal
prompt](gap-prompt-rules.md) MUST honor it.

## Pin

| Field | Value |
| --- | --- |
| **Upstream repo** | `https://github.com/ErsatzTV/legacy` |
| **Pinned commit** | `5af9a8265a10c4eed60f5bdba1c2bfc883cba1ac` |
| **Commit subject** | `prep for release v26.17.0` |
| **Commit URL** | https://github.com/ErsatzTV/legacy/commit/5af9a8265a10c4eed60f5bdba1c2bfc883cba1ac |
| **Status** | Active baseline ("for now" — advance deliberately, see below) |

## Rules

These rules govern ordinary baseline gap discovery. Explicit catch-up tasks
use the exception below to inspect and reconcile one post-pin commit, with
behavioral debt in its owning parity record. They do not authorize the daily
routine to select post-pin work or advance the pin.

1. **Scope of a "parity gap":** a behavior is only in scope if it exists in
   ErsatzTV **at the pinned commit**. Anything ErsatzTV adds upstream **after**
   this commit is **out of scope** until the pin is advanced — do not flag it as
   a gap, do not write a goal prompt for it, and do not regress a `Ported`
   feature because upstream moved on.
2. **Reading source:** when reading ErsatzTV under `$ERSATZTV_SRC/`, the routine
   must first ensure that checkout is at the pinned commit
   (`git -C "$ERSATZTV_SRC" rev-parse HEAD` equals the **Pinned commit** row in
   the table above). Outside catch-up mode, if it is not, check it out
   (`git -C "$ERSATZTV_SRC" fetch && git -C "$ERSATZTV_SRC" checkout <Pinned
   commit>`) before evaluating gaps. Always read the SHA from that table, never
   from a copy elsewhere: catch-up advances the pin one row at a time, so any
   duplicate goes stale and would silently pin the tree to an older snapshot. If
   the checkout cannot be pinned, report that and **do not** emit parity changes
   from a mismatched tree.
3. **Goal prompts** must instruct the implementing agent to read ErsatzTV source
   at this commit, and must not introduce ParityDebt sourced from post-baseline
   upstream work.

## Advancing the pin

Bumping the baseline is an explicit, reviewed action — never automatic:

1. Edit the **Pinned commit** / **Commit subject** / **Commit URL** rows above to the new SHA.
2. Re-run the routine; it will re-evaluate gaps against the new snapshot.
3. Record the bump in `docs/progress/sessions.ndjson`.

The Pin table is the only authoritative record of the current pin. Do not copy
that value into rules, prompts, plans or parity records; reference the table
instead. The catch-up ledger's fixed `Initial pin` is a different, historical
anchor for the ledger range and stays as written.

The daily routine must **not** advance this pin on its own.

## Catch-up mode

The maintainer fixed UCU-09's target on 2026-10-06 at upstream release
`v26.11.1`, commit `46118d43313b7828780fbfcfb46e980390ea8b0d`, ledger row208.
UCU-09 has **208 accepted and 0 pending in-scope rows**. This supersedes the
2026-09-19 moving-tip rule. Verify the release tag when refreshing upstream;
retain later commits as post-v26.11.1 work without extending or reopening UCU-09.
Fetching refs never advances the parity pin.

UCU-10 accepted rows209–232 through v26.11.2 and was delivered through PR105.
UCU-11 accepts rows233–236 through fixed v26.11.3 on2026-10-15: **236 accepted,
0 pending** across UCU-00–11. The Pin table advances with their reviewed ordered
dispositions after required local acceptance. Approved hardware/platform debt
remains explicitly unverified. Substantive source review uses exact git show
revisions; the shared upstream checkout is preserved to avoid disrupting other
work. Ordinary gap discovery still requires the checkout identity check above.
Remote application push and associated CI are authorized after local acceptance;
retry only failed specific CI jobs. Application release remains separate.

UCU-12 accepts rows237–254 through fixed v26.11.4 on2026-10-25:
**254 accepted,0pending** across UCU-00–12. The terminal tag/SHA and every
ordered subject are verified; required local gates and source-bound composed
CI recovery pass. Milestone ucu-12 owns exact evidence and retained negatives.
The maintainer permits closure with explicit unverified macOS/runtime and
hardware debt; supported targets remain. Latest delivery scope is CI and
source push/merge into remote/main only, without another release or later
catch-up work. The shared upstream checkout remains untouched.

UCU-13/14/15 accept the ordered rows255–285 through fixed v26.12.0 on
2026-11-08. All285 observed rows are processed,0 pending. This advances the
Pin table after required local acceptance, full source-bound CI recovery and
eligible PR CI; PR125 delivers the source into main. Milestone ucu-15 owns
exact source/runtime/package/CI identities and original failures. Row271's
Windows advisory applicability remains Deferred by maintainer approval and
explicitly unverified; processing its disposition does not assert a security
fix or non-applicability. Native remains supported/selectable alongside Next.
Existing native ARM, macOS and unavailable-hardware debt is not upgraded.
Published runtimes are FFmpeg2.0.10/Next0.2.5; this closure does not publish an
application release or Docker image or replace an operator installation.
Retained source/evidence: tmp/evidence/ucu13-15-v26.12.0/. Later upstream
commits remain outside this completed goal until explicitly selected. The shared
upstream checkout remains untouched; ordinary gap discovery must verify the new
Pin table before reading a checkout, as required above.

UCU-16 accepts rows286–289 on 2026-11-13 through its fixed terminal
revision in the Pin table: **289 processed,0 pending** in the approved window.
Milestone ucu-16 owns the complete source audit, persisted Classic corrections,
approved ADR0098 fallback, four required private package/runtime scopes and
full source-bound CI 43287157728 plus eligible source PR149 CI.
Source237008bd includes the separately merged rustix and main dependency/subtitle
updates. Original failures and exact package/test identities remain retained.
Native and Next stay selectable. Native ARM/macOS/hardware debt and the existing
YAML chapter-expression gap remain unverified/open under their respective owners.
Rows290/291 come afterward by explicit maintainer instruction; this closure
neither processes them nor authorizes a later-tip chase, release or installation.
The shared upstream checkout remains untouched; ordinary gap discovery checks
this authoritative Pin table before selecting source.

The UCU-16 continuation accepts rows290–296 on 2026-11-18 through the fixed
terminal in the Pin table. The ledger has **296 processed and zero pending
in-scope rows**. The qualified source preserves Native and Next outputs,
selected international tracks, persisted schedules and the
four required private application packages. Source PR165 landed as24c1fe6e.
Milestone `ucu-16-continuation` owns exact full CI, ordered review, runtime
acquisition and original failures. Native ARM and other platform deferrals
retain their approved scopes.

The UCU-16 v26.13.0 window processes rows297–309 through upstream release
v26.13.0 (tag target verified on 2026-11-21). The ledger has **309 processed and
zero pending in-scope rows**. The maintainer approved advancing the Pin table on
2026-11-21. The row305/307/308 Next worker (upstream Next v0.2.7, aa0aedb5,
all twelve ErsatzRS patches) qualified on all four required targets in the PR189
CI and is published unchanged as release next-0.2.7-aa0aedb5-ersatzrs.1.
Managed playback adopts it under ADR 0135 in the same delivery as this pin.
Row271's Windows advisory is closed as not applicable by maintainer decision
(2026-11-21). Native ARM, macOS and unavailable hardware retain their approved
deferrals.

The v26.14.0 window processes rows310–314 through upstream release v26.14.0
(tag target 1374aaf3 verified on 2026-11-26) plus the post-release tooling row314.
The ledger has **314 processed and zero pending rows**. Rows310–312 move upstream
Next to v0.2.8 (9d4635cf); the worker with all twelve ErsatzRS patches qualified on
all four required targets in the PR210 CI and is published unchanged as release
next-0.2.8-9d4635cf-ersatzrs.1. Managed playback adopts it under ADR 0135 in the
same delivery as this pin, under the daily catch-up routine's release follow-through.
Native ARM, macOS and unavailable hardware retain their approved deferrals.

Row315 (575e83b5, after v26.14.0) moves upstream Next to v0.2.9 (e9c1a7be). The
worker with all twelve ErsatzRS patches qualified on all four required targets in
the PR224 CI, is published unchanged as release next-0.2.9-e9c1a7be-ersatzrs.1 and
is adopted for managed playback on 2026-12-02. The pin stays at v26.14.0 until the
next upstream release.

The v26.15.0 window processes rows315–322 through upstream release v26.15.0
(tag target cad89684 verified on 2026-12-08) plus the post-release rows323–327.
The ledger has **327 processed and zero pending rows**. Row320 moves upstream Next
to v0.2.10 (082ecb35); the worker with all twelve ErsatzRS patches qualified on all
four required targets in the PR241 CI, is published unchanged as release
next-0.2.10-082ecb35-ersatzrs.1 and is adopted for managed playback on 2026-12-06. On 2026-12-09 it is rebuilt with Rust 1.100.1 and patch 0014 (serde
1.0.230, serde_json 1.0.157), qualified in PR 263 and adopted as
next-0.2.10-082ecb35-ersatzrs.2.
Row318's Vulkan acceleration is ported in PR245, so the pin advances to v26.15.0
for the ErsatzRS 1.5.0 release under the daily catch-up routine's release
follow-through. Native ARM, macOS and unavailable hardware retain their approved
deferrals.

The v26.16.0 window (UCU-18) processes rows323–336 through upstream release
v26.16.0 (tag target 00de74f7 verified on 2026-12-13). The ledger has **336
processed and zero pending rows**. Row335 moves upstream Next to v0.2.11
(b4bb136f); the worker with eleven ErsatzRS patches qualified on all four required
targets in the PR297 CI (run 49074433913), is published unchanged as release
next-0.2.11-b4bb136f-ersatzrs.1 and is adopted for managed playback on 2026-12-13,
so the pin advances to v26.16.0 for the ErsatzRS 1.6.0 release under the daily
catch-up routine's release follow-through. Native ARM, macOS and unavailable
hardware retain their approved deferrals.

The v26.17.0 window (UCU-19) processes rows337–343 through upstream release
v26.17.0 (tag target 5af9a826 verified on 2026-12-23). The ledger has **343
processed and zero pending rows**. Row342 moves upstream Next to v0.2.12
(c020b7ee); the worker with twelve ErsatzRS patches qualified on all four required
targets in the PR328 CI (run 51262267340), is published unchanged as release
next-0.2.12-c020b7ee-ersatzrs.1 and is adopted for managed playback on 2026-12-23.
Row341's FFmpeg 9.1 live HLS start-time fix is delivered by the ErsatzRS-ffmpeg
2.1.1 runtime successor (maintainer decision 2026-12-22), so the pin advances to
v26.17.0 for the ErsatzRS 1.7.0 release under the daily catch-up routine's release
follow-through. Native ARM, macOS and unavailable hardware retain their approved
deferrals.

At each start, print the pin, last processed ledger row (initial pin when no
rows are processed), and upstream HEAD. Stop on disagreement; do not
automatically checkout or change the pin to repair it. Then fetch the upstream target while
leaving HEAD pinned. Stop on fetch failure or non-prefix history instead of
silently using a stale target or rewriting processed rows.

The pin advances only through reviewed ledger steps, never through the daily
routine or an unreviewed baseline bump. The maintainer authorized ordered
batching of compatible rows201–208 on 2026-10-07; each row still needs its own
justified disposition and acceptance evidence. Land the filled rows and terminal
pin/subject/URL together only with maintainer commit authorization, then move
the clean upstream checkout to that SHA. Bootstrap leaves the pin intact. Milestone acceptance and evidence live in
`docs/progress/milestones.toml`; ADR 0095 accepts the conditional new-channel and
standalone-preview Next default with bundled or verified automatic acquisition.
The owning milestone records completed local acceptance and separate delivery status.

The active catch-up procedure uses direct substantive Codex review under the
maintainer's 2026-09-20 decision; Claude review is not a current gate. AMM-N-03
acceptance remains required before the first upstream step. Bootstrap review
and validation do not complete that prerequisite.
