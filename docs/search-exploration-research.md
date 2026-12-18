# Passage Map and knowledge-graph research

**Decision.** Keep Ranked List as the default and Passage Map as a draft experiment. The Semantica configuration tested here supplied no new successful discovery path, abstained on 15 of 16 runnable tasks, and surfaced unsupported claims with locatable source spans. The evidence does not justify a native graph implementation or a production dependency. Stage 8 is reserved for maintainer review.

This report covers draft head `0631b323fef4382e55a3c646203dd9488384f1cf` and development-only evaluation work on `experiment/concept-map`. The [existing experiment record](search-exploration.md) remains the source for the earlier 104-document walkthrough and offline replays. [Reproduction instructions and frozen protocol](../scripts/search/experiments/knowledge-graph/README.md) · [Tasks and reference claims](../scripts/search/experiments/knowledge-graph/tasks.md) · [Individual passage judgments](../scripts/search/experiments/knowledge-graph/judgments.json)

## Draft and baseline audit

- GitHub confirmed that PR #120 is open and in draft at the same head as the local branch. Its title and test instructions describe the retired Grouped Results implementation. The review summary predates the audited head. One unresolved inline review thread is marked outdated and points to a fixture URL whose query-parameter example has since been removed. [Draft PR and discussion](https://github.com/muhannadnouri/papercut.io/pull/120)
- GitHub Actions listed successful Linux and Windows desktop smoke jobs. The general Checks job stopped at the npm dependency audit, which flagged a critical Vite advisory. That workflow does not establish coverage of the installed Passage Map checklist. [Exact-head CI run](https://github.com/muhannadnouri/papercut.io/actions/runs/49898015126) · [Vite advisory](https://github.com/advisories/GHSA-p4f5-76q4-ffq7)
- The native map reuses the one source-validated winning passage per document from the bounded 50-result response. The optional payload has at most 250 neighbor indices, derived from at most 1,225 cosine comparisons. The qualifying distance is below 80% of both endpoints' upper-median distances to the full result set, with a small numeric tolerance. Auxiliary results still contribute to those medians, and are then excluded as centers and destinations. The existing ten-second query budget, 250 ms start margin, readiness check, provider guard, and final snapshot validation apply.
- Body roles and exact bibliography labels exclude map endpoints. Authored list fragments are eligible and retain their original headings and UTF-8 source spans. The ranking and context contract stays intact. The React boundary validates optional indices and keeps view, center, selection, and trail with the ready response. Reader Back reuses it. Query, scope, index, and model changes invalidate it.
- All 35 checked-in manifest URLs returned the recorded SHA-256 bytes. The native evaluator reproduced an identifiable 35-document, 14-query baseline. The full 104-document extended corpus, extension manifest, earlier alternate extractor, and per-arm replay files were unavailable in the inspected locations. The 35-document run scanned 1,089 passages on all-library queries. Adding the authored diagnostics yielded a separate 50-document, 20-query response set with 1,119 indexed passages. The ten unchanged scopes produced identical serialized responses across both corpora. The broader corpus changed the all-library result sets.
- MemSearch recall succeeded on a disposable copy of the project index. October 7 records about authored Arabic fixtures and blind relevance review reinforced the distinction between diagnostic and independent grading. They did not identify the December fixture or experiment artifacts.

## Installed Linux and regression checks

- Focused frontend checks passed 49 tests in five files. The frontend build, i18n and TypeScript checks, and search regression evaluator passed. The regression evaluator reported Document Recall@10 of 0.911 on its own fixture.
- The focused native semantic suite passed 33 tests with three ignored probes. The public-35, mixed-50, structured-HTML, and full-body export runs exercised the cached Small INT8 model independently. The full-body export produced identical query responses to the original mixed-50 run, including ranks, scores, text, context, source spans, and neighborhood rows.
- The eight-source structured-HTML native replay returned marked navigation and a standalone heading at ranks 1 and 2. Both were excluded. The short list item at rank 4 retained its heading and linked to rank 5. That verifies native role handling with actual E5 embeddings. Packaged WebView results are recorded separately below.

### Packaged Linux walkthrough

Built `Papercut_1.11.3_amd64.deb` with `npm run desktop -- --bundles deb` on CachyOS Linux x86-64 with WebKitGTK 2.54.5. The archive SHA-256 is `f5d869dc42ce3d59c0932dddef07008167a3cfcdcc2ef2c0ff420614b79a11c6`. The smoke test launched the extracted Debian payload with its bundled shared libraries on a private Xvfb display and D-Bus session. Package-manager registration, system integration, narrow RTL, and other operating systems remain outside this walkthrough.

1. Imported the eight structured HTML fixtures through **Import → Files**. The disposable profile showed eight user uploads. Enabled cached multilingual E5 Small INT8 and built the disposable index in the app.
2. Submitted `harbor crossing at low tide`. Ranked List included the navigation and heading as the first two results. The map picker omitted both. The map began at rank 4, **Harbor field notes**, with rank 5 linked. The selected excerpt retained the **Harbor crossing instructions** heading and the unpunctuated **At low tide** list item.
3. Recentered from rank 4 to rank 5. Switching to List and back preserved that trail. Selected rank 4 without recentering and opened it. The reader highlighted **At low tide** as the original list item under its heading. Reader Back restored the map, rank-5 center, selected rank-4 passage, and rank 4 → 5 trail.
4. Submitted `when to walk the harbor path`. It returned to List. The reopened map had no prior trail. Established a new trail and excluded Hillside. This reset to List again. Reopened the scoped map with keyboard navigation and confirmed the trail was empty. Changing to an include scope for Hillside suppressed the map. Clearing scope restored full List and the map option.

## Same-start discovery and fixed candidate pool

The 35 checksum-verified public documents cover PostgreSQL and NOAA. The 15 additional HTML documents were authored to test concept ambiguity, attributed claims, negation, conditionality, duplicate translations, and English, Arabic, Spanish, and mixed-language searches. They are controlled diagnostics. All five arms used the same returned passages. The graph arms shared the same eligible centers. List and the map followed predeclared scripted policies. The replay records an alternating comparison order. The passage review hid the arm labels, and the reviewer had already seen the ranked results while validating the common starts. The judgments came from a single reviewer involved in fixture authorship.

Each arm had three new passage inspections from a common, preselected source and stopped when it found useful additional evidence. A known initial claim, its equivalent translation, and relevant background were insufficient. One planned task was unavailable because the selected recovery passage only discussed post-restore maintenance. Three unrelated queries lacked a legitimate start and were used as link-exposure controls.

| Arm | Useful second source within budget | Inspections | Off-topic | Duplicate | No first inspection |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · Ranked List | 12/16 | 26 | 5 | 1 | 0 |
| B · Passage Map | 8/16 | 25 | 6 | 0 | 3 |
| C · Passage Map reordered by shared terms | 8/16 | 24 | 7 | 0 | 3 |
| D · Term co-occurrence graph | 7/16 | 32 | 13 | 0 | 2 |
| E · Semantica typed-claim endpoint graph | 1/16 | 2 | 0 | 0 | 15 |

| No-start control | Eligible centers | B | C | D | E |
| --- | ---: | ---: | ---: | ---: | ---: |
| American independence | 50 | 191 | 191 | 225 | 8 |
| Sherlock Holmes | 50 | 182 | 182 | 230 | 8 |
| Violin-bow material | 50 | 195 | 195 | 215 | 8 |
| **Total directed edges** | **150** | **568** | **568** | **670** | **24** |

Control counts measure query-conditioned exposure from all eligible centers. An edge can connect two semantically related passages and still fail the task. Arm E's low count needs to be read alongside its abstention.

- The map reached the PostgreSQL visibility map at rank 6 after two background passages. List exhausted its budget before rank 6. Shared-term ordering surfaced it first. This is a second observed example of deeper discovery beyond the immediate List budget, on a different topic from the earlier CDC-to-NHS handwashing path.
- Shared terms also moved useful material out of budget. On tides and upwelling, the original map reached rank 1 directly. Shared terms sent the walk to ranks 15, 14, and 8, all off-topic. For the Spanish isolation task, the original map reached useful transaction-isolation evidence at rank 2 and the reordering missed it.
- Co-occurrence reached useful B-tree bounds evidence for the Arabic query via an English background passage. The original map took three off-topic steps. The association graph also produced the most control edges and off-topic inspections.
- The typed graph reached the fictional lab's location at rank 1 from the founding passage at rank 2, via the disputed claim at rank 3. List reached the location on the first inspection. The original map followed the same two-step path as the typed graph.

The walks establish what these deterministic policies inspected. A person can choose another neighbor, use a different cue, or return to List. This run did not measure human reading time, intent, navigation difficulty, or demand for a card-level entry point.

### Individual paths

Ranks are one-based. Each cell lists the new passages inspected. A checkmark marks a useful passage. A dash indicates there was no new passage to inspect.

| Task | Start | A | B | C | D | E |
| --- | ---: | --- | --- | --- | --- | --- |
| pg-locking | 1 | 2 ✓ | 4 → 5 → 8 | 2 ✓ | 2 ✓ | — |
| pg-index | 2 | 1 → 3 → 4 | 3 → 6 → 7 | 3 → 6 → 7 | 7 → 3 → 18 | — |
| noaa-reefs | 1 | 2 ✓ | — | — | — | — |
| noaa-oxygen | 3 | 1 → 2 → 4 | — | — | 5 → 4 → 10 | — |
| noaa-acid | 1 | 2 → 3 ✓ | 2 → 5 → 4 | 2 → 3 ✓ | 2 → 9 → 3 ✓ | — |
| check-pg-pitr | 1 | 2 ✓ | 2 ✓ | 2 ✓ | 2 ✓ | — |
| check-pg-heap | 1 | 2 → 3 → 4 | 5 → 14 → 6 ✓ | 6 ✓ | 4 → 7 → 2 | — |
| check-pg-standby | 1 | 2 → 3 → 4 | 2 → 11 | 2 → 11 | 4 → 13 → 2 | — |
| check-noaa-heat | 1 | 2 ✓ | 2 ✓ | 2 ✓ | 2 ✓ | — |
| check-noaa-shellfish | 12 | 1 ✓ | — | — | 11 → 4 → 2 | — |
| check-noaa-flow | 2 | 1 ✓ | 1 ✓ | 15 → 14 → 8 | 12 → 3 → 9 | — |
| diag-btree | 1 | 2 ✓ | 2 ✓ | 2 ✓ | 2 ✓ | — |
| diag-btree-ar | 1 | 2 → 3 ✓ | 18 → 36 → 35 | 18 → 36 → 35 | 2 → 7 ✓ | — |
| diag-isolation-es | 7 | 1 ✓ | 2 ✓ | 14 → 12 → 10 | 11 → 4 → 28 | — |
| diag-labor-mixed | 1 | 2 ✓ | 3 ✓ | 3 ✓ | — | — |
| diag-lab | 2 | 1 ✓ | 3 → 1 ✓ | 3 → 1 ✓ | 3 → 1 ✓ | 3 → 1 ✓ |

## Relationship extraction and provenance

The tested release was `semantica==0.8.0` on Python 3.12.14, with the base distribution and its locked transitive dependencies. Package metadata requires Python 3.11.5 through 3.13 and includes 22 mandatory dependencies, including NumPy, SciPy, pandas, scikit-learn, NetworkX, and PyArrow. The venv occupied about 508 MiB on this machine. The two extractors ran without extras, API keys, model downloads, or a network connection during inference. `NERExtractor(method="pattern")` is explicit because the class default is ML. `RelationExtractor(method="pattern")` still emits fallback relations from co-occurrence and adjacency, which the experiment classified as associations. [PyPI release](https://pypi.org/project/semantica/0.8.0/) · [Extraction documentation](https://github.com/semantica-agi/semantica/blob/main/semantica/semantic_extract/semantic_extract_usage.md)

The pattern extractor accepted English forms for founding, location, employment, birthplace, and acquisition. No pattern captured the technical B-tree claim in the reference set. Of six predeclared affirmative claims in the diagnostic reference, four appeared as raw typed candidates and two survived the strict span check. This is small-fixture recall of 4/6 raw and 2/6 after span validation. Nine unique typed candidates appeared over the fixed responses, four with a recoverable exact span. Four of nine raw typed candidates were semantically supported. Two of four exact-span candidates were semantically supported. These precision denominators include all raw or all retained typed candidates, respectively, from both public and authored passages.

| Fixed-pool evidence | Typed output | Judgment |
| --- | --- | --- |
| Lab founding and location | Correct founding and location types in raw outputs | Dropped for inconsistent entity occurrence offsets. Repeated names in the same excerpt pointed to later mentions |
| Lab employment and a birthplace | Correct types, original offsets | Two supported and locatable retained candidates |
| Disputed founding | Founding assertion with exact match | The governing clause says evidence has not established it |
| Possible relocation | Location assertion with exact match | Conditional, and the subject includes the word “If” |
| Three public passages | Location matches on ordinary capitalized words or navigation-like text | Unsupported, with no uniquely mapped pair of spans |
| Spanish founding and technical B-tree relation | Association only, or no typed claim | Missed reference relations |

For each candidate the export retains the document, section, heading, passage digest, extractor version, known language, and original excerpt. A match with uniquely aligned entity occurrences also retains the exact UTF-8 section byte span. Excerpt qualification, attribution, and polarity still require review. No raw confidence score was used as a calibrated probability. MinIE models polarity, modality, and attribution explicitly. WebIE includes no-fact examples and tests cross-lingual transfer. Those are better methodological references for expanding an independently annotated set than treating extraction counts or exact locations as product quality. [MinIE](https://aclanthology.org/D17-1278/) · [WebIE](https://aclanthology.org/2023.acl-long.428/)

## Multilingual, abstract concepts, and Explorer UX

- The English employment probe yielded a typed relation. The same names in the Spanish probe shared lexical keys and yielded an association only. The Spanish probe with an accented personal name missed that name. The Arabic attributed division-of-labour probe yielded no entities or typed relation. The English B-tree query made both the Spanish equivalent of the starting excerpt and a different Spanish B-tree passage available as first-hop map neighbors. The typed graph surfaced neither.
- The two short public-domain prose probes yielded no typed relation. In *The Wealth of Nations*, the passage concerns circulating capital and its use in sustaining labour. In *Don Quijote*, Sancho was recognized as an unknown entity, although the passage expresses a character's view of liberty. Exact bigrams also linked database isolation and social isolation through ordinary adjacent words, which illustrates how co-occurrence can collapse distinct senses. [Project Gutenberg edition of The Wealth of Nations](https://www.gutenberg.org/ebooks/3300) · [Project Gutenberg edition of Don Quijote](https://www.gutenberg.org/ebooks/2000)
- Semantica's React and Sigma.js Explorer offers a focused ego view and inspectable lineage. Papercut already has the core interactions that matter here, including bounded neighbors, a trail, and the original excerpt. The research supports retaining those and using source inspection as the test of a future edge label. A dashboard or larger graph renderer would add maintenance before a reader need has been established. [Knowledge Explorer documentation](https://github.com/semantica-agi/semantica/blob/main/docs/explorer-setup.md)

## Expanded pool and resource measurements

The optional native export read all 955 indexed body passages across the 50 sources using the same source snapshots and body ranges as retrieval. It checked each passage's stored content hash against its exact UTF-8 source span. The existing response arrays were identical with the export enabled. The expanded inventory has a different scope from the fixed-pool traversal and was examined after freezing that comparison.

The winner union contained 210 distinct eligible passages, nine raw typed candidates, four candidates with exact spans, and 220 fallback associations. The full body export returned 14 raw typed candidates, the same four with exact spans, and 773 fallback associations. All five additional typed candidates were unsupported location claims based on ordinary words. No new grounded endpoint or useful graph path resulted from expanding this pool.

Measurements were made on the available machine with an Intel Core Ultra 5 325, eight logical CPUs, 24 GB nominal RAM, CachyOS Linux x86-64, and CPython 3.12.14. A fresh Python process ran each scale, pinned to logical CPUs 6 and 7. The 100-, 250-, and 500-document cases replicate the 50 original documents under distinct IDs. They vary processing load and posting-list size while holding language diversity and vocabulary fixed. Whitespace token counts are a workload measure. They differ from E5 tokenizer counts.

| Documents | Passages | Whitespace tokens | Unique bigrams | Raw typed candidates | Build wall / CPU seconds | Peak RSS MiB | First / mean warm lookup µs | Typed postings JSON bytes |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 955 | 48,861 | 25,128 | 14 | 5.63 / 5.67 | 55.6 | 8.17 / 1.09 | 231 |
| 100 | 1,910 | 97,722 | 25,128 | 28 | 11.14 / 11.19 | 56.6 | 7.45 / 0.70 | 375 |
| 250 | 4,775 | 244,305 | 25,128 | 70 | 27.90 / 27.87 | 59.8 | 8.51 / 0.75 | 807 |
| 500 | 9,550 | 488,610 | 25,128 | 140 | 55.56 / 55.33 | 65.1 | 18.48 / 0.94 | 1,527 |

The five-passage incremental document took about 32–33 ms after loading the extractor. Lookup unions postings for four typed endpoint keys and excludes rendering, retrieval, source loading, and graph ranking. The small serialized payload contains the typed lookup index alone. Claim evidence, the passage inventory, and the Python environment carry separate storage costs. Document replacement and deletion would need to remove every document-version contribution from the concept and claim indexes before publishing a new generation. The disposable benchmark did not implement persistent mutation handling. Measurements on the other target computers and mobile devices remain open.

## Hypotheses and review

| Hypothesis | Finding |
| --- | --- |
| H1 · More useful relationships | Unsupported in this configuration. The only successful typed path also worked in both existing views |
| H2 · Less drift | Typed exposure fell sharply along with coverage. Term co-occurrence increased off-topic exploration. The typed negative-control link count was still nonzero |
| H3 · Complementary evidence unavailable to similarity | Term co-occurrence found one useful route on the Arabic B-tree query that B missed within budget. The typed arm found no comparable gain |
| H4 · Easier deeper exploration | List performed better in the scripted walks, with one clear deeper map path as an exception. Human efficiency and entry-point behavior remain unmeasured |
| H5 · Multilingual concept resolution | The patterns and exact terms failed to establish multilingual identity, sense separation, and attribution. Many comparison cases were authored |
| H6 · Sustainable implementation cost | Resource measurements are local feasibility diagnostics. Production storage, invalidation, incremental integration, and target-device budgets remain unevaluated |

Keep the production baseline in place. The strongest reason for further UX work is the visibility-map and handwashing deeper-discovery evidence. A reader-led comparison would test whether people can repeat that benefit after choosing their own starting source and whether they expect a control on the result card. The current extraction evidence gives no reason to begin Stage 8.

The original 104-document replay, independent multilingual review, device and mobile coverage, and the remaining acceptance criteria are open. The supplied research brief ends mid-item at “At least.” The report covers the instructions available in that brief.
