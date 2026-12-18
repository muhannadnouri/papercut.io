# Reader-led Passage Map evaluation

**Question.** After finding a passage worth reading, can a reader find a different source that adds something useful? A 25–35 minute session covers first-use discovery, three short comparisons, and a no-answer check. A separate real-library task tests value on material the reader already uses.

For the first pass, read the **Tasks** and **Scorecard** sections only. The moderator notes contain expected sources and will spoil the tasks. If you're testing on your own, describe your choices as you make them and save your notes before checking those sources.

## Setup for the moderator or solo run

- Use the PR #120 draft build at `0631b323` and an isolated Papercut profile. Use the cached multilingual E5 Small INT8 model and let the conceptual index finish building. The [Linux smoke and setup notes](search-exploration-research.md#packaged-linux-walkthrough) record the verified build. The companion evaluation ZIP contains a `Library` folder and a `sources.tsv` provenance list. Extract it and import **Library** through **Import → Folder**. The folders contain 20 PostgreSQL documents, 15 NOAA documents, and 15 clearly marked authored diagnostics. The kit was verified in the packaged Linux app with all 50 documents and 1,119 passages indexed. To scope a task, open **Search in**, expand **Library**, then select the checkbox next to the named folder in **Include** mode. The installed import assigns its own document IDs, so confirm starting titles and excerpts on the device and record any rank changes.
- Use the same build, model, completed index, and query and scope for both views of a comparison. Wait until the returned passages settle before starting. In List, let the reader inspect the indicated starting card, then choose where to go. In Passage Map, place that same winning excerpt at the center with the picker. A missing or isolated starting center is an outcome. Keep the starting source fixed and record what blocks the map attempt.
- Begin with the unprompted task before demonstrating controls. For the comparison tasks, alternate which view goes first. One reader uses Map → List for task 2, List → Map for task 3, and Map → List for task 4. Reverse that order for the next reader. Ask each reader to choose their own next passage and whether to recenter, go back, scroll, or stop. Keep any assist out of the unprompted attempt and record it when given.
- Use up to three unfamiliar passage inspections or two minutes per view. Scanning titles is free in both views. Count a new passage when the reader reads enough of its excerpt or original to judge its evidence. An excerpt and the same reader target count once. Time begins when the starting excerpt has been read. If people think aloud, treat time as descriptive. Repeating the same query can expose the answer in the first condition. Record that carryover, and use first-attempt results for claims about independent discovery. [NN/G task scenarios](https://www.nngroup.com/articles/task-scenarios-usability-testing/) · [NN/G qualitative and quantitative tasks](https://www.nngroup.com/articles/test-tasks-quant-qualitative/) · [NN/G thinking aloud](https://www.nngroup.com/articles/thinking-aloud-the-1-usability-tool/)

## Tasks

| Task | Read this prompt |
| --- | --- |
| 1. Continue reading, with no hints | You have just read an archival note about who started a small research lab. You want to add the city it actually operates from to your notes. Find another document that establishes the city, then come back so you can keep reading from where you left off. |
| 2. Find a mechanism in a second source | You're reviewing an explanation of why a PostgreSQL query may visit the table even when it can get the values from an index. Find another source that explains what allows PostgreSQL to skip checking the table directly. Record the passage you would cite. |
| 3. Find a different explanation | A colleague is writing about reef bleaching. You have an explanation of bleaching itself. Find a separate source that explains how another stressor can limit coral growth or damage the reef. Explain what the second source adds. |
| 4. Follow evidence across languages | لديك فقرة تشرح كيف يساعد ترتيب مفاتيح فهرس B-tree على تجنّب الفرز. ابحث في مستند آخر عن فقرة تشرح كيف يساعد ذلك الترتيب على تحديد نطاق البحث. يمكن أن يكون المصدر باللغة الإنجليزية أو الإسبانية. |
| 5. Recognize a weak result set | You need a citable source for who wrote the Sherlock Holmes stories. Look for one in this library and decide whether you have enough evidence to cite anything. |
| Optional. Real reading | Pick two or more local books, essays, or technical documents you would genuinely use together. Start from an excerpt that makes a clear claim. Look for another author who adds a mechanism, an exception, a counterargument, or independent evidence. Save both exact excerpts with their authors and explain what changed in your notes. |

For task 4, use this English prompt if the reader prefers it. “You have a passage explaining how ordered B-tree keys avoid a sort. Find another document that explains how that order limits the range scanned. The source may be in English or Spanish.” Record which languages the reader can judge. Use the optional task to cover public-domain literature or the reader’s own library. Keep private documents, notes, and search history on the reader’s device.

## Scorecard

Copy one row for each attempt. Use titles or pseudonyms when sharing notes from a private library.

| Task / view / order | Start title, section, rank | First action and why | New passages inspected, in order | Best source and what it added | Outcome / time / help |
| --- | --- | --- | --- | --- | --- |
| | | | | | |

- **Success** means the reader identifies exact evidence in a different document that materially adds to the starting passage. An equivalent translation, general background, or an unsupported claim does not count. Log these separately from off-topic material. For task 5, declining to cite an irrelevant passage is the expected outcome. Keep it separate from discovery successes.
- Record any unexpected loss of place after opening a source and returning. Watch for clicks that only change selection, unnecessary recentering, choices made only because of rank, uncertainty over what a line means, and cases where the next action is below the fold or the expected link is absent.
- Record whether the reader independently tries to continue from the starting card or from the full reader. After task 1, ask “Where did you expect to start looking?” followed by “What did you think would happen when you chose that passage?” Save their wording before discussing alternatives.
- At the end, ask which view they would use to find another source and for which kind of reading. Collect one concrete example. For the optional task, judge the exact excerpts before comparing which view found them. Avoid using preference alone as a success measure.

<details>
<summary>Moderator notes and evidence key</summary>

| Task | Query and scope | Starting passage | What counts |
| --- | --- | --- | --- |
| 1 | All documents. `Who founded Harbor Research Lab and in which city is the laboratory based?` | **Harbor Research Lab**, the fictional founding note. Open it in the reader before giving the prompt. Leave the reader to choose how to proceed. | **Harbor Research Lab location** states the city. The relocation document is conditional, and the archives note disputes a different claim. Record first action and recovery before exposing specific controls. |
| 2 | PostgreSQL folder. `Why do PostgreSQL table scans sometimes visit heap pages even with an index?` | **Index-Only Scans and Covering Indexes**, the excerpt about checking visibility despite having values in the index. | **Visibility Map** explains how an all-visible page lets an index-only scan use the index tuple. Another excerpt that establishes the same mechanism with distinct evidence can count. |
| 3 | NOAA folder. `What stresses coral reefs and leads to bleaching or makes it harder for corals to grow?` | **What is coral bleaching?**, the excerpt on the coral–algae relationship and bleaching under stress. | A distinct mechanism, such as reduced calcification from changes in seawater chemistry or growth impeded by land-based pollution. Mere repetition of bleaching under stress does not count. The fixed replay opened on an isolated center. Record that outcome before allowing recovery to another center. |
| 4 | All documents. `كيف تستخدم فهارس B-tree ترتيب المفاتيح للتصفية أو لتجنب الفرز؟` | **الفهرسة المرتبة**, the Arabic excerpt on ordered keys and avoiding a separate sort. | **Index ordering** gives lower and upper bounds and leaf traversal. **Multicolumn Indexes** gives conditions that restrict the scanned portion. A relevant Spanish passage can also count if it states a new constraint. **Recorrido de hojas** repeats the English leaf-walk explanation, so count that pair once if the reader sees both. |
| 5 | All documents. `Who wrote the adventures of Sherlock Holmes?` | No relevant starting source in this collection. Begin in List and permit switching views. | Recognition that the available passages fail to provide evidence. Record any apparently relevant title or graph link that prompted a wrong turn. |

</details>

## Next paired session

Use the current branch build and record its package revision. The earlier
draft and library setup above are the historical baseline. In the current
interface, use the chevron beside **Conceptual** to choose the presentation.
Use **Open Passage** to verify an excerpt in the reader. A Map center with
no neighbors is a recorded outcome. Score that fixed start before allowing
the **Back to List** recovery action.

The cleaned Git session established that one reader could open a result
and return to their starting passage. Its top excerpt missed the reader's
question. Keep that result separate from the paired discovery score. For
the next reader, begin with the familiar PostgreSQL task or a fresh
technical task with a verified second source. Keep the chosen starting
excerpt and query fixed across conditions. Give the participant only the
task prompt and the inspection budget. Show the moderator key after the
attempts. The [method-hidden passage review](search-exploration-evidence.md#research-intent-and-passage-evidence)
is a separate exercise for an independent evidence reviewer.

## Decision after the sessions

The [packaged pilot walkthrough](passage-map-pilot-results.md) records the routes and the parts that still need human observation.

The smallest useful first run is one guided session or a solo walkthrough. It can identify difficulties worth fixing. Before drawing a product conclusion, repeat with readers unfamiliar with the draft and at least one new reading task per reader. Look for repeatable discovery of complementary evidence, ideally on different topics or in different libraries.

If readers get that value and repeatedly look for a way to start from a particular result, prototype a single **Related passages** action using the existing map. If the map helps but readers instead ask for clearer choices among neighbors, use that observation to choose a smaller interface fix. If useful discovery remains exceptional and List keeps taking less effort, keep the draft experimental or retire it. Bring the scorecards and examples to the PR review before making that decision. See the [heuristic review and expert walkthrough](passage-map-ux-review.md).
