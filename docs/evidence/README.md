# Validation reports

From a Papercut checkout with the usual development dependencies installed, choose one command per run.

```sh
node scripts/evidence/collect.mjs frontend
node scripts/evidence/collect.mjs chromium
node scripts/evidence/collect.mjs search
```

Each command prints the path to a new `.cache/evidence/<suite>-<unique>/results.json`. The collector uses Node built-ins and the project's existing runners. It runs outside the app. Local commands do not upload results.

- **frontend** runs Vitest with the CI exclusion for browser fixtures.
- **chromium** runs the browser fixtures serially. Set `CHROME_BIN` if necessary. A wholly skipped run provides no passing evidence.
- **search** runs the [fixture evaluation](../search-validation.md) including its frontend check and offline Cargo test. Prepare the native development environment and Cargo cache first. The command directs the raw output into its own temporary file so an old report cannot mask a failed run.

To summarize an existing report from `npm run test:search-eval`, pass its path explicitly. The adapter checks the fixture checksum, version and counts and preserves the recorded source commit. Private library exports and reports without a commit are unsupported.

```sh
node scripts/evidence/collect.mjs search dist/search-v2-evaluation.json
node scripts/evidence/collect.mjs validate path/to/results.json
node --test scripts/evidence/*-selftest.mjs
```

Replace the validation placeholder with the printed path. Validation and self-tests require only Node. The [JSON Schema](results.schema.json) describes the interchange format. The built-in validator also checks canonical UTC timestamps, test count arithmetic and consistency between the status and counts. Validating a failed report succeeds when the file is well formed.

## Interpreting v1

Each report captures one suite. `sourceCommit` is the checked-out HEAD for Vitest or the evaluator's commit for search. Uncommitted changes are not represented. Use a clean checkout for comparisons. `collectedAt` is the time the summary was generated, including for imports.

Vitest reports aggregate counts only. A failed process or file collection can produce a failed report with zero failed assertions. The command preserves nonzero runner exits even when a report is available. An interrupted runner, missing output or malformed input can leave an empty directory. Never substitute a previous result for that run.

Search status is `measured`. The adapter imposes no performance threshold. Compare the same corpus, build, platform and hardware. First-run p95 can include warm OS caches. Warm p95 uses total native pipeline time. Peak RSS includes fixture creation and the test binary. Unavailable memory and unjudged ratios remain null. See the original evaluator for scoring details.

The collector exports selected fields only. Query rows, assertion names, paths, failure messages and free-form CPU strings stay out of the summary. Runner console logs can still contain diagnostics. Raw files created by the wrapper are removed on normal and handled error exits. An interrupted process can leave them behind. Keep the directory local. The dashboard does not automatically ingest artifacts or approve releases.

## CI artifacts

Open a GitHub Actions CI run and download its artifacts within seven days. Unzip locally and validate individual `results.json` files with the command above. Treat downloaded files as untrusted data. Match the run and attempt to the checked-out commit, which can be GitHub's temporary merge commit on a PR.

- `evidence-checks-<sha>-<attempt>` contains frontend, Chromium and Rust results from the checks job.
- `evidence-<runner-image>-<sha>-<attempt>` contains Rust results for that desktop build.
- The existing `desktop-smoke-<platform>-<sha>` archive includes a summary inside the smoke report directory. This archive also contains diagnostic files. Share only the validated summary when diagnostics are unnecessary.

Checks and builds upload only `papercut-evidence/*/results.json` from the runner's temporary directory, including on ordinary failures. Routing, opt-in model runs, mobile compilation and test selections stay unchanged. No extra benchmark, build or test suite is repeated. CI adds small Node self-tests and one summary upload per participating checks or build job. Cancelled jobs, failures before a runner starts and missing reports provide no evidence.

### Rust

For a local run, replace the initial `cargo test` with `node scripts/evidence/cargo.mjs lib`, keeping all remaining flags. Use a short target label and select one test harness, as CI does.

```sh
node scripts/evidence/cargo.mjs lib --manifest-path src-tauri/Cargo.toml --locked --lib
```

The wrapper streams output and reads the final stable libtest summary. Ignored tests count as skipped. Filtered tests are separate from the total. A successful run with no executed tests is skipped. A nonzero Cargo exit fails the step even if compilation or loading failed before any counts were available. If a successful command has no recognizable summary, the wrapper warns and produces no report. Compare each target, OS and architecture separately because configurations can run overlapping tests.

### Desktop smoke

The existing smoke command writes into its printed report directory after successful preflight and artifact discovery. Only selected cases appear. A skipped prerequisite differs from a case left `not-run` after a failure (counted in `todo`). Durations include launch and cleanup. An abrupt termination can prevent the final write. For an externally supplied artifact, the commit identifies the runner checkout and cannot establish the binary's provenance.
