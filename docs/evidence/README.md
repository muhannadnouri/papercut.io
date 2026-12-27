# Local validation reports

From a Papercut checkout with the usual development dependencies installed, choose one command per run.

```sh
node scripts/evidence/collect.mjs frontend
node scripts/evidence/collect.mjs chromium
node scripts/evidence/collect.mjs search
```

Each command prints the path to a new `.cache/evidence/<suite>-<unique>/results.json`. The collector uses Node built-ins and the project's existing runners. It runs outside the app and leaves CI, release packaging and the original evaluation commands unchanged.

- **frontend** runs Vitest with the CI exclusion for browser fixtures.
- **chromium** runs the browser fixtures serially. Set `CHROME_BIN` if necessary. A wholly skipped run provides no passing evidence.
- **search** runs the [fixture evaluation](../search-validation.md) including its frontend check and offline Cargo test. Prepare the native development environment and Cargo cache first. The command directs the raw output into its own temporary file so an old report cannot mask a failed run.

To summarize an existing report from `npm run test:search-eval`, pass its path explicitly. The adapter checks the fixture checksum, version and counts and preserves the recorded source commit. Private library exports and reports without a commit are unsupported.

```sh
node scripts/evidence/collect.mjs search dist/search-v2-evaluation.json
node scripts/evidence/collect.mjs validate path/to/results.json
node --test scripts/evidence/report-selftest.mjs
```

Replace the validation placeholder with the printed path. Validation and self-tests require only Node. The [JSON Schema](results.schema.json) describes the interchange format. The built-in validator also checks canonical UTC timestamps, test count arithmetic and consistency between the status and counts. Validating a failed report succeeds when the file is well formed.

## Interpreting v1

Each report captures one suite. `sourceCommit` is the checked-out HEAD for Vitest or the evaluator's commit for search. Uncommitted changes are not represented. Use a clean checkout for comparisons. `collectedAt` is the time the summary was generated, including for imports.

Vitest reports aggregate counts only. A failed process or file collection can produce a failed report with zero failed assertions. The command preserves nonzero runner exits even when a report is available. An interrupted runner, missing output or malformed input can leave an empty directory. Never substitute a previous result for that run.

Search status is `measured`. The adapter imposes no performance threshold. Compare the same corpus, build, platform and hardware. First-run p95 can include warm OS caches. Warm p95 uses total native pipeline time. Peak RSS includes fixture creation and the test binary. Unavailable memory and unjudged ratios remain null. See the original evaluator for scoring details.

The collector exports selected fields only. Query rows, assertion names, paths, failure messages and free-form CPU strings stay out of the summary. Runner console logs can still contain diagnostics. Raw files created by the wrapper are removed on normal and handled error exits. An interrupted process can leave them behind. Keep the directory local. No upload, dashboard sync or release approval is performed.
