# Full CI performance plan

Improve elapsed time to a successful `CI ok` for ordinary full verification.
Track total runner minutes and time to the first actionable failure alongside it.
Use the existing weekly full lane, job summaries, Playwright JSON, nextest JUnit
and artifact manifests. The [CI lane definitions](../BUILD.md#ci-lanes) and
[release-candidate gate](../BUILD.md#release-candidate-ci-gate) own coverage.
The [PR performance target](domain-scoped-pr-ci.md#8-performance-measurement-and-acceptance)
applies to a different workload.

## Starting measurements

| Evidence | Elapsed | What it measures |
|---|---:|---|
| [Successful full verification, December 8](https://github.com/bartdeijkers/ErsatzRS/actions/runs/48042640846) | 4 h 05 min | Four serialized browser jobs took 3 h 01 min, about 74% of elapsed time. The artifact producer took 26 min 50 s, general Rust tests 7 min 45 s, Teletext Rust 9 min 38 s and Next 28 min 08 s. Some jobs overlapped. |
| [Browser recovery, December 11](https://github.com/bartdeijkers/ErsatzRS/actions/runs/48749992723) | 3 h 02 min | Four browser jobs took 3 h 00 min together and passed 896 cases. This run reused artifacts and skipped Rust execution and Clippy. |
| Local Firefox A/B, December 11 | 307.3 s → 283.2 s | One passing run per variant of Scripted authoring with JavaScript and the dark theme. Same local server and test, with only the WASM custom `name` section removed for the second run. All retained section payloads and their order matched. |

The verified December 11 CI module contained 109.8 MB, including 82.7 MB of
debug names. On the local build, Firefox transferred the full module on 152
observed requests in the baseline and twice in the corresponding 152 requests
with the smaller module. The measured case saving was 24.1 s (7.8%).
The whole-suite saving still needs measurement.

## Implementation order

1. **Baseline complete.** The December 11 run establishes the four-browser
   baseline for the producer trial. The December 8 full run supplies context
   for the build and runtime jobs. Record the source, artifact reuse, runner,
   cache conditions and capacity-dependent skips alongside the next comparison.

2. **Trial a smaller WASM artifact at the producer.** The producer change
   removes the custom `name` section before manifest generation and packages
   the original module separately for diagnostics. A local replay used the
   verified web archive from producer `48653672527`, attempt 1, consumed by
   the December 11 baseline. The staged module shrank from 109,805,874 to
   27,100,238 bytes. All 13 retained section payloads and the other 67 files
   matched. The ordinary consumer restored the archive and rejected a one-byte
   modification. Both Chromium traces retained the navigation, field edits,
   Save action and test-source locations. With fresh isolated databases and
   one case per browser, the Firefox Scripted authoring case went from 300.275
   to 276.412 seconds (7.95% faster). The hydrated Chromium control passed in
   0.875 and 0.676 seconds. All four executions passed on the first attempt.

   Once the workflow change is integrated, use a freshly built web artifact
   for the next full verification. Compare all four browser job times, case
   identities, skips, failures and retries against the December 11 baseline.
   Include the producer's diagnostic upload in end-to-end time and runner
   minutes. Keep the change when the browser total improves beyond observed
   variation and diagnostics remain usable.

3. **Reduce repeated work in the expensive browser specs.** Rank specs by
   cumulative time across cases and browsers. The December 11 Scripted authoring
   spec consumed 23 min 06 s across both browsers. Profile it first, then the
   Firefox channel-profile cases (about 166 s each with JavaScript).
   Measure navigation, hydration polling, fixture setup and assertions in a
   representative trace. Change one demonstrated cost, such as a redundant
   navigation to the same state or polling well past the readiness signal.
   Replay the affected JS/no-JS, theme, locale and browser variants and compare
   their assertions and artifacts. Preserve both channels, publication states,
   screenshots, DB isolation, serial groups and the browser host lock.
   Close the trial when the same behavior is proven faster or the trace shows
   the remaining time is intrinsic.

4. **Separate real timing requirements from fixture setup.** The general
   add-on failure/retry case took 140–146 s. It exercises automatic backoff
   and a user-triggered retry. The Chromium future-scope restart case took
   176.5 s and crosses a real 72 s UTC interval. Keep the end-to-end proofs.
   Inspect the separate legacy-draft case for time spent recreating a failed
   draft before its first relevant user action. Trial a prepared fixture only
   if it reproduces the persisted failure, revision and retry semantics and
   the existing real failure test still owns that transition. Compare the
   resulting UI, provider invocation and database evidence. Keep real expiry,
   provider pacing and safety timeouts intact.

5. **Optimize the next measured full-run bottleneck.** In the December 8
   producer, building the smoke server and archiving Rust tests shared a
   20 min 41 s step. Within Next, components, decoding and HTTP EOF shared a
   24 min 44 s step. Use current step logs and JUnit timings to separate
   compilation, linking, archiving, fixture setup and real playback. Select
   the largest remaining contributor on the current critical path. Trial one
   correction only where the data shows duplicate work or avoidable waiting.
   Compare warm builds with warm builds and reused artifacts with reused
   artifacts. Preserve archive capabilities, integrity verification, pinned
   runtimes and shared-host capacity limits. If Next already overlaps the
   browser jobs successfully, count only the elapsed time its finish adds.

6. **Validate the combined result.** Use the next comparable scheduled full
   run to compare wall time, runner minutes, browser jobs and first failure
   timing when available. Compare executed test identities and skips per job,
   including speed-sensitive playback and the four required browser suites.
   Confirm every required job and `CI ok` passed. Report the measured delta
   with its runner, source and cache qualifications. If the difference is
   inside normal run-to-run variation, use the next comparable scheduled run
   before attributing a saving. Revert any trial that loses coverage,
   introduces flakiness or degrades required diagnostics.
