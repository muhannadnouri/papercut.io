# Offline shared-concept Passage Map experiment

**Decision.** Keep Ranked List and the current optional Passage Map. The hybrid admitted new neighbors, while the inspected paths and success rate stayed identical to Map. Several new neighbors connected unrelated subjects through generic phrases.

The experiment reuses the cleaned 50-document multilingual native export, original ranked passages, predeclared starts, and three-inspection policy from the [held-out replay](search-exploration-held-out.md). The follow-up is a reuse of that set. I fixed one hybrid rule before examining its paths. A previously unlinked passage can take one of the five neighbor slots if it shares at least two rare normalized two-word phrases with the center. The phrases must occur in two through five eligible documents, with both words at least three letters long. The new neighbor follows the first existing neighbor. Ranked order breaks admission ties and the final existing neighbor is displaced if necessary. Auxiliary exclusions and exact-copy filtering still apply. [Protocol](../scripts/search/experiments/knowledge-graph/held-out/hybrid-protocol.md)

| Method | Useful second source | New inspections | Off-topic | Duplicates | Control links |
| --- | ---: | ---: | ---: | ---: | ---: |
| A · Ranked List | 4/5 | 8 | 1 | 1 | — |
| B · Current Passage Map | 4/5 | 9 | 0 | 2 | 630 |
| H · Hybrid admission | 4/5 | 9 | 0 | 2 | 635 |

The sixth task still lacked a qualifying starting excerpt. The original 150 eligible control centers were retained. A and B matched their saved baseline paths when recalculated. H reproduced every B path, including its first-hop choices from the five scored centers. It exposed no previously unreviewed passage within those budgets. The two offline runs were byte-identical.

| Task | Added edges | Displaced edges | What changed for the scored walk |
| --- | ---: | ---: | --- |
| DNS negative caching | 6 | 4 | Both maps exhausted the budget. The useful RFC was already the fourth link from the start. |
| Spanish HTTP revalidation | 0 | 0 | Both reached the ETag procedure after a repeated explanation. |
| Arabic seismic waves | 5 | 3 | Both reached the S-wave distinction after a repeated P-wave passage. The five new edges were elsewhere. |
| Mixed-language eclipse | 0 | 0 | Both reached the orbital-node explanation. |
| Attributed liberty arguments | 0 | 0 | Both reached the Federalist passage. |
| Mixed-direction HTML | 2 | 2 | Starting excerpt still unavailable. |
| Three controls | 8 | 3 | Five additional visible links across the same control centers. |
| **Total** | **21** | **12** | **No change to the five scored paths.** |

The DNS query linked its negative-caching standard to Mill's *On Liberty* through phrases such as “that the” and “with the.” On the seismology query, new links paired DNS material with political theory. Rare terms within a small response can still carry little subject meaning. One new link joined related astronomy passages on the DNS task and supplied no evidence for that question. The local edge audit records the source pairs, matched phrases, and displaced neighbors. None of these changes appeared in the scored paths.

The result supports leaving this rule out of production. An additional retrieval experiment would need a specific recurring miss and fresh evaluation material. The recorded DNS miss concerns the inspection order because the useful link already existed. The separate [information architecture and usability review](passage-map-ux-review.md#information-architecture-and-priority-plan) gives the current interface priorities. The human pilot stays paused.

Run the replay with the existing pinned evaluation environment. It uses no Semantica extraction calls and performs no inference or network requests.

```sh
python hybrid.py NATIVE.json SCORE.json judgments.json HYBRID.json
```
