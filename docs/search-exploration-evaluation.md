# Concept Map held-out evaluation

Stage 5 evaluates the frozen exploration policy from Stages 2–4. The
three questions are whether retrieval finds the judged sources, whether the
optional grouping and labels describe those sources, and what the map
changes in the evidence-browsing interface. See the [experiment design and
smoke tests](search-exploration.md) for current implementation details.

## Method

The [held-out fixture](../scripts/fixtures/search-exploration/held-out.json)
contains 62 newly authored synthetic documents. It has 16 on plant reproduction,
16 on historical water management, 16 on exoplanet detection, nine on database
operations, and five distractors. The exoplanet topics each have two English
and two Arabic sources. Titles are authored and some sections have a heading.
Each document contributes one short passage. This fixture does not contain
private library data or material copied from books.

The five broad query cases include scoped English plant and database queries,
a scoped Arabic water-management query, a scoped mixed-language astronomy query,
and an English astronomy query across the entire fixture. The controls include
an Arabic narrow query with four same-topic documents and a mixed-language
query that has no relevant documents in its astronomy scope. Expected topics
and per-document relevance were authored before inspecting retrieval output.
Relevance is binary in this fixture.

The corpus SHA-256 before inference was
`44bed31f7d682429e9835e715cf124c2830608fab8365b3b55491933c285dc2f`.
The frozen clustering and label files had SHA-256 values
`392648cd2df3580ee69e11c8b608834a4a5036ab8603d9d9c20e0a0f18ea9eaa` and
`8346d7264a340196e468e6e05a7b9f4498e03db7a30abbb853cd4c8880521fa4`,
respectively. No cuts or labels were tuned on this fixture.

The native test builds disposable indexes and uses the app's provider, passage
windower, vector store, and ranked retrieval. Each model runs with authored
metadata first. It then indexes the same passage bodies with a uniform
document title and no headings. This diagnostic changes both ranking inputs
and the source of available heading labels. The paired results show sensitivity
to metadata but cannot attribute a difference to one field.

The scorer compares the returned source IDs and text with the fixture, checks
the exploration partition, and reports Recall@50 and binary nDCG@10. A query
with no judged relevant documents has no defined score for either metric.
Grouping metrics consider relevant retrieved documents. B-cubed precision
uses the fraction of a document's predicted peers that share its annotated
topic, and recall uses the fraction of its annotated topic peers predicted
with it. The denominators include the document itself. Treat each ungrouped
document, including every result when the map abstains, as a singleton.
Report relevant-document coverage alongside B-cubed. For mixed topics, also
report the fraction of same-topic English–Arabic pairs assigned together.
Metadata stability uses Jaccard similarity over co-assigned pairs on shared
returned documents. If neither run creates any pairs, the stability score is
undefined.

Label review checks grounding in original source text, how well the phrase
describes the group's members, specificity, and readability in its source
language. The reports distinguish labels that match an off-topic cluster from
labels that misdescribe their own cluster. A single analyst inspected the
outputs against the authored passages. Independent annotator agreement remains
unmeasured.

The browser comparison uses the Stage 4 development fixture at 390 × 640 px.
For each condition the script visits cards in displayed order and opens the
first predeclared acceptable title for a task. In Results it activates Show
More as needed. In the grouped and map conditions it starts at the default
topic and visits remaining topics in display order, with Other last. It counts
distinct cards inspected, activations including opening the source, and
initially fully visible controls and cards. Scroll distance and reader time are
outside this trace. The comparison is a deterministic traversal under one
strategy. Readers who can choose a topic from its label may take a different
route. No participants or human performance timings were collected.

## Reproduction

From the repository root, prepare the platform's usual native prerequisites.
Use the existing pinned Small INT8 cache in `dynamic-int8/` or the existing
Small FP32 cache in `float32/`. Put the matching packaged ONNX Runtime on the
platform loader path as described in [Search validation](search-validation.md).
The test reads verified local files and uses no runtime network fetch. Use a
new output path for each command.

```sh
PAPERCUT_EMBEDDING_TEST_MODELS=/path/to/verified/test/cache \
PAPERCUT_EMBEDDING_TEST_FORMAT=dynamic-int8 \
PAPERCUT_EXPLORATION_EVAL_OUTPUT=/tmp/papercut-holdout-int8.json \
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --lib \
  --features experimental-search-embeddings \
  document_uploads::semantic::store::tests::exploration_evaluation::held_out_exploration_evaluation \
  -- --ignored --exact --nocapture

node scripts/search/exploration-eval.mjs /tmp/papercut-holdout-int8.json
```

Repeat with `PAPERCUT_EMBEDDING_TEST_FORMAT=float32` and a new output path.
The output contains only authored fixture results and derived assignments.
The optional scorer output path is created exclusively. The existing lexical
search evaluator and its baseline are separate from this held-out corpus.

The evidence archive for this run contains both native JSON outputs,
both metric outputs, and the Chromium trace and its runner. To repeat
the trace with those files, run `npm exec -- vite --port 3000 --strictPort` from
the checkout and, with Node 24 and Chromium, run
`node /path/to/browser-trace.mjs /path/to/int8-native.json /path/to/fp32-native.json`.
The script feeds the captured responses into the existing development
fixture in an isolated browser profile.

## Retrieval and grouping results

Both checksum-pinned multilingual E5 Small variants completed offline on the
Linux Cloud host, using the packaged ONNX Runtime extracted from the
checksum-pinned Sherpa 2.0.1 archive. The INT8 test used Papercut's dynamic
quantization policy. The FP32 test used the default model precision. All 28
query runs returned a ready response.

### Authored titles and headings

Both variants had the same retrieval scores and final map availability.

| Query | Returned / indexed | Judged relevant | Recall@50 | nDCG@10 | Map |
| --- | ---: | ---: | ---: | ---: | --- |
| English plants | 21 / 21 | 16 | 1.000 | 1.000 | Withheld |
| Arabic water management | 21 / 21 | 16 | 1.000 | 1.000 | Withheld |
| Mixed-language exoplanets | 21 / 21 | 16 | 1.000 | 1.000 | Withheld |
| English database operations | 14 / 14 | 9 | 1.000 | 1.000 | Withheld |
| English exoplanets, unscoped | 50 / 62 | 16 | 1.000 | 0.870 | Withheld |
| Arabic cisterns, narrow control | 4 / 4 | 4 | 1.000 | 1.000 | Withheld |
| Mixed-language jury selection, unrelated control | 21 / 21 | 0 | — | — | Withheld |

The authored runs published **zero maps across ten broad query runs**.
Cluster selection withheld thirteen of fourteen authored query runs. The
remaining case, English plants on FP32, reached labeling with a group of 14
plant passages from all four judged topics and a separate group of two
unrelated Arabic passages. Labeling withheld that cut. No complete labels
were available to grade for any of the authored English, Arabic, or mixed
queries.

Relevant-document and topic coverage through the map were zero on the
authored runs. Under the singleton convention, B-cubed precision was 1.000 by
construction. Recall was 0.250 for the four-member topics and 0.333 for the
three-member database topics, for F1 values of 0.400 and 0.500 respectively.
These figures describe abstention; they do not indicate precise topic recovery.

### Neutral-metadata diagnostic

Replacing titles and headings changed the returned ordering on six queries
for each variant. Both variants published exactly two maps, for mixed-language
exoplanets and for the unrelated jury-selection query scoped to the same
documents. The maps contained identical group memberships across those two
queries. The Arabic group contained eight astronomy passages covering every
detection method and two unrelated Arabic distractors. The English group
contained the other eight astronomy passages, also across all four methods.
Three English distractors remained in Other. In the astronomy query, grouping
covered all 16 relevant passages and 18 of 21 results overall.

| Neutral-metadata astronomy metric | Both variants |
| --- | ---: |
| B-cubed precision / recall / F1 | 0.250 / 0.500 / 0.333 |
| Same-topic English–Arabic pairs assigned together | 0 / 16 |
| Co-assignment Jaccard with authored run | 0.000 |

The labeler chose **كوكب** and **planet**. Both phrases occurred in their
groups' source text and were readable in their own language. They named the
same generic concept and distinguished neither detection methods nor the two
groups semantically. In the jury case, all 18 grouped passages were unrelated
to the requested task. Grounding alone did not establish that these labels
or groups were useful for the query.

Exact stored winner vectors explain the language split on this fixture.
Distances are mean pairwise cosine distances among the 16 judged astronomy
results across the four annotated methods. Lower values indicate closer
vectors.

| Metadata / model | Same method, same language (8 pairs) | Different methods, same language (48) | Same method, different languages (16) | Different methods, different languages (48) |
| --- | ---: | ---: | ---: | ---: |
| Authored INT8 | 0.113 | 0.126 | 0.200 | 0.212 |
| Authored FP32 | 0.110 | 0.121 | 0.193 | 0.206 |
| Neutral INT8 | 0.104 | 0.114 | 0.185 | 0.195 |
| Neutral FP32 | 0.101 | 0.112 | 0.182 | 0.193 |

On this fixture, same-language passages about different methods were closer
on average than cross-language passages about the same method. Metadata
removal made the language split eligible for publication and did not solve
the underlying grouping problem.

## Results, grouped results, and Map

For all ten authored broad-query runs, the scripted Results traversal opened
a predeclared useful source after inspecting one to five cards and using one
activation. Grouped results and Map were unavailable in those runs because
the native response withheld exploration. In the neutral-metadata astronomy
diagnostic, all three views opened microlensing evidence after five cards and
one activation on both variants. This was an ordinal traversal of the returned
evidence; it did not rely on interpreting the generic labels.

For the Stage 4 synthetic fixture, the script verified the same selected evidence
in all conditions. Each cell shows **cards inspected / activations**.

| Task | Results | Grouped results | Map |
| --- | ---: | ---: | ---: |
| Find evidence about coral recovery | 8 / 1 | 2 / 1 | 2 / 1 |
| Find the seagrass retention evidence | 12 / 2 | 10 / 5 | 10 / 5 |
| Find the shore monitoring source in Other | 7 / 1 | 13 / 7 | 13 / 7 |

The grouped and map traces used the same action sequence. Both showed seven
topic controls initially at 390 × 640 px. At 390 × 450 px, Map fit seven
controls and the grouped list fit five. Neither topic view fit a complete
source card at the shorter height. This shows a compactness difference for
the current layout. The effect on recognition, time, and effort requires a
participant comparison.

The ordinary provider-enabled Rust regression suite passed 378 tests,
with 15 ignored. The two explicit diagnostic test invocations also passed.
Neither the lexical evaluator nor its baseline was changed.

## Stage 6 recommendation

**Keep Concept Map unreleased and remove the current exploration experiment
from the release-bound code once the maintainer approves removal.** The
recommendation applies to the Map and its supporting clustering, labeling,
and response metadata. Ranked conceptual search remains available.

- The authored fixture withheld the map on all ten broad runs across the
  two E5 variants. The only authored cut that reached labeling mixed all
  four judged plant topics in one group. On the neutral-metadata diagnostic,
  both variants grouped astronomy by language and returned the same
  memberships for the unrelated jury query. A looser cut would still need
  to address language separation and query relevance. Source-grounded
  labels alone could not recover the missing topic structure.
- The scripted synthetic tasks showed that grouping could reduce the cards
  inspected for one task and add work for another. Grouped results and Map
  used identical action sequences. At the smallest tested viewport, Map
  fit two more topic controls, with no complete source card visible in
  either topic view. The trace measured traversal and layout. Human
  source discovery, interpretation, time, and effort remain unmeasured.
- The eager backend pays some exploration cost even when users stay in
  ranked Results. The isolated 50-result, 1,024-dimension long-text case
  measured 32.88 ms p95, 57.31 ms maximum, and up to 3.45 MiB of extra heap.
  Those are Linux development-host measurements. The 550-document probe
  characterizes a synthetic native scan, and its tail overhead was
  inconclusive. The dependency and license notices, strings in eight
  locales, and accessibility and layout checks add upkeep.
  [Performance methodology and results](search-exploration.md#development-measurements)

This is a small, deliberately balanced corpus of synthetic, single-passage
documents. Scoped queries have a high fraction of judged relevant documents.
The results do not establish retrieval or grouping quality on full books,
real multilingual libraries, several hundred real documents, or deliberately
near-duplicate sources. Native reader, installed WebView, physical-device,
and screen-reader smoke tests remain open. The result supports a decision
about the current experiment. It leaves open whether other ways of grouping
retrieved evidence would help readers.

### Next steps

1. Preserve the held-out fixtures, native outputs, and browser trace in a
   development archive if the maintainer wants to revisit the experiment.
2. After approval, follow the documented removal procedure. Run the native
   and frontend search regressions and check ranked results and original
   source navigation. [Removal procedure](search-exploration.md#removal)
3. If grouping is revisited, use realistic documents and independent
   judgments. Calibrate query relevance, mixed-language topic retention,
   and label specificity on a development set. Freeze the policy before
   testing it with fresh queries, including an unrelated control. Compare a
   grouped list with ranked Results in participant tasks once those checks
   show useful groups. Reconsider the Map only if the same groups in a graph
   improve source discovery or usability compared with the grouped list.

## Grouped-list follow-up

A Linux manual run returned 50 cards and no qualifying Map split. The draft
now tests a grouped list that can show a single supported topic, even when
most cards remain ungrouped. The per-topic silhouette floor is still 0.35.
All returned cards remain available in ranked order. A query-term check
requires source corroboration in at least two returned documents before
publishing topics. This can withhold grouping for valid paraphrases.

This follow-up reused the 62-document Stage 5 sample for regression and
development. It is no longer a fresh holdout for the revised policy.
The original Stage 5 tables above refer to the Map policy.

On the authored-metadata sample, the revised policy produced these topics.
Counts describe members of the named group. Every result remains in Results.

| Query | INT8 | FP32 |
| --- | --- | --- |
| English plants | None | None |
| Arabic water management | None | None |
| Mixed-language exoplanets | planet (8 of 21) | planet (8 of 21) |
| English database operations | retry (2 of 14) | None |
| English exoplanets, unscoped | None | None |
| Arabic cisterns, narrow control | None | None |
| Mixed-language jury selection, unrelated control | None | None |

Both retry passages were judged to concern idempotent retries. The planet
group contained all four detection methods but only English passages. It
offers little help finding a specific method. Neutral metadata still produced
the two language-based astronomy groups, including two Arabic distractors.
Neither model grouped the unrelated control with authored or neutral metadata.
All 28 ranked responses matched the original Stage 5 archive after excluding
the exploration fields.

In Chromium, the native INT8 database response opened on Results. The grouped
list exposed the two retry passages. Both opened their source evidence in the
fixture dialog. Returning to Results and using Show More exposed all 14 cards.
The unrelated response kept ranked results and displayed the query-evidence
diagnostic. This checks the presentation with a real native fixture response.
An installed Linux build and real-library source discovery remain manual tests.

## Real-document comparison

The follow-up uses fresh queries and 35 real English documents from the
PostgreSQL 17 manual and NOAA Ocean Facts. The preparation script preserves
authored headings, paragraphs, and list text, and removes site navigation,
media, and code listings. The 1,049 retained HTML blocks went through the
normal Papercut parser, passage indexer, and native search with multilingual
E5 Small INT8. All three methods received the same ranked passages, source
headings, and winning vectors per query. The corpus includes six substantive
queries and a history question as an unrelated control in each of two sets
of questions. Two questions per set use the full mixed-subject library.
The guarded phrase variant was designed after the first set. The guarded
neighbor variant was compared after both sets had been examined, so its
results are development evidence.

- The existing approach chooses a single cut through the average-linkage
  hierarchy, retains coherent topics at that cut, then extracts labels.
- Close neighbors proposes reciprocal nearest passage pairs, and labels
  each pair using the existing extractive labeler.
- Recurring phrases form groups from a heading or adjacent source phrase
  present in at least two passages. Selection favors phrases supported by
  higher-ranked passages and keeps memberships disjoint.

Both initial alternatives require a content term from the query in the evidence for
each proposed member. This is a lightweight check for local corroboration,
with no claim of semantic relevance. In the review, a group counts as useful
when its label names a concrete answer aspect and every displayed passage
supports it. A coherent group with a generic or misleading label is recorded
separately from a group with unrelated or mixed evidence. This is an author
review of the exact displayed passages, with no participant study or
independent second rater.

| Method | Useful | Weak label | Mixed or off-topic | Total |
| --- | ---: | ---: | ---: | ---: |
| Existing hierarchical cut | 1 | 3 | 15 | 19 |
| Close neighbors | 3 | 5 | 31 | 39 |
| Recurring phrases | 3 | 1 | 35 | 39 |
| Guarded recurring phrases | 2 | 3 | 8 | 13 |
| Guarded close neighbors | 3 | 4 | 6 | 13 |

Guarded phrases require a meaningful recurring phrase among the first eight
cards and a shared query term appearing in at most half the returned
documents. Guarded neighbors require reciprocal nearest passages, a
first-three anchor, both members among the first eight, a shared query term,
and a label that passes the topic-word filter. All five methods withheld
groups on both unrelated controls. The native rerun matched all 14 ranked
responses and all 123 group memberships and labels to the reviewed outputs.

The draft uses guarded neighbors. They kept the three useful pairs from
unrestricted neighbors while displaying one-third as many groups. **WAL**
linked physical backup and replay, **heap page** linked index-only scans
with visibility map checks, and **hypoxic** linked nutrient runoff with
oxygen depletion. Recurring phrases surfaced **ocean acidification** and
**coral bleaching**, but the raw method also grouped by boilerplate such as
“does not” and “Tip”. The guarded phrase method reduced that problem and
missed both useful PostgreSQL pairs.

Six of the 13 selected groups still mixed evidence or missed the question.
For example, a common occurrence of “ocean” linked an acidification result
to a bleaching transcript, and shared surface vocabulary linked wind-driven
upwelling to astronomically driven tides. A shared query term is a useful
filter with a low ceiling. These results support another **unreleased**
smoke test. The two English sources, one embedding variant, and the rater's
subjective label judgments limit conclusions about other libraries.

[Source URLs, queries, and snapshot hashes](../scripts/fixtures/search-exploration/real-documents/manifest.json) ·
[Per-group judgments](../scripts/fixtures/search-exploration/real-documents/judgments.json)

### Reproduce the real-document comparison

Save the public HTML snapshots listed in the manifest as `<key>.html` in a
local directory. The preparation script takes that directory and a new
output path, checks the snapshot hashes, and writes the corpus for the
ignored native test. Python with lxml is needed only for this preparation.
The repository keeps the source references and judgments alongside the
test. The fetched texts stay in the local corpus.

```sh
python scripts/fixtures/search-exploration/real-documents/prepare.py \
  /path/to/html-snapshots /tmp/papercut-real-corpus.json

PAPERCUT_EMBEDDING_TEST_MODELS=/path/to/verified/test/cache \
PAPERCUT_EXPLORATION_REAL_CORPUS=/tmp/papercut-real-corpus.json \
PAPERCUT_EXPLORATION_EVAL_OUTPUT=/tmp/papercut-real-comparison.json \
cargo test --manifest-path src-tauri/Cargo.toml --locked --offline --lib \
  --features experimental-search-embeddings \
  compare_real_exploration_methods -- --ignored --nocapture
```

Use the platform's prepared ONNX Runtime on the loader path. The test
exports all method outputs for each ranked response and checks that the
native response exactly matches the selected method. [Native prerequisites](search-validation.md)

### Rank-window follow-up

A Linux smoke test returned 50 cards and reported that no reciprocal pair
met the rank limits. To isolate that check, the native evaluator now emits
each rank window on the same ranked response and exact passage vectors.
The first limit applies to the better-ranked member, and the second limit
applies to both. The sweep holds reciprocity, shared query-term eligibility,
labeling, and the group cap fixed.

The first run reuses the 14 queries over 35 PostgreSQL and NOAA documents.
The second adds 19 PostgreSQL manual pages and runs five unscoped queries
over 54 documents. The queries include a history question as an unrelated
control. Use the original and extension manifests together to reproduce the
second run. Pass the extension manifest as the final argument to
`prepare.py`, then run the same ignored native test with the prepared corpus.
[Added source URLs, snapshot hashes, and queries](../scripts/fixtures/search-exploration/real-documents/rank-window-manifest.json)

| Ranks required | Useful | Weak label | Mixed or off-topic | Total |
| --- | ---: | ---: | ---: | ---: |
| Top 3 / top 8 | 4 | 4 | 7 | 15 |
| Top 3 / top 12 | 4 | 4 | 8 | 16 |
| Top 5 / top 12 | 4 | 4 | 11 | 19 |
| Top 5 / top 16 | 4 | 4 | 11 | 19 |
| Top 8 / top 20 | 4 | 4 | 14 | 22 |
| Any returned ranks | 4 | 4 | 16 | 24 |

Each query on the expanded library returned 50 cards. Every window
published the same two groups there, of which one was useful. The covering
index query reproduced the rank failure. Allowing the second passage into
the top 12 advanced it to the shared-term check. The top-20 window reached
labeling, and neither window produced a topic. Both sets' unrelated
controls stayed ungrouped at all widths.

All nine added groups came from the original sample and missed the
question or mixed different evidence. For example, widening to top
5 / top 12 introduced SQL dump passages for a standby acknowledgement
query. The draft retains top 3 / top 8. The result is specific to these
English queries and the INT8 model. A private library can contain good
pairs at lower ranks, and the public sample shows that passing rank
can expose a different bottleneck.

[Judgments for groups first seen in this sweep](../scripts/fixtures/search-exploration/real-documents/rank-window-judgments.json)

### Query-term inspection follow-up

The five-query, 54-document rerun returned the same ranked cards, groups, and
rank-rejected pairs after adding the local term inspector. Across the rejected
pairs, 52 shared-term occurrences failed the topic-word filter and 12 were
too common. Two passed the shared-term check, and their pairs still failed
labeling. These counts are term occurrences across pairs. The separate
unit fixture covers matches outside the checked passage evidence.

Keep the draft available for local testing and leave automatic topics and Map
unreleased. A private-library review can identify a specific rule worth testing
if several clearly useful pairs fail that same rule. The rank sweep provides
evidence against a blanket widening, and the scripted view comparison provides
no evidence of an advantage over grouped results beyond compactness.

A separate prototype could show a document-by-phrase evidence grid for terms
the reader selects. The cells would show verified matches within the stated
search scope and open the original section in the reader. This would test a
different task: seeing which sources cover a chosen subject and where they
discuss it. Compare it with ranked Results on source-finding and cross-document
reading before deciding whether to ship it.
