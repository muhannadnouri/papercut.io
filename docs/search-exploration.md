# Passage map experiment

**Status.** Unreleased in draft PR #120. Ranked Results remains the default.
The draft retired automatic topic grouping, its diagnostics, and the Kodama
dev dependency after testing the passage-based alternative. The earlier
experiment is available in the draft's Git history.

## What readers can do

Submit a conceptual query, then switch from **List** to **Passage map**
below **Conceptual Results** when it is available.
The map starts from rank 1 and shows up to five similar passages from that
response. Select a node to inspect its original passage and surrounding
sentences. Use **Explore from here** to make that passage the center. The
trail returns to an earlier center, and the picker starts a new trail
from any returned document. Switching between List and Passage map
preserves the trail for the same response.

Graph nodes show original result ranks and document titles. Links represent
similarity between passages. Edge length carries no numeric meaning. A passage
can be near another passage while being far from the question. A narrow view
keeps the numbered map above a list of full passage titles and the selected
evidence. At that width, passage selection uses the list. On wider layouts,
the nodes themselves are the controls. Both use the same selection and
source card. After a reader has used the map, a ready result set without a
map shows an explanation near the list.

## Recenter comparison

The native Small INT8 rerun over 103 public documents returned the same
rankings, scores, source spans, and surrounding text for all 16 queries.
For the comparison, the baseline is the first 10 cards in Results, the
default page. A two-link path starts at rank 1, selects a neighbor, and
recenters once to reach a document absent from the first map view. Every
endpoint is available further down the full ranked list.

The earlier map could reach beyond rank 10 this way for 9 of 16 queries.
The current map can do so for 8 of 16. These counts measure reachability.
Each route below was checked against the actual winning passages. The
table includes two illustrative routes from the separate cached public-document
queries and three from the native cohort.

| Query | Passage path by original rank | What the reader finds |
| --- | --- | --- |
| When does handwashing matter during food preparation? (mixed) | 1 Mayo Clinic handwashing → 3 CDC handwashing → 21 NHS food poisoning | Rank 21 adds the food-handling contamination mechanism. It is outside the first 10 cards and first appeared after recentering on rank 3. |
| Reducing sodium in processed food (Arabic) | 1 Mayo Clinic sodium → 2 WHO healthy diet → 11 WHO hypertension | Rank 11 adds prevention context about high-salt foods. Results already had more specific advice on packaged-food labels at rank 3. |
| Browser cache freshness (mixed) | 1 MDN HTTP caching → 3 Web cache references → 22 Database transaction references | Shared bibliography structure led away from caching. The current draft removes these citation links. |
| Recognizing dehydration with diarrhoea (Arabic) | 1 WHO diarrhoea → 8 heat exhaustion → 6 induced earthquakes | The last passage discusses fluid injection. The current draft still exposes this path. |
| Tsunami speed and wavelength near shore (mixed) | 1 Tsunami history → 39 B-tree history → 25 HTTP caching | The first hop already leaves the question. Both links remain in the draft. |

The filter removed 533 directed links touching recognized reference labels
from the earlier native graph. Total links fell from 1,627 to 1,164 after
allowing the next qualifying neighbors into each row. Two of four unrelated
controls still had links from rank 1, down from three. A replay of 63 prior
queries found that recentering could reach outside the first 10 results in
38 queries, down from 41. Reference filtering addresses one observed failure.
Short fragments and shared wording still produce false leads.

These are fixed-response walkthroughs with a single reviewer. They show
that recentering can surface useful lower-ranked evidence in individual
cases. Establishing a general advantage over the list would require readers
to find a second source on the same idea in each view with equal inspection
budgets and counterbalanced order.

## Implementation

`search_semantic_query` retains the already-decoded winning vectors in
final ranked order while running the existing read-only scan and source
validation. Within the existing ten-second budget, it builds the optional
map only when the snapshot is ready, there are three or more results, and
at least 250 ms remain before starting. The fresh snapshot and provider
checks still guard the response. Missing, incompatible, partial, invalid,
and all-isolated responses use ranked Results and the existing search
status.

`passageNeighborhoods` has one row per result. Each row contains up to five
zero-based indices ordered by ascending cosine distance, with existing
rank as the tie-breaker. A link qualifies when the distance is below 80%
of the upper median distance to other returned passages for both endpoints.
The rule uses relative contrast within the current response. It excludes
identical trimmed passages and exact bibliography labels in the passage
or its authored heading. Other scripts, unmarked references, and ambiguous
headings can still contribute false links. Each row has its own cap, so a
visible link can be absent in the reverse direction.

The bounded work is at most 1,225 cosine comparisons and 250 result
references for 50 returned documents. Raw vectors, and original passage
text beyond existing result fields, never enter the map payload. The map
uses the existing model, index, source cards, and IPC. The navigation trail
lives in React memory for the current response. No user data or preference
persists.

## Validation and local smoke test

Run the frontend build, search evaluator, and focused regressions.

```sh
npm run build
npm run test:search-eval
npm test -- src/search-semantic/exploration/PassageNeighborhood.test.tsx \
  src/components/SearchTab/SearchTab.test.tsx src/components/SearchBar/SearchBar.test.tsx \
  src/search-semantic/ConceptualResults.test.tsx src/App.search.test.tsx
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  --features experimental-search-embeddings document_uploads::semantic
```

The ignored native test accepts a local public HTML corpus and a verified
Small INT8 model cache. The checked-in preparation script validates saved
HTML snapshot hashes and writes a corpus. The evaluation above used an
extended local public-document corpus.

```sh
python scripts/fixtures/search-exploration/real-documents/prepare.py \
  /path/to/html-snapshots /tmp/papercut-corpus.json
PAPERCUT_EMBEDDING_TEST_MODELS=/path/to/verified/model/cache \
PAPERCUT_EXPLORATION_REAL_CORPUS=/tmp/papercut-corpus.json \
PAPERCUT_EXPLORATION_EVAL_OUTPUT=/tmp/papercut-map-response.json \
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --lib \
  --features experimental-search-embeddings evaluate_passage_map -- --ignored --nocapture
```

Configure the native runtime as in [Search validation](search-validation.md).
The report contains ranked passages and map rows. The UI-only fixture at
`/src/search-semantic/exploration/evaluation/` uses synthetic content and
fixed links for layout and navigation checks.

The interface pass was checked directly in Chromium at desktop width, at
320 px with enlarged Arabic text, and at 280 and 352 px in both directions
for the Search tab controls. The repository's browser harness timed out in
the development environment, so these checks used localhost fixtures. The
installed-app and screen-reader smoke tests remain part of the reader review.

On Linux, rebuild the draft with `npm run desktop -- --bundles deb` and
reuse the existing conceptual index.

1. Run a conceptual query. Edit the box without submitting and check that
   **Results for** describes the submitted search. Scope the same search
   to one document, verify the scope and result update, then clear the
   scope with the panel closed. Try an exact phrase and check that the
   displayed passage can be somewhere else in the matching document.
2. Select **Passage map**, inspect a neighbor, and choose **Explore from
   here**. Switch to **List** and back to verify that the trail is still
   available. Return to an earlier center from the trail and open the
   selected passage in the reader. Try a one-document scope and check
   the map availability message as the ranked results settle.
3. Repeat at narrow width and enlarged RTL text using the keyboard or a
   screen reader. Check that the view switch stays in one row, the passage
   titles in the compact list are readable, and focus returns to the scope
   control after clearing it.

For the next reader comparison, use the same query, starting passage,
and inspection budget in List and Passage map. Alternate which view
participants use first. Record whether they find a useful second source,
time to evidence, passages inspected, and off-topic detours. Ask where
they expect to begin exploring before showing them the controls. Test a
card-level **Related passages** entry point only if readers repeatedly
try to start there.

The interface pass follows NN/G's guidance on visible status, short
tab labels, and progressive disclosure.
[Usability heuristics](https://www.nngroup.com/articles/ten-usability-heuristics/) ·
[Tabs](https://www.nngroup.com/articles/tabs-used-right/) ·
[Progressive disclosure](https://www.nngroup.com/articles/progressive-disclosure/)

## Removal

Delete the backend and frontend `exploration/` modules, map integration
and optional response field in `semantic/query.rs` and
`useConceptualSearch.ts`, and associated rendering and submitted-query
plumbing in `ConceptualResults.tsx` and `SearchTab.tsx`. Drop map-only
locale keys, the two native map test modules, the public comparison fixture,
and this documentation. Run the native and frontend search regressions.
Existing index files and user data require no migration.
