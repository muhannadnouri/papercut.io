# Passage Map pilot walkthrough

**Result.** The packaged walkthrough found the requested evidence in all three List comparisons and in one of the three Map comparisons from the same starting passage. The Map provided a direct route for PostgreSQL, a valid but isolated coral center, and an off-topic first hop for the Arabic B-tree query. These observations give the reader sessions concrete cases to investigate.

I ran the [prepared pilot](passage-map-reader-evaluation.md) in the packaged Linux app at draft head `0631b323`. The disposable profile reused the verified 50-document, 1,119-passage index and cached E5 Small INT8 model. I used the actual search controls, picker, result cards, and reader. I knew the interface, tasks, and answer key from preparing the pilot. I counted passages where I read enough to judge the evidence and used the prepared view order. Automation and prior exposure make timing and first-use behavior unsuitable for interpretation.

## Task 1 · Continue from the reader

The starting passage was the fictional **Harbor Research Lab** founding note. I checked the reader controls for a way to continue from the passage, then chose **Back**. The original Conceptual List and query were still there. I chose **Harbor Research Lab location** by title and opened its cited passage. It confirmed Cedar Falls. I read one new passage and did not need the conditional relocation or disputed founding documents.

From the second document I used **Back** and reopened the original founding card. Its highlighted passage and viewport matched the initial screenshot. The sampled document is short. The walkthrough establishes that the route works and takes two returns through search. It leaves open whether a new reader would look for **Back**, expect related material in the reader, or hesitate once in search.

## Unaided Task 1 attempt · Stopped

The reader started in the packaged Linux app with a fresh fictional accession note open and no submitted search. The isolated profile contained the earlier test library plus five new documents for the task. The prompt asked the reader to find another document establishing where the organization currently operates and return to the starting note.

The reader shared a screenshot of the query `awaits approval` in Conceptual Passage Map. The selected result was `pg_dump`, whose excerpt concerned a database option. The reader then chose to stop and said the uploaded documents felt random and unfamiliar. The first action, any evidence the reader relied on, and the return to the starting note were unreported. The screenshot captures one off-topic result state. It cannot establish the route the reader took or the reason that result appeared.

For the next attempt, have the reader choose a familiar set of related documents, a passage they were already reading, and a follow-up question they actually want to answer. Start in the reader with no query submitted. Ask for a different supporting source, then ask the reader to return to their starting passage. Collect their first action before discussing the interface. The [real-reading task in the pilot packet](passage-map-reader-evaluation.md#tasks) provides the basis for this setup.

## Same-start comparisons

| Task and view order | List | Passage Map |
| --- | --- | --- |
| 2. PostgreSQL index-only scans · Map → List | **Success, 1 inspection.** The title **Visibility Map** in the first result batch gave a direct cue. The source explains how the all-visible bit lets an index-only scan avoid checking the heap tuple. | **Success, 1 inspection.** I picked **Visibility Map** directly from rank 1 → 6. Both arms opened the identical original reader target. I had to scroll past the collapsed 20-document scope summary to reach the graph. |
| 3. Coral reef stress · List → Map | **Success, 1 inspection.** I picked **How does land-based pollution threaten coral reefs?** because the title indicated a different stressor. The source describes ways runoff and land-based pollution impede coral growth and reproduction. | **No connected route from the common start, 0 new inspections.** **What is coral bleaching?** at rank 1 was an eligible center with no neighbors. In a recovery check, I chose rank 2 in the picker, then inspected rank 6, **What is Ocean Acidification?** The excerpt adds a mechanism through carbonate availability. That path required changing the common starting passage. |
| 4. Arabic B-tree query · Map → List | **Success, 1 inspection.** I chose the English **Index ordering** card by title. Its excerpt explains how a scan starts at a lower bound and follows leaf pages to the upper bound. | **No useful evidence, 1 off-topic inspection.** The Arabic start at rank 1 linked only to rank 18, **تقسيم العمل**. I checked the passage and recentered. Its remaining branch continued into social isolation and division of labour. I stopped there. |

The two Map misses differ. The coral case offers a recovery route through the picker, with an extra decision about which center to try. The B-tree case offers an actual link whose content drifts from the purpose of the query. The PostgreSQL task shows a title-driven benefit the earlier scripted order obscured. **Visibility Map** was also available by title in List, so this path demonstrates two ways to reach the same evidence.

## Task 5 · Recognize a weak result set

For the Sherlock Holmes authorship query, I inspected `pg_dump` and **Logical Replication** in List. The map centered on `pg_dump` and offered several links. I inspected **Explicit Locking**, the first linked result, and found database lock information. I declined to cite anything. The corpus and expected outcome were already familiar to me. The important behavior for the human session is whether a reader can recognize insufficient evidence even when the map provides a path.

## What still needs a human reader

1. **Unaided continuation.** Give a reader unfamiliar with the draft the Task 1 prompt from inside the founding passage. Record their first action and where they expect the feature to be before naming it. The walkthrough followed a known route and cannot measure whether anyone discovers it naturally.
2. **Independent evidence choice and effort.** Run Tasks 2–4 with reader-selected moves and first-view order counterbalanced across people. Use first attempts for comparisons affected by carryover. Capture task completion, time, inspections, off-topic turns, how people recover from an isolated center, and whether they notice what changed after selecting a node. On a narrow screen, check whether the selected excerpt and route back are easy to find.
3. **Language and reading value.** Ask a reader who can judge the relevant languages to distinguish a translated repeat from genuinely new evidence. Include a fresh task from the reader's real library where a different author contributes a mechanism, exception, or counterargument. Keep the material and notes local. This is the test of whether the workflow helps with actual reading.
4. **Trust in a weak result set.** Observe whether a fresh reader recognizes the lack of support without relying on fixture knowledge or treating a related-looking line as confirmation.

Repeat Task 1 with a familiar collection before running the paired tasks. Repeat on fresh topics before choosing a product direction. If readers repeatedly discover complementary evidence and look for a way to start from a result or passage, use their actions to choose the smallest entry point. Keep Stage 8 at the review gate. See the [usability review](passage-map-ux-review.md) for the issues to watch during the session.
