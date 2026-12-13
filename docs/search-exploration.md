# Conceptual search exploration

**Status.** Concept Map is unreleased and retained for maintainer smoke
testing. Stage 6 recommends removal based on the current evidence. The
maintainer deferred that decision until after manual testing.
[Held-out findings and Stage 6 recommendation](search-exploration-evaluation.md#stage-6-recommendation)

Exploration helps readers discover themes in the passages returned by an
individual conceptual query and open the original evidence. It covers at most
50 returned documents. A document contributes its existing winning passage, so
it appears in at most one group even when the book discusses several topics.
The groups describe this retrieval set. An edge in the map expresses
membership in the query's result set. It carries no claim about similarity
strength, causality, agreement, or how common the topic is in the library.

## Retrieval and contract

The existing `search_semantic_query` command commits the same read-only scan,
source validation, and source-context transaction. While scoring, it moves each
already decoded winning vector into the existing bounded candidate set. Vectors
are neither reloaded nor encoded again. At result assembly, it collects only the
winning vectors in final ranked order. After the read transaction, the pure
exploration module borrows those vectors and the matched source text/heading.
The fresh semantic metadata check and provider generation and identity checks
still run before publication.

The existing ten-second query deadline applies. The command skips building the
optional map when less than 250 ms remain. This conservative reserve leaves room for the
optional work under CPU contention. The normal query checks still
propagate timeout, source corruption, provider changes, and index mutation.
An eager payload lets React switch views without another scan or a cache of
raw vectors. Queries may pay this bounded cost even when the reader uses only
the ranked view. Papercut can also run conceptual retrieval while Keyword is
selected if the conceptual provider is active.

Missing, incompatible, or partial indexes, weak grouping, or weak labels leave
the payload absent. For a ready response without a map,
`explorationUnavailableReason` identifies the first reason grouping stopped.
The message appears under **Conceptual Results** above the ranked cards.
Reasons distinguish too few returned documents, insufficient time within the
search budget, invalid map input, insufficiently distinct groups, and
insufficient source-supported labels. This diagnostic contains only a reason
code. It adds no query text, source excerpts, or vectors to the response and
creates no logs or saved data. Searches that fall back before a ready response
continue to show the existing model, index, or search status.

An optional `exploration` field appears alongside `results`:

```json
{
  "groups": [
    { "id": 0, "label": "Harbor ferries", "resultIndices": [0, 3] },
    { "id": 1, "label": "تَلْقِيح النَّبَاتَات", "resultIndices": [1, 4] }
  ],
  "ungroupedResultIndices": [2]
}
```

Indices are zero-based and refer to this exact response. Groups are ordered by
their first member's rank, their first member is the representative, and its
index is the group ID. Each ranked result is referenced once when a payload
exists. Group IDs are meaningful only within a response. Locations, evidence,
context, and document counts remain on the existing response. The feature
requires no new model, service, schema, stored map, or user preference.

## Clustering and label decisions

- Build the condensed upper triangle in row order. Verify dimensions, finite
  values, and near-unit norms. Compute cosine distances from the `f32` inputs
  using `f64` accumulation and clamped similarity. In the production query the
  storage decoder has already verified vector bytes, checksums, and norms.
- Run average linkage with Kodama. Consider cuts between distinct merge
  heights. A cut needs two to six non-singleton topics covering at least half
  the input, with mean silhouette at least 0.35 for every topic. Compute the
  silhouette against the other non-singleton topics, and use the full result
  count in the cut score so singletons lower the score through lost coverage.
  Choose the highest score, preferring fewer topics on exact score ties.
  These are provisional rules checked against controlled fixtures. Calibrate
  them on development queries and freeze them before held-out evaluation.
- Label with short authored headings, unigrams, or bigrams from the winning
  passages. Require support from at least two members and at least half the
  group, plus a 25-percentage-point advantage over incidence outside it.
  Count each document once, favor supported headings and multiword phrases,
  and discount query echoes. A short English/Arabic function-word list and
  ordinal heading check filter common low-information candidates. NFC,
  lowercase, and collapsed whitespace affect comparison keys. The label
  displayed is an original span from an actual group member. The labeler
  preserves Arabic combining marks and accepts authored headings when passage
  text has no usable short spans. It has no language-specific segmenter for
  scripts such as Chinese and Japanese. Unlabelled topics become ungrouped.
  If fewer than two distinct labels remain, or they cover less than half the
  results, omit exploration.
- The initial corpus-independent bound is 50 candidates, 1,225 pairs, two
  condensed `f64` buffers of about 9.6 KiB each, up to six topic labels, and
  at most 256 terms considered per source passage. Passage text is already
  bounded by source validation. At 384, 768, and 1,024 dimensions, 50 raw
  vectors occupy 75, 150, and 200 KiB, respectively. The current index identity
  type permits up to 4,096 dimensions. The full query still scans compatible
  passages throughout the selected scope.

### Dependency

[Kodama 0.3.0](https://crates.io/crates/kodama/0.3.0) is the sole new runtime
dependency, activated by the existing embeddings-core feature and available in
default Rust tests through a dev dependency. The published artifact is MIT,
pure Rust, and has no library build or runtime dependencies. Its API mutates
the condensed distance buffer and leaves tie handling unspecified. Keep its
types in `exploration/clustering.rs`. The lockfile pins the registry checksum.
The upstream MIT notice ships through Tauri's existing resources directory
and is included in the generated Android notice. Kodama has no declared MSRV.
The isolated tests passed on Rust 1.90.0, and the project uses 1.98.1 in CI.
The December 11, 2026 RustSec snapshot produced the same twelve allowed
warnings on both the base and updated lockfiles under the existing CI waiver
policy. The release history is infrequent, so keep the deterministic and
known-linkage fixtures when revisiting the pin.

## Reproducing the backend review

Run from the checkout with the usual Papercut build prerequisites. On a fresh
Linux checkout, CI creates the ignored
`src-tauri/tts/runtime/linux-x64-shared-libs-2.0.1` directory before the default
suite. The first three checks use test vectors and need no downloaded
embedding models.

```sh
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib exploration -- --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --release --lib \
  document_uploads::semantic::exploration::tests::exploration_scale -- --ignored --exact --nocapture
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --release --lib \
  document_uploads::semantic::store::tests::exploration::conceptual_exploration_scale -- --ignored --exact --nocapture
npm run test:search-eval
```

- The controlled fixture prints English and Arabic labels with an ungrouped
  result. The SQLite fixture prints **Coral bleaching** and **Seed dispersal**
  from four ranked results. Check that labels describe their sources and that
  source order is preserved within each topic. The integration fixture
  compares all existing response fields with exploration enabled, skipped
  before scanning, and skipped after vector retention. It also exercises
  required quotes outside the selected passage, mutation after the read
  snapshot, partial coverage, and one query encode.
- For manual smoke in a development app, use a disposable library and the
  existing cached provider. Submit a broad conceptual query and a narrow or
  scoped query. Confirm ranked cards still open the matching and neighboring
  passages. Change scope or model while a query is pending and confirm the
  normal loading or fallback state. After the current query settles, a
  development WebView inspector can call the same native command and inspect
  the optional payload. Use a
  non-private query if sharing the output. For example:

  ```js
  const response = await window.__TAURI_INTERNALS__.invoke('search_semantic_query', {
    request: { query: 'How do coastal environments change?', exactPhrases: [], limit: 50 },
  })
  response.exploration?.groups.map(({ label, resultIndices }) => ({
    label,
    sources: resultIndices.map(index => response.results[index].title),
  }))
  ```

The ordinary search evaluator exercises the shipped lexical evaluator and
its existing frozen fixture. Its optional review-packet tools can organize
relevance judgments. Exploration uses colocated fixtures because the current
evaluator supplies no independent topic or label judgments.

### Backend validation results

- Linux default Rust suite passed, with 368 tests passed and 11 ignored.
  The feature-enabled Linux provider build passed `cargo check`. The
  isolated exploration tests also passed on Rust 1.90.0, and the same
  module passed Rust target checks for Windows x64, macOS arm64,
  Android arm64, and iOS arm64. These cross-checks compile the module
  without running or packaging the application.
- The existing lexical evaluator passed all its baseline checks across
  41 queries. Its document Recall@10 was 0.911 and warm p95 was 4.00 ms
  on this run. These figures describe lexical search. The review-packet
  self-check also passed without changing the evaluator or its baseline.
- The 49 focused non-browser frontend tests passed, with one skipped.
  The four SearchTab browser fixtures timed out, and a representative
  timeout reproduced on the unchanged checkout. The full frontend build
  and i18n validation passed. Lint reported one existing warning in
  `site/build.mjs`. Formatting passed for the changed Rust files, and
  repository-wide `cargo fmt --check` reported the same two file diffs
  on the base and updated checkout.

## Development measurements

The isolated release probe uses 64 warm samples per workload on an AMD EPYC
9V74 Linux Cloud host with a four-CPU quota, Rust 1.98.1, and fixed 50-result
input. The short fixture has 12 distinct extra words per passage. The long
fixture has 254 and uses supported headings close to the 56-character cap.
The probe separates distance calculation, linkage and cut selection, labels,
and serialization of the optional payload. Its times exclude inference,
SQLite, IPC transport, and rendering.

| Dimensions | Text | p50 (ms) | p95 (ms) | Max (ms) | Payload (bytes) |
| ---: | --- | ---: | ---: | ---: | ---: |
| 384 | short | 0.78 | 0.96 | 1.23 | 496 |
| 384 | long | 8.40 | 9.21 | 9.43 | 718 |
| 768 | short | 1.23 | 1.54 | 1.90 | 496 |
| 768 | long | 8.70 | 9.50 | 10.03 | 718 |
| 1024 | short | 1.48 | 2.84 | 3.53 | 496 |
| 1024 | long | 11.89 | 32.88 | 57.31 | 718 |

In the 1,024-dimensional long fixture, phase p95 was 1.66 ms for distances,
0.51 ms for linkage and the cut, 30.67 ms for labels, and 0.19 ms for
serialization. Labels dominate the added work in the long fixture. The
largest total in this release probe was below the provisional 100 ms
reference target. Earlier timings during concurrent compilation showed
longer tails.

The 550-document SQLite probe builds 55,000 384-dimensional vectors with six
topics. It rotates the order of baseline, retention-only, and exploration
queries in 32 paired samples from a warmed read-only connection. The baseline
uses the same retrieval implementation with optional work skipped before the
scan. Timings include the existing scan and source-context extraction and
exclude model inference, serialization, and frontend work. Paired deltas
include timing variation in SQLite and scheduling.

| Query mode | p50 (ms) | p95 (ms) | Max (ms) |
| --- | ---: | ---: | ---: |
| baseline | 259.49 | 716.46 | 894.32 |
| retain only | 259.02 | 568.09 | 890.04 |
| explore | 260.71 | 677.88 | 850.04 |
| retention delta | -0.65 | 285.08 | 630.55 |
| exploration delta | -0.22 | 360.75 | 545.95 |

The probe returned the same 50 ranked results with and without exploration
and produced six topics. Whole-scan jitter swamps the paired deltas in this
run. In particular, negative median deltas do not establish a speedup or
resolve the cost of vector retention. The isolated timings measure the work
performed after source assembly. In a second run pinned to CPU 2, the
median baseline and exploration times were 258.61 and 257.11 ms.
The paired exploration delta was +0.25 ms at p50, +192.70 ms at p95, and
+254.02 ms maximum. Pinning reduced the noise but the tail still prevents
a reliable whole-query overhead estimate.

For heap measurements an isolated release process counted peak additional live
Rust allocations relative to the already-allocated source strings. It warmed
up the labeler once and counted 50 separately owned vectors, clustering,
labeling, and payload serialization. This quantifies incremental Rust heap
use and excludes the existing SQLite, source-string, model, and renderer
memory. With separately owned vectors, the measured heap peaks were 294–419
KiB with short text and 3.33–3.45 MiB with long text. Device budgets still
need measurements on representative hardware.

## Results and Map

Conceptual search opens in **Results**. **Map** appears when the current
response is ready and its groups and other-result references form a complete
partition of the ranked results. Opening Map, choosing a topic, or returning to
Results uses the same response and leaves the submitted query and scope in
place. The rank order is preserved within each topic. **Other related
results** exposes every ungrouped result. The highest-ranked topic is selected
when the map opens.

The wide layout places equal-sized topic buttons around the submitted query,
with decorative SVG links and a source pane alongside when space permits.
Narrow screens use the same controls under the query, with one or two columns
as space permits. Very long queries use the stacked arrangement. Topic labels
wrap in their authored text direction. React Aria handles the view tabs and
each topic button exposes its selected state and controls the named source
pane. Keyboard focus stays on a selected topic. The map reports returned
documents, compatible indexed documents in scope, and the topic count. At the
retrieval cap it explains that further documents may be relevant.

Results and Map use the same source cards. The cards show PDF page numbers
and a section number when no authored heading is available. Opening a matched
or nearby passage uses the original section, page, and text targets.
Ranked-card disclosures stay open when switching back within a response.
A new response, invalidated scope or model, or returning from the reader
resets presentation to Results. Returning from the reader retains the
submission in the existing search lifecycle.

### Human smoke tests

The draft pull request's CI run provides desktop packages on Linux, Windows,
and macOS and an unsigned Android APK that needs signing for installation.
The iOS CI job verifies simulator and device builds. Use a local Xcode build
for iOS smoke testing.

- In a native test build, use a disposable library. Enable conceptual search
  and wait for its local model and index to be ready. Submit a broad
  conceptual query. When Map is missing, record the message under
  **Conceptual Results** and the returned document count. Reuse the same model
  and index to compare a full-library search with a smaller scope. When Map
  appears, select two topics and Other related results when present, then open
  a matched passage and nearby text. Verify the reader location and that
  returning opens Results for the same submission.
- Edit the draft without submitting and verify the map still shows the submitted
  query. Submit a new query, change document scope, and switch model or
  disable conceptual search. Verify the old groups disappear and existing
  loading or fallback feedback applies. Check a narrow or empty result set.
- Try light and dark themes, Arabic interface direction, keyboard or
  screen-reader navigation, and a narrow viewport with increased text size.
  Verify topic focus and selected state, readable labels, source ordering, and
  coverage counts. The synthetic browser checks supplement a native WebView
  and device smoke test.

### Development comparison fixture

Run `npm exec -- vite` in the checkout and open
`/src/search-semantic/exploration/evaluation/` on the local development server.
The default route shows the Results/Map toggle. For a fixed comparison
condition, use one of these query parameters:

| Condition | Parameter |
| --- | --- |
| A · ranked results | `?view=results` |
| B · labeled groups | `?view=groups` |
| C · Concept Map | `?view=map` |

All three use the same authored synthetic corpus, ranked response, and source
cards. B and C use the same groups, labels, memberships, and selected-source
interaction. The grouped condition uses a list in place of the map's
connectors and node placement. Clicking a passage displays the text and
target page in a fixture dialog. This tests presentation and evidence
selection without using a private library. Real reader navigation is part of
the native smoke test above. Append `&locale=ar`, `&theme=dark`, or
`&font=large` to test Arabic, dark theme, or enlarged text. The fixture is a
Vite development entry and is excluded from the production build.

### Frontend validation

The focused search suite passed 55 tests. The private-query parser fixture
was skipped without its external inputs. The non-browser suite passed 933
tests with the same skip. The focused suite covers the partition guard, default view, stale
query, scope and model responses, the result cap, topic order, ungrouped
results, original reader callbacks, and the nested Conceptual presentation
control. Type checking, the production build, and locale checks passed.
The comparison fixture is absent from the production output.

Headless Chromium exercised the development fixture at 1,120 px in English
and Arabic, at 390 px in dark Arabic, and at 320 px with 24 px Arabic text.
The layouts stayed within the viewport without node overlap or label
clipping. The checks covered manual keyboard activation of the Map tab in both
interface directions, keyboard topic selection, the accessibility tree's pressed state, the
fixture evidence dialog, original result pagination, and parity between the
grouped and map source panes. Native reader, installed WebView, physical
touch, and screen-reader smoke tests remain open.

## Evaluation if grouping is revisited

[Stage 5 results](search-exploration-evaluation.md) cover the frozen policy
and the automated three-view trace. The following plan applies to a fresh
holdout and participant study if the maintainer reopens the experiment.

Calibrate with controlled and development queries covering technical and
nontechnical subjects, English, Arabic, mixed-language passages, missing
headings, and duplicates. Judge relevance and topic membership separately
on held-out queries. Record B-cubed precision/recall, coverage, abstention,
and independent label-quality judgments, allowing annotations to express
secondary topics. Examine whether topics follow language, document title, or
heading metadata injected into E5 inputs. No real-corpus relevance,
cross-platform UI, or reader usability benefit is established by these
synthetic fixtures.

Compare ranked results and the same results organized into labeled groups
first. If grouping improves exploration, compare those exact groups in the
list and Map. Counterbalance where practical and measure time to a useful
source, task success, concepts and sources found, cognitive load, and
accessibility. Measure native release overhead separately from end-to-end
WebView latency and test on modest desktop and mobile devices before
product acceptance.

## Removal

Keep the experiment out of release commits while the maintainer reviews the
recommendation. Preserve the evidence separately if needed.

1. Delete `src-tauri/src/document_uploads/semantic/exploration/` and its
   declaration in `semantic.rs`. In `semantic/query.rs`, remove the optional
   response fields, candidate vector retention, budget reserve, and invocation.
2. Remove `semantic/store/tests/exploration.rs` and the test module declaration
   and retrieval helper from `semantic/store/tests.rs`. Restore its direct
   import of `query::retrieve`.
3. Remove Kodama from the embeddings feature, runtime and dev declarations,
   and lockfile. Remove `src-tauri/licensing/kodama-0.3.0.txt` and its entry in
   `scripts/android/prepare-license-notices.js`. Regenerate the committed Android
   notice to clear the dependency and attribution.
4. Delete `src/search-semantic/exploration/`, including the comparison fixture.
   Remove the optional response fields from `useConceptualSearch.ts` and make
   `CONCEPTUAL_RESULT_LIMIT` private or restore the inlined limit. Remove the
   presentation and location additions from `ConceptualResults.tsx` and
   `ConceptualResults.css`, and the submitted-query pass-through and integration
   test from `SearchTab.tsx` and `SearchTab.test.tsx`. Remove
   `search.exploration` from each file in `src/i18n/locales/`.
5. Delete the held-out evaluation files in `scripts/fixtures/search-exploration/`
   and `scripts/search/exploration-eval.mjs`. Remove
   `semantic/store/tests/exploration_evaluation.rs` and its module declaration.
   Restore the original test-only activation visibility in `search_embeddings.rs`.
6. Remove this document, `docs/search-exploration-evaluation.md`, and the
   experiment references from `docs/user-document-search.md`. Run the Rust and
   frontend search regressions described in
   [Search validation](search-validation.md). There are no user data,
   index, preference, or model files to migrate.
