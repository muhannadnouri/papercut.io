# Search and Passage Map Research Summary

**The branch has reached a natural stopping point for broad search
experiments.** Keep List as the default and Passage Map as an optional
draft view. The clearest value is opening and verifying an original
passage, then returning to the search or reading position.

## What We Learned

| Area | Decision |
| --- | --- |
| **Results and navigation** | Keep ranked cards with a prominent source excerpt and exact reader target. List found a useful second source in 12/16 scripted cases and 3/3 paired desktop walkthroughs. Map found one in 8/16 and 1/3 respectively. It also surfaced useful lower-ranked sources on individual routes. Keep its small similarity neighborhood and Back to List recovery. |
| **Source context** | Keep Nearby Text and the ordinary reader as the verification path. Optional cross-heading context recovered three corrections on authored fixtures and added zero passages on the published manuals. |
| **Search ranking** | Keep Keyword and Conceptual as explicit choices. Restricted fusion and bounded reranking did not show repeatable evidence gains. Automatic excerpt replacement recovered some answers and displaced others. |
| **Noise and duplication** | Keep navigation filtering and overlap consolidation offline. The filters removed marked chrome while leaving topical first excerpts unchanged. Overlap helped on the 120-document replay and introduced extra irrelevant passages. |
| **Exact CLI flags** | Grouping authored flags with their descriptions restored exact hits. Definition-first opening resolved the three earlier-mention misses in the prototype. It uses test-only metadata and stays offline pending an import and upgrade design. |

[Methods, counts, and verification](search-exploration-evidence.md) ·
[Current draft UI and historical trials](search-exploration.md) ·
[Reader walkthroughs](passage-map-pilot-results.md)

## What Is Left

- **Reader verification when the pilot resumes.** Use a fresh, familiar
  topic. Start List and Map from the same passage with equal inspection
  budgets. Record whether readers find a complementary source, recognize
  a hypothetical example, and return to the original passage. The pilot
  stays paused. [Reader plan](passage-map-reader-evaluation.md)
- **Optional release follow-up for exact flags.** If definition-first
  opening becomes a product priority, test production provenance and
  import and reindex behavior for existing manuals. Keep count and
  ordinary-quote controls. The prototype establishes the benefit on a
  fixed, already-grouped index.
- **Separate review gates.** Physical mobile and installed release
  coverage remain open. The historical 104-document archive was
  unavailable. The native knowledge-graph proposal remains at the
  Stage 8 review gate.
