# Passage Map UX and offline search follow-up

Keep List as the default and keep Passage Map optional. The UX changes make selected evidence and the path back to it easier to find. The offline search comparisons support retaining separate Keyword and Conceptual rankings and the current Conceptual excerpt.

## UX changes and priority

| Prior severity | Change | Acceptance check |
| --- | --- | --- |
| 3 | Narrow stacked Map layouts offer **Read selected passage** beside the current selection. It reveals the existing excerpt and focuses the source action. | Arabic titles and long text reflow in left-to-right and right-to-left layouts, and keyboard activation reaches the selected source. |
| 3 | Reader Back restores the opener for a still-current Conceptual query in List and Map. It keeps the expanded List limit and reopens the matching context disclosure when the opener is present. | Open a source and return with the keyboard. The focus and the next Tab stay near the evidence. A replaced search falls back to the search field. |
| 2 | Four or more scope chips live in the existing disclosure, with scope count and **Clear scope** outside it. Duplicate titles can include the imported filename. | A collapsed 20-document scope leaves the graph controls reachable. Verify clear and chip removal with the keyboard and reduce the selection across the disclosure boundary. |
| 2 | An isolated center remains selected, with connected choices marked in the existing picker. A scoped query can explain Map unavailability before someone has used Map. The similarity legend sits above the connections. | Coral recovery begins from the same isolated center. Scope changes still reset to List. |

The changes address visibility of feedback, recognition of recovery choices, and continuity across the reader transition. The open product questions are in the [earlier heuristic review](passage-map-ux-review.md) and the [paused reader evaluation](passage-map-reader-evaluation.md).

## Packaged Linux walkthrough

The [original pilot kit](passage-map-reader-evaluation.md) supplied the same 50 documents and the completed 1,119-passage index. The isolated Linux package used WebKitGTK 2.54.5 and cached E5 Small INT8. The Debian archive SHA-256 was `7031bded6f9afad0b46671f23acd125239a1e464efac66b707b712d31f8bba8f`. The walkthrough followed known routes, with a shared starting passage for each paired task. It measures the interaction and available evidence. A reader's unaided route and effort still need observation.

- **Task 1.** Opened the founding note, returned to the same List card, opened the separate location note confirming Cedar Falls, and returned to its card. Reopening the founding note reproduced its authored highlight and viewport.
- **Reader Back in Map.** Keyboard-opened **Visibility Map** in the 20-document PostgreSQL scope. Back restored its source action, and the next Tab stayed in the selected passage. The collapsed scope had zero chips and still offered **Clear scope**. The disclosure showed distinct filenames on the two **Introduction** entries.
- **Reflow.** Selected a neighbor and revealed its source on a 320 × 780 CSS-pixel WebKitGTK viewport in both reading directions. A separate Chromium fixture used the localized English and Arabic interface at 24 px text. The reading action stayed inside the viewport even when the new button would otherwise appear below the fold. Enter revealed the original source and moved focus to its opening action. Neither viewport scrolled horizontally.

| Task | List | Passage Map |
| --- | --- | --- |
| 2 · PostgreSQL visibility | **Visibility Map** provided the all-visible mechanism. | The same source and reader target. |
| 3 · Coral stress | The land-based pollution source added a new stressor. | The bleaching passage was isolated. The picker identified connected alternatives. Switching to a connected center led to the ocean acidification source and its carbonate explanation. |
| 4 · Arabic B-tree query | **Index ordering** supplied lower and upper range bounds. | The inspected first hop led to an unrelated division-of-labour passage. |

List found useful second-source evidence on **3/3** paired tasks. Map found it on **1/3** from the same start. The coral recovery route starts from a different passage. The two views still surfaced unrelated database sources for the Sherlock Holmes control, and the walkthrough recorded no citation. This repeats the [original packaged walkthrough](passage-map-pilot-results.md) on known tasks.

## Offline hybrid search

The native offline runner used the 50 checksum-pinned public HTML excerpts from the [held-out map replay](search-exploration-held-out.md), eight authored diagnostic documents, and the cached multilingual E5 Small INT8 model. The 24 new queries included 11 fact questions, nine exact lookups, and four controls. The corpus is reused, so novelty applies to the queries. A single author specified reference documents and evidence clauses before retrieval. One Arabic scoring phrase was corrected against the authored source before inspecting variant scores. It changed an anchor, while the query and policies remained fixed.

All methods used the same uploaded-source snapshots. The hybrid kept Conceptual document order and chose a Keyword Broader excerpt from that document if it could find a single exact authored body span for it. Otherwise it kept the Conceptual winner. The fusion control used equal-weight RRF with constant 60, using the normal result limits of 50 per channel, retaining Conceptual evidence for documents in both channels. The search runner checked Conceptual UTF-8 spans. The offline scorer checked lexical body coverage, source identity, and scope before using lexical evidence. Unlabeled sources remain unjudged. Fusion preserved the first result on all 20 answerable queries.

| Method | Reference doc first | Reference doc in top 10 | Full evidence first | Full evidence in top 10 |
| --- | ---: | ---: | ---: | ---: |
| Keyword All Words | 7/20 | 8/20 | 7/20 | 8/20 |
| Keyword Broader | 12/20 | 13/20 | 11/20 | 12/20 |
| Conceptual | 15/20 | 19/20 | 15/20 | 19/20 |
| Same-document evidence | 15/20 | 19/20 | 14/20 | 18/20 |
| RRF with Broader | 15/20 | 19/20 | 15/20 | 19/20 |

- **Fact questions.** Conceptual put the reference first on 9/11 and in the top ten on 11/11. Eight factual-query excerpts were replaced across the returned lists. One replacement made the first excerpt incomplete. The Arabic sundial snippet still said the shadow was shorter in summer, while the replacement clipped the explanation about the tilt of Earth's axis. There was no new reference-evidence success.
- **Exact lookup.** Broader put the reference first on 7/9, All Words on 6/9, and Conceptual on 6/9. The Arabic engineer and release lookup was first in either Keyword mode. Conceptual and fusion put the retired identifier first. For a short English identifier, all three native methods ranked a cable reference above the actual controller. The cross-channel union already contained the desired sources in both cases.
- **Controls.** All channels returned zero under the scope that excluded the quoted passage. All returned the legacy document for the incompatible version query, where the requested identifier alias and the quoted version appeared in different contexts. The two unavailable fact questions still produced related-looking hits. On the Arabic serial-number control, fusion promoted a sundial article over the controller manual. Neither contained the requested serial number.
- **Cost.** Median debug Linux query times over the 24 cases were about 98.5 ms Conceptual, 2.4 ms All Words, and 2.9 ms Broader. The offline source verification and fusion together took about 0.04 ms per query at this fixture size. These are local observations from one run, with no packaged or mobile performance claim.

## Exact-lookup diagnosis

The follow-up used 13 native requests to isolate source spelling, quotes, and identifiers.

- **Authored Arabic spelling.** Quoting the vowelled phrase as written found the source in all three native paths. The unvowelled exact quote returned zero. The same unvowelled words without quotes put the right source first in both Keyword modes. This follows the existing exact-quote and Arabic normalization contracts.
- **Hyphenated lookup.** All Words found `thermo-regulator forty minutes` as authored. It returned zero for the joined spelling, while Broader and Conceptual still found the match. The source text contains the compound. The return difference comes from how the query and index handle the two spellings.
- **A narrow ranking fix worked once.** For a single uppercase hyphenated identifier, an offline stable sort put verified lexical excerpts containing the exact authored identifier ahead of other already-retrieved candidates. It raised the controller for `RX-410` from second to first while preserving the first document on four applicable controls. The spaced cable query kept its first result. This is one useful change on authored data and needs a real identifier set before integration.
- **Co-occurrence and provenance.** A separately quoted correct release constrained all three native paths to the correct manual. Requiring the full controller phrase together with a conflicting release returned zero. Separated terms can still match distinct passages in one document. A supporting excerpt must show that the identifier and release refer to the same thing.

Keep runtime lookup as it is. The observed ranking issue has a candidate fix for follow-up. The exact Arabic quote result follows an existing product contract. [Keyword behavior](user-document-search.md#search-flow)

## Verification

The Linux package built and the scripted walkthrough passed with keyboard activation of each source and Back action. Chromium passed both 320 px localized layout checks. The native Keyword and semantic suites passed 69 tests and left five optional tests ignored. The opt-in offline runs completed separately. The earlier 50-document Passage Map export reproduced byte-for-byte with the new search export disabled, and rescoring the new report reproduced the scores and evidence text. The final frontend suite passed 1,059 tests with one optional test skipped. Type checking and all eight locale resource checks passed.

## What remains

1. Resume the human pilot only when requested. Task 1 still needs unaided first actions, and the comparisons still need unfamiliar readers to choose the routes and judge the evidence. **Related passages** on a result card remains conditional on their behavior.
2. If changing lookup ranking becomes a priority, use independently selected identifiers, negative controls, and real EPUB/PDF pages before any runtime change. Source extraction from real EPUB and PDF pages remains unmeasured in this replay. It provides no evidence for adopting automatic fusion or swapping whole excerpts.
3. The exact historical 104-document replay still requires the missing artifacts. Independent multilingual judgments and installed physical-device/accessibility coverage remain open. Stage 8 remains at the review gate.

## Reproduction

Use a new output path for each run. The [replay script](../scripts/search/experiments/hybrid-retrieval/replay.py), [query and evidence protocol](../scripts/search/experiments/hybrid-retrieval/protocol.json), and [exact-lookup requests](../scripts/search/experiments/hybrid-retrieval/exact-lookup.json) are in the branch. The cleaned public HTML input had SHA-256 `a9b409475a78997e04e7b48346d98f7aa49ba4e3c2bd9693d82203386dc8ef0d`.

```bash
experiment=scripts/search/experiments/hybrid-retrieval
python "$experiment/replay.py" prepare "$CLEAN_PUBLIC_CORPUS" "$PAPERCUT_EXPLORATION_REAL_CORPUS"
PAPERCUT_EXPLORATION_EXPORT_SEARCH=1 cargo test --manifest-path src-tauri/Cargo.toml \
  --locked --offline --lib --features experimental-search-embeddings \
  evaluate_passage_map -- --ignored --nocapture
python "$experiment/replay.py" score "$PAPERCUT_EXPLORATION_EVAL_OUTPUT" "$SCORE_REPORT"
```

Set `PAPERCUT_EMBEDDING_TEST_MODELS` to the verified model directory that contains `dynamic-int8` and configure the native runtime as described in [Search validation](search-validation.md). For the follow-up probes, use `prepare-exact` and `score-exact` with new input and output paths.
