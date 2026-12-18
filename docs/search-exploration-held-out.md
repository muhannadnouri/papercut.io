# Held-out multilingual Passage Map replay

**Result.** Ranked List and the existing Passage Map each found useful second-source evidence on four of the five runnable tasks. The typed Semantica graph offered no first step. Neither lightweight graph variant increased success. This run supports retaining Passage Map as a draft experiment and gives no reason to start a native knowledge graph.

## What was recovered and what was frozen

I checked the handoff paths, local experiment and worktree directories, Git history, and project memory for the 104-document corpus, its extension manifest, and the alternate-passage replay artifacts. The previous `/workspace` was unavailable. I recovered the previously verified 35-document PostgreSQL and NOAA material, along with the later 50-document diagnostic run and its cached Small INT8 model. The original 104-document bundle and replay files did not turn up. This result is a **held-out replay**, with a different set of documents and queries.

I froze the protocol and 50 snapshot checksums before inference in `14e97737`. The corpus contains 18 English, 17 Spanish, and 15 Arabic excerpts from public documents. The URLs are disjoint from the available 50-document development fixture. The books also differ from the earlier two literature probes. Membership of the historical 104-document corpus is unknown. The fresh suite revisits several historical topics with new tasks and inputs, including DNS, eclipse geometry, and Arabic seismology. It also covers HTML text direction and a comparison of attributed political arguments. The book excerpts come from public-domain editions in the US. [Frozen manifest and reproduction](../scripts/search/experiments/knowledge-graph/held-out/README.md) · [Frozen tasks and reference claims](../scripts/search/experiments/knowledge-graph/held-out/protocol.json) · [Mill](https://www.gutenberg.org/ebooks/34901) · [Locke](https://www.gutenberg.org/ebooks/7370) · [The Federalist Papers](https://www.gutenberg.org/ebooks/1404)

The preflight exposed a fixture error. The preparer flattened embedded CSS into body text, including in the Spanish `dir` entry. Removing embedded elements changed ten prepared documents. I retained the preflight and corrected the fixture by removing embedded style, script, template and noscript elements before extracting source text. This correction was committed as `8957e9b1` before comparison scoring. Snapshot checksums, tasks, centers, and scoring rules stayed fixed. The native replay scanned 1,399 indexed passages after the correction, and the source-checked body export contained 990 passages.

## Same-start comparison

I reused A–E and the three-inspection budget from the previous experiment. Retrieval stayed fixed within each query. I checked the starting passages before inspecting paths, then graded a pool presented by source ID with the arm and rank labels hidden. The individual judgments come from one reviewer familiar with the protocol. The walks are deterministic. They establish route behavior under the stated inspection policy.

| Arm | Useful second source | New inspections | Off-topic | Duplicate | No first step |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · Ranked List | 4/5 | 8 | 1 | 1 | 0 |
| B · Passage Map | 4/5 | 9 | 0 | 2 | 0 |
| C · Shared-term ordering of the existing map links | 4/5 | 8 | 0 | 1 | 0 |
| D · Term co-occurrence | 4/5 | 8 | 3 | 1 | 0 |
| E · Semantica typed endpoints | 0/5 | 0 | 0 | 0 | 5 |

The sixth planned task, mixed-direction HTML, had an unavailable common start. After cleaning, the fixed Spanish `dir` winner discussed CSS overriding the attribute and still did not establish the stipulated base-direction premise. Useful W3C and Spanish `bdi` passages were present elsewhere in List. The denominator preserves that retrieval failure. [Passage judgments](../scripts/search/experiments/knowledge-graph/held-out/judgments.json)

| Task | Common start | List inspection ranks | Map inspection ranks | Outcome |
| --- | ---: | --- | --- | --- |
| DNS negative caching | 2 | 1 → 3 → 4 | 1 → 4 → 6 | Both exhausted the budget. RFC 2308 at rank 5 described the negative-cache TTL rule and was also the fourth visible neighbor of the map center. A reader choosing by title could have reached it in either view. [RFC 2308](https://www.rfc-editor.org/rfc/rfc2308.html) |
| Spanish HTTP revalidation | 2 | 1 | 3 → 1 | Both found the specific ETag comparison and revalidation procedure. The selected passage did not spell out weak comparison. The Map inspected a repeated explanation of cached reuse first. [MDN ETag](https://developer.mozilla.org/es/docs/Web/HTTP/Reference/Headers/ETag) |
| Arabic seismic waves | 2 | 1 → 3 | 1 → 3 | Both encountered a repeated P-wave description, then a new S-wave distinction about arrival and propagation through solids. |
| Mixed-language eclipse | 10 | 1 | 12 | List found an Arabic account of penumbral dimming. Map found the orbital-node constraint in an English NASA source. The English and Spanish lunar excerpts at ranks 10 and 16 repeated the five-degree inclination explanation and were linked in both directions. The translated edge supplied no new evidence for this task. [NASA eclipse background](https://science.nasa.gov/svs/eclipse-background/) · [NASA Ciencia lunar eclipses](https://ciencia.nasa.gov/eclipseslunares/) |
| Attributed liberty arguments | 1 | 2 | 2 | Both reached the Federalist account of using republican procedures to protect rights from a minority faction. I counted that as a second author's concrete mechanism. Locke's winning passage was from §59 and gave related background. His more direct argument in §57 was in the indexed body. Reclassifying the Federalist passage as background reduced A–D equally to 3/5. [Second Treatise](https://www.gutenberg.org/ebooks/7370) |

The three controls each had 50 eligible centers. B and C exposed **630** directed links across the controls, D exposed **547**, and E exposed **0**. Links between unrelated returned results should be interpreted against the query, even when the underlying sources are related to each other. D reduced overall link exposure relative to B on these controls. On the answerable DNS task it routed through three political theory passages instead of useful evidence. E's empty control graphs accompanied complete abstention on the answerable tasks.

## Source grounding and resources

The pinned Semantica 0.8.0 pattern run emitted 11 raw typed candidates from the 990-body-passage inventory, representing 10 distinct candidates after removing a duplicate emission. All were `located_in`. None had a uniquely grounded byte span, and review found none supported by the original passage. Examples include ordinary words chosen as arguments and a location predicate imposed on Mill's discussion of liberty and despotism. There is no retained precision denominator because there were no retained edges. The raw precision was 0/11 emissions. All 12 predeclared reference claims were present in the exported body passages, and none were recovered as typed claims. The 1,553 fallback associations were counted separately. These findings concern the tested no-model pattern configuration. [Individual claim and reference judgments](../scripts/search/experiments/knowledge-graph/held-out/claim-judgments.json)

Measured with the pinned Python environment on the Core Ultra 5 325 Linux host, using a fresh process for each run. The 85-document workload combines the 50 held-out documents with the 35 checksum-verified PostgreSQL and NOAA documents. It measures extraction over distinct document inventories instead of intentionally replicating sources.

| Real documents | Body passages | Whitespace tokens | Distinct bigrams | Build wall / CPU seconds | Peak RSS | Incremental 7-passage source |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 990 | 55,341 | 36,467 | 3.19 / 3.24 | 51.7 MiB | 18.69 ms |
| 85 | 1,930 | 103,910 | 59,219 | 6.92 / 7.00 | 58.6 MiB | 19.01 ms |

Both measured typed indexes had zero endpoint keys, so warm typed lookup has no meaningful sample. The timings cover Python extraction and postings construction. Prior measurements on replicated 100–500-document workloads remain separate throughput diagnostics. Packaged mobile, target-device resource budgets, and persistent graph mutation remain unevaluated.

## Verification and decision

The two cleaned native exports were byte-for-byte identical, including ranked results, source targets, graph rows, and body inventory. The five scored paths and all control counts reproduced. The native semantic suite passed 33 tests with three opt-in probes skipped in the focused run. The held-out evaluator ran separately twice using the verified cached model. The source archive was checksum-verified and kept with the local evidence.

This completes the fresh held-out alternative available from this checkout. The exact original replay still depends on its archived inputs. The one-reviewer judgments leave independent annotation open, and the human reader pilot is paused. Keep List as the default, preserve the current optional Passage Map in the draft, and hold Stage 8. Neither reranking by shared terms nor widening the graph is supported by an additional discovery success in this replay.
