# Conceptual search exploration

**Status.** Exploration is unreleased. The draft now compares ranked Results
with a Passage map. The grouped list remains available when relevance-first
grouping finds a supported label. The original topic map remains available
in the development fixture.
[Held-out findings and Stage 6 recommendation](search-exploration-evaluation.md#stage-6-recommendation)

## Passage map experiment

**Passage map** starts with the highest-ranked passage and shows up to five
similar passages from the same returned results. Select a node to inspect
the existing source card, then use **Explore from here** to make it the
center. The center picker can start from any returned document, including
ones without links. Links represent passage similarity. The layout gives
every node an equal-sized slot and edge lengths carry no score. On a narrow
screen the map sits above the selected passage. Keyboard users can select
a node or use the center picker directly. The app keeps ranked Results
as the default.

The native command optionally returns `passageNeighborhoods`, a row per
returned passage containing zero-based result indices ordered by increasing
cosine distance. It reuses the validated winning vectors already retained
for grouping. With three or more results, an edge qualifies when its distance
is below 80% of the typical distance for **both** endpoints, where typical
means the upper median distance to other passages in the response. Equal
distances use ranked order and identical trimmed passages are skipped. The
80% factor is a prototype setting for within-response contrast. The map
omits the field if every row is empty or if this work would start inside
the existing time reserve. Each displayed row is capped separately, so a
visible link can be absent when exploring from the other end. One map build
adds at most 1,225 cosine comparisons and 250 result references. It adds no
inference, model files, saved data, or vector transfer.

An optimized benchmark of the map builder alone used 50 synthetic
normalized vectors, 50 warm-up calls, and 500 measured calls per dimension
on the development AMD EPYC 9V74 host. At 384 dimensions, p50/p95/max were
0.44/0.48/0.66 ms. At 1,024 dimensions they were 1.13/1.28/3.49 ms.
These timings exclude native retrieval, the older grouping calculation,
IPC, and rendering.

### Results comparison

On the previous public-document fixture, the Small INT8 native run
returned the same ranked order, scores, source spans, and context for
all 16 queries over 103 documents. All 16 responses offered a map. The
rank-one anchor had links for 15 queries, including three of the four
unrelated controls. A coherent-looking link can follow terminology or a
related subject even when the search misses the intent of the query.

For the 12 in-domain queries, a single reviewer read the rank-one winning
passage and compared the next five ranked passages with the map's up to
five suggestions in display order. A successful suggestion adds
substantive evidence for the same aspect of the query or the other side
of an explicit comparison. Broad subject matches, references without
evidence, and translated copies of the same source were excluded.

| Query aspect | First useful Results follow-up | First useful map follow-up |
| --- | ---: | ---: |
| Distinguishing lunar phases and Earth's shadow (Arabic) | 1st | 3rd |
| Browser cache freshness and reuse (mixed) | 1st | 4th |
| Clean water for handwashing after a storm (English) | 1st | 1st |
| Checking signs of dehydration with diarrhoea (Arabic) | 1st | 3rd |
| Finding hidden sources of sodium (mixed) | 2nd | 1st |

Both views surfaced useful follow-ups for those same five queries. The
other seven yielded no useful follow-up from the starting passage in
either view. On the tsunami query, for example, the map surfaced an
earthquake, a tide, and a database excerpt. The cache revalidation query
linked to generic cache use and invalidation, with no second passage
explaining the 304 response. This comparison checks the ordering of
available evidence. A counterbalanced smoke test with readers is still
needed to measure task time and whether recentering helps.

### Local smoke test

Rebuild the draft with `npm run desktop -- --bundles deb` on Linux. Reuse
the existing conceptual index. Submit a query once and start in Results.
Pick a specific idea from the top passage, then look for a second source
on that idea. Switch to Passage map for the same query and repeat the
task. Use **Explore from here** on a useful passage, then check that the
source card opens at the original reader location. On another query,
start in Passage map to reduce the effect of having already seen the
results. Record which linked passages were useful, which were
distractions, and whether you got to the second source faster.

For a UI-only comparison, run `npm exec -- vite` and visit
`/src/search-semantic/exploration/evaluation/`. The fixture uses one set
of synthetic passages with hand-authored links to exercise tab switching,
rank labels, keyboard navigation, and opening source evidence.

Exploration helps readers discover themes in the passages returned by an
individual conceptual query and open the original evidence. It covers at most
50 returned documents. A document contributes its existing winning passage, so
it appears in at most one group even when the book discusses several topics.
The groups describe this retrieval set. An edge in the original topic map expresses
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
optional groups when less than 250 ms remain. This conservative reserve leaves
room for the optional work under CPU contention. The normal query checks still
propagate timeout, source corruption, provider changes, and index mutation.
An eager payload lets React switch views without another scan or a cache of
raw vectors. Queries may pay this bounded cost even when the reader uses only
the ranked view. Papercut can also run conceptual retrieval while Keyword is
selected if the conceptual provider is active.

Missing, incompatible, or partial indexes, weak grouping, or weak labels leave
the payload absent. For a ready response without groups,
`explorationUnavailableReason` identifies the first reason grouping stopped.
The message appears under **Conceptual Results** above the ranked cards.
Reasons distinguish too few returned documents, insufficient time within the
search budget, invalid input, too little query-term evidence in the relevance
window, and insufficient source-supported labels. When the new policy yields
no groups, the draft can replay the earlier closest-match rule for diagnosis.
If reciprocal pairs in that replay fail the earlier rank check,
**Inspect pairs outside rank limits** appears in Results. Open it to compare
each pair's original one-based ranks, document titles, and full matched
passages. The preview replays the shared-term and label checks in rank order
with all returned ranks eligible. It reports the first failed check, or
shows the candidate label when both checks pass. It indicates when the
preview reaches the existing group limit. Near the search deadline, it
can report the shared-term result and skip the remaining label checks.

The inspector lists normalized query terms from each full passage and any
heading matches used by grouping. Shared terms show whether they count,
were filtered as topic words, were outside the evidence checked for grouping,
or appeared in more than half of the returned documents. The grouping
evidence still uses eligible headings and at most the first 256 words
of each passage. The full-passage comparison is a local diagnostic and
uses the existing search-time budget.

The optional `explorationRankRejectedPairs` field carries zero-based result
index pairs and their preview outcomes. Pair members are disjoint, so 50 results can yield at most 25
pairs. The disclosure reads passages from the current ranked response on
the device and closes when the response changes. The diagnostic adds no
logs or saved data. Searches that fall back before a ready response continue
to show the existing model, index, or search status.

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
- Start from the first 12 documents in the existing E5 rank order. Require
  a content term from the query in each passage or heading. The eligible
  window as a whole must cover more than half of the query's content terms.
  Required quotes still filter at document scope. They supply topic terms
  only when the reader searches by quotes alone. These lexical checks can miss
  paraphrases and cross-language matches. The development benchmark also
  used a separate reranker, which the app does not require.
- Pair the eligible passages in cosine-distance order. Each pair must
  cover half the query's content terms, rounded up and capped at three.
  Exclude identical text, consider distances at or below the pairs' median, and
  choose disjoint pairs with a shared label. Equal distances resolve in
  existing rank order.
- Label with short authored headings or multiword spans from the winning
  passages. Require support from at least two members and at least half the
  group, plus a 25-percentage-point advantage over incidence outside it.
  Count each document once, favor supported headings and multiword phrases,
  and discount query echoes. Candidate labels contain multiple words and
  pass the topic-word filter. Short English and Arabic lists filter function
  words, generic headings, and numbered section names. NFC,
  lowercase, and collapsed whitespace affect comparison keys. The label
  displayed is an original span from an actual group member. The labeler
  preserves Arabic combining marks and accepts authored headings when passage
  text has no usable short spans. It has no language-specific segmenter for
  scripts such as Chinese and Japanese. Unlabelled topics become ungrouped.
  A single supported label can keep a topic available. If no supported label
  survives, omit exploration.
- The corpus-independent bound is 50 candidates, 1,225 pairs, one
  condensed `f64` buffer of about 9.6 KiB, up to six topic labels, and
  at most 256 terms considered per source passage. Passage text is already
  bounded by source validation. At 384, 768, and 1,024 dimensions, 50 raw
  vectors occupy 75, 150, and 200 KiB, respectively. The current index identity
  type permits up to 4,096 dimensions. The full query still scans compatible
  passages throughout the selected scope.

### Dependency

[Kodama 0.3.0](https://crates.io/crates/kodama/0.3.0) is a dev dependency.
It preserves the previous average-linkage algorithm for the comparison
and its unit tests. The experimental app build uses the existing cosine
calculation and normalized text evidence, so it needs no
additional runtime dependency. The generated Android attribution inventory
includes resolved Cargo dev packages and still records Kodama. The previous
dependency review found an MIT license, pure Rust, no library build or
runtime dependencies, and no declared minimum Rust version.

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

- A development replay of 63 previous queries used cached winning passages
  and E5 vectors to exercise the draft's relevance checks. Eight queries
  showed topics, and none of the 18 unrelated controls showed topics. The
  same queries informed tuning, so these counts describe regression coverage.
- A native rerun matched the previous ranked results and all other
  non-exploration response fields for 16 queries over 103 documents. One
  query produced a topic under the draft rule.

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

These measurements apply to the earlier average-linkage policy.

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

## Results and grouped results

Conceptual search opens in **Results**. **Grouped results** appears when a
ready response has at least one valid topic and the references partition the
ranked results. The list shows only the supported topics and waits for
the reader to select one before showing its sources. All results, including ungrouped
cards, remain in **Results** in their original order. Switching views or
choosing a topic uses the same response and leaves query and scope in place.

Topics appear as buttons in a simple list with a matching source pane.
React Aria tabs and topic controls expose selected state. The submitted
query and authored labels follow their text direction. The overview reports
returned documents, indexed documents in scope, and the number of topics.

Both views use the existing cards, context, and reader targets. Selecting a
topic opens its sources' context disclosures. Each initially shows the
matched passage and the nearest available sentence on each side. The
sentence previews are display-only and open the original source targets.
Ranked-card disclosures stay open when switching back within a response. A new response,
scope or model invalidation, or reader return resets presentation to Results.

### Human smoke tests

The draft pull request's CI run provides desktop packages on Linux, Windows,
and macOS and an unsigned Android APK that needs signing for installation.
The iOS CI job verifies simulator and device builds. Use a local Xcode build
for iOS smoke testing.

- In a native test build, use a disposable library. Enable conceptual search
  and wait for its local model and index to be ready. Submit a broad
  conceptual query. When Grouped results is missing, record the message under
  **Conceptual Results** and the returned document count. Reuse the same model
  and index to compare a full-library search with a smaller scope. When
  Grouped results appears, verify that no source cards are shown until you
  select a topic. Open the matched passage and each available adjacent
  sentence from one card. Check the remaining cards in ranked Results.
  Verify the reader location and that returning opens Results for the same
  submission.
- Edit the draft without submitting and verify the grouped view still shows
  the submitted query. Submit a new query, change document scope, and switch
  model or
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
The default route shows the Results/Grouped results toggle. Set the view
parameter to open a fixed comparison condition.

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
the native smoke test above. Use `?locale=ar`, `?theme=dark`, or
`?font=large` on the default route, or append these parameters with `&`
after an existing parameter such as `?view=groups&locale=ar`. The fixture is a
Vite development entry and is excluded from the production build.

### Original Map frontend validation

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
heading metadata injected into E5 inputs. The real-document comparison
covers two English sources. Reader usability and cross-platform results
still need independent evaluation.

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
3. Remove Kodama from dev dependencies and the lockfile. Remove `src-tauri/licensing/kodama-0.3.0.txt` and its entry in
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
   and `scripts/search/exploration-eval.mjs`. Remove the synthetic and public-document
   evaluation modules from `semantic/store/tests/` and their declarations.
   Restore the original test-only activation visibility in `search_embeddings.rs`.
6. Remove this document, `docs/search-exploration-evaluation.md`, and the
   experiment references from `docs/user-document-search.md`. Run the Rust and
   frontend search regressions described in
   [Search validation](search-validation.md). There are no user data,
   index, preference, or model files to migrate.
