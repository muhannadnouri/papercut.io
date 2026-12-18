# Passage map experiment

**Status.** Unreleased in draft PR #120. Ranked Results remains the default.
The draft retired automatic topic grouping, its diagnostics, and the Kodama
dev dependency after testing the passage-based alternative. The earlier
experiment is available in the draft's Git history.

The [branch synthesis](search-exploration-synthesis.md) connects the trials,
reader observations, and recommended review order.

## What readers can do

Submit a conceptual query, then use the chevron beside **Conceptual**
to switch from **List** to **Passage Map** when it is available.
The map starts from rank 1 when it is eligible, otherwise from the first
ranked passage with links. It shows up to five similar passages from that
response. Select a node to update the passage preview. **Open Passage**
opens the cited excerpt in the reader, and **Nearby Text** reveals the
surrounding passages. **Center Map Here** changes the center to the
selected neighbor. The trail returns to an earlier center, and the
picker starts a new trail
from any map-eligible result. Switching between List and Passage map
preserves the trail for the same response. When the reader returns to
that response with **Back**, the active view, map center, selected passage,
and trail are restored. A new search or changed document scope starts
in List. Opening the replacement map applies the same starting rule with
an empty trail.

Graph nodes show original result ranks and document titles. Links represent
similarity between passages. Edge length carries no numeric meaning. A passage
can be near another passage while being far from the question. A narrow view
keeps the numbered map above a list of full passage titles. **Jump to
Preview** moves to the preview below the list. Wide layouts keep the
graph controls and passage preview side by side. When the center has no
related passages, a short notice and **Back to List** sit beside the
picker. The preview remains available, and Back to List keeps the same
ranked response and focuses its first result. After a reader has used
the map, a ready result set without a map shows an explanation near the list.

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

## Installed Linux walkthrough

The Linux x86-64 CI build passed for `a946459`. Artifact download was
unavailable in the test environment, so the same commit was rebuilt as an
optimized Debian package with `npm run desktop -- --bundles deb`. The
packaged app ran on Debian 13 with WebKitGTK from a user-local `dpkg-deb -x`
installation and an isolated profile. The desktop import added 104 public
HTML documents with zero failures. The corpus combined the 103 documents
from the recenter comparison with Mayo Clinic's Arabic handwashing page.
The cached multilingual E5 Small INT8 model indexed all 104 documents and
4,152 passages. All four test queries returned 50 documents and displayed
the search-limit label. The ignored native `evaluate_passage_map` test also
passed with the same corpus and queries.

The installed app opened the original text from List and from the map.
The map's **Matched Passage** and **Nearby Text** links highlighted their
respective sentences in the reader. The view control and map nodes accepted
keyboard selection and showed focus. Editing the query without submitting
kept the original query in **Results for**. A one-document scope returned
one result, explained that the map needs at least three, and hid the map.
Clearing the scope restored the 50-result List and the map option.
Switching from the map to List and back preserved the recenter trail. Reader
**Back** restored the submitted query and List on the tested commit.
Reopening Passage map started at rank 1. A repeat installed smoke test
passed on `98b6794` using a locally rebuilt Debian package and the same
isolated profile and index. Reader **Back** restored Passage map, the
rank 1 → rank 3 trail, and the selected NHS source at rank 15. The reader
highlighted the matched sentence. Submitting the browser-cache query
opened List, and its map opened at rank 1. After recentering on rank 2,
excluding the first document returned to List again. The scoped map
opened on the new rank 1 with an empty trail.

Both views shared the same submission, scope, and rank-1 starting passage.
The walkthrough alternated which view came first. It inspected up to five
additional passages in List rank order or initial map neighbor order, from
top to bottom and left to right within a row. A useful second source was a
different document with evidence for the specific task. Translations that
repeated the starting passage did not count. A wrong turn was an inspected
passage that did not help, including duplicate evidence. The rank used for
the video-editing control was a common starting point and did not answer
the task either.

| Submitted query | Useful evidence sought | List (inspections / wrong turns) | Passage map (inspections / wrong turns) |
| --- | --- | --- | --- |
| <bdi>Hand hygiene متى يكون غسل اليدين أهم أثناء تحضير الطعام؟</bdi> | When to wash hands during food preparation | **1 / 0**. Rank 2 gave before-and-after timing and a 20-second recommendation. | **3 / 2**. Ranks 4 and 5 offered general diarrhoea prevention and an equivalent translation before reaching rank 2. |
| <bdi>When do browsers reuse cached responses وكيف تؤثر مدة الصلاحية؟</bdi> | A concrete freshness or reuse rule | **1 / 0**. Rank 2 explained stale-while-revalidate. | **2 / 1**. Rank 8 discussed HTTP caching in general before reaching rank 2. |
| <bdi>كيف أميز بين أطوار القمر والخسوف الناتج عن ظل الأرض؟</bdi> | Distinguish lunar phases from the effect of Earth's shadow | **1 / 0**. Rank 2 explained the cycle of lunar phases. | **3 / 2**. Ranks 3 and 4 discussed solar eclipses and tides before reaching rank 2. |
| How do I make a solar eclipse transition in a video editor? | Actual video-editing instructions | **5 / 5**, no useful passage. The cards included eclipse information and a video playback placeholder. | **5 / 5**, no useful passage. The links also led to heat exhaustion, hypertension, and earthquakes. |

List reached the same useful second passage with fewer inspections on all
three answerable tasks. It took three inspections in total, against eight
for the map, with zero versus five wrong turns. Those passages came from
different documents and shared the same publisher as their respective
starting passages. This single scripted order measures inspection effort.
A reader could choose a different node based on its title or rank. The
walkthrough had prior access to the native results and did not measure
human reading or decision time.

Recentering gave the map a separate, useful path in the handwashing query.
Rank 1 (Mayo Clinic) led to rank 3 (CDC), whose passage adds *during* food
preparation. **Explore from here** surfaced rank 15 (NHS), which explains
food contamination by an unwashed handler. Rank 15 was absent from the
initial map and beyond the five-inspection List budget. It was available
in the full List. On the control, both views inherited a weak retrieval
set, and similarity links could take readers further from the question.

Keep List as the default and Passage map in the draft. For the next
reader comparison, test discovery after the reader already has a good
source. Let readers choose their own path, record elapsed time and wrong
turns, and see whether they can continue after reading a passage. The
installed narrow layout, RTL interface, screen reader, exact-phrase
behavior, and keyboard focus after clearing scope still need separate
checks.

## Query-aware link replay

The native `evaluate_passage_map` test indexed the same 104 public HTML
documents with multilingual E5 Small INT8 and ran these nine new submissions.
Each returned 50 documents. The three controls ask for procedures absent
from this fixture library. All comparisons use the exact returned winning
passages and start at the same rank-1 anchor. The evaluator was run with a
cached verified model and completed in 88.89 seconds, including indexing.

| Case | Submitted query |
| --- | --- |
| Index range | When can PostgreSQL use a B-tree index for a range comparison? |
| Floodwater | Why is boiling water after a flood helpful even if the water looks clear? |
| Heat emergency | <bdi>ما العلامات التي تشير إلى أن الإجهاد الحراري أصبح حالة طارئة تحتاج إلى علاج فوري؟</bdi> |
| Seismic waves | <bdi>كيف تساعد الموجات الزلزالية العلماء على معرفة البنية الداخلية للأرض؟</bdi> |
| DNS expiry | <bdi>Why does DNS use caches وكيف يمنع TTL استخدام سجل قديم؟</bdi> |
| Spring tides | <bdi>Why do the highest tides happen when the Sun and Moon line up وكيف تختلف عن المد الضعيف؟</bdi> |
| Repair control | How do I replace the clutch cable on a motorcycle after riding in floodwater? |
| Music control | <bdi>كيف أعزف إيقاع المد والجزر على آلة العود؟</bdi> |
| Shader control | <bdi>How do I build an eclipse effect in a game shader وكيف أضبط الإضاءة؟</bdi> |

The query-aware comparison kept the links in each current map row and
sorted them by ascending `0.30 * neighbor_position / max(1, row_size - 1)
+ 0.70 * result_rank / (result_count - 1)` using zero-based ranks and
stable ties. This gives the original query rank more weight and preserves
which passages are reachable. The comparison isolates ordering from
changes to the edge filter, passage retrieval, and rendering. In a
single-reviewer review of the top three links, a passage counted as useful
only if its matched text provided concrete evidence for the specific task.
Generic background, navigation fragments, and links that shared only the
subject did not count. These are scripted inspections and relevance
judgments on a small fixture, with no measured reader timing.

Neither ordering surfaced concrete evidence in the first three links for
any of the six target tasks. Across these tasks, both orders placed 15
non-answering links in the inspected positions. Each also placed six
non-answering links across the controls. E5 changed the order in three of
nine rows, including two changes within the inspected positions. For DNS,
it moved a Spanish HTTP cache passage into the first three, ahead of an
unrelated SQL passage. HTTP revalidation still did not address DNS TTL.
For heat emergencies, the map linked heat-related eye injury during an
eclipse. The NHS emergency warning sign at rank 23 was outside that row.
For the floodwater task, CDC's document explained disinfection elsewhere,
while its returned passage was about improving the taste of boiled water.
These cases expose two limits separately: a useful winning passage can
miss the neighborhood, and a useful document can contribute the wrong
winning passage. Replaying the earlier handwashing example as a positive
check preserved the rank 1 → 3 → 15 route. Rank 15 stayed fifth among the
CDC passage's links, so query rank did not make that route easier to find.

### Offline model comparison

Wrong turns persisted, so the replay also scored the public passages
locally with JevEmbed Qwen3 Embedding 0.6B and the cached INT8 AVX2
export of the multilingual mMARCO MiniLM cross-encoder. Both saw the
original query and each candidate's title, authored section heading, and
winning passage. They used the same 49 alternatives, excluding the rank-1
anchor. The first comparison restricted each model's ordering to the
exact current links.
A second comparison let each model rank all 49 alternatives to test
whether stronger passages were available outside the edge filter. The
second comparison measures a relevance shortlist and can admit passages
without a demonstrated connection to the chosen center.

JevEmbed used its reference Python implementation at `4d052a5` and the
HIT-TMG checkpoint at `e4a71aa`. The Choice instruction asked for
evidence answering the specific question and gave preference to
substantive evidence over topic overlap or headings. Ranking used the
traced cosine affinities.
[JevEmbed toolkit](https://github.com/HITsz-TMG/JevEmbed) ·
[JevEmbed checkpoint](https://huggingface.co/HIT-TMG/JevEmbed-Qwen3-Embedding-0.6B)

The mMARCO MiniLM checkpoint at `1427fd6` used raw logits with a 512-token
cap and ONNX Runtime CPU execution. Its training data includes Arabic.
Model files were cached before inference and evaluation ran locally. The
study used raw scores for ordering with no abstention threshold.
[mMARCO MiniLM checkpoint](https://huggingface.co/cross-encoder/mmarco-mMiniLMv2-L12-H384-v1)

| Ordering and pool | Target tasks with useful evidence in the first three | Non-answering links shown in the first three across controls |
| --- | ---: | ---: |
| Current map links | 0 of 6 | 6 |
| Query-aware E5, same links | 0 of 6 | 6 |
| MiniLM, same links | 0 of 6 | 6 |
| JevEmbed, same links | 0 of 6 | 6 |
| MiniLM, all returned alternatives | 3 of 6 | 9 |
| JevEmbed, all returned alternatives | 1 of 6 | 9 |

Each model scored all 441 query and passage pairs on the same x86-64 host.
MiniLM took 23.75 seconds including setup with three CPU threads. JevEmbed
took 249.12 seconds including setup with four CPU threads and PyTorch CPU
BF16 autocast. These wall times describe the offline replay and include
tokenization. App latency and smaller candidate budgets remain unmeasured.

MiniLM moved three useful passages into the first three when it could
score all returned alternatives. In the Arabic heat query, the NHS
warning sign at rank 23 moved to second. In the Arabic seismology query,
rank 29 moved to second with an explanation of how changes in wave
velocity reveal the boundary between crust and mantle. In the mixed
spring-tide query, the Spanish passage at rank 42 moved to first and
described the alignment during full and new moons. MiniLM still
returned three non-answering passages per control in the expanded
shortlist. The highest-scored shader-control passage even outranked
the useful seismology passage by raw logit across queries. A global
cutoff chosen from this sample would trade away useful passages.

JevEmbed also surfaced the Moho explanation, moving rank 29 to first for
the Arabic seismology query. It left the NHS heat warning at fifth and
the Spanish spring-tide explanation at fourth in the expanded shortlist.
Its top floodwater match discussed fault rupture. The evidence supports
MiniLM as a development comparator on this sample. Reordering the current
links with either model still left all six target tasks without a useful
passage in the first three positions.

The next offline experiment should widen the map's candidate pool while
checking that each proposed link has evidence for the original query and
connects to the selected center. Evaluate an option to show fewer links
when evidence is weak, using additional held-out controls. Separately
test whether a different passage from an already retrieved document can
recover cases like the CDC floodwater result. This update records the
evaluation in the draft. The production map continues to use the current
link rule and local E5 runtime.

## Wider pool with two relevance checks

The native replay used the same 104 public documents and cached E5 Small
INT8 model. All 17 submissions returned 50 documents. Seven repeated the
earlier queries, including the handwashing path, three known evidence
cases, and three weak controls. Their complete ranked responses matched
the earlier runs. The other ten queries were new to this experiment.

| Case | Fresh submission |
| --- | --- |
| Compression | How does lossless compression reconstruct the exact original data? |
| TCP | What happens to lost data in TCP and how does the receiver put bytes in the right order? |
| Drinking water | <bdi>كيف تنتقل أمراض الإسهال عن طريق مياه الشرب الملوثة؟</bdi> |
| Tsunami | <bdi>كيف يتسبب تحرّك قاع البحر أثناء الزلزال في حدوث تسونامي؟</bdi> |
| Cache validation | <bdi>How does an ETag help a browser revalidate its cache ومتى يعيد الخادم استجابة 304؟</bdi> |
| Dietary sodium | <bdi>Which everyday foods contribute the most sodium وكيف يمكن مقارنة الملح بين المنتجات؟</bdi> |
| Music control | How do I write a guitar solo that sounds like ocean tides? |
| Dive watch control | <bdi>كيف أضبط منبّه ساعة الغوص الرقمية لكي يرن وقت المد؟</bdi> |
| Quilt control | <bdi>How do I sew a moon-phase quilt وكيف أختار نوع القماش؟</bdi> |
| Camera control | What settings should I use on a camera to film a lunar eclipse in slow motion? |

Every result was eligible as a map candidate. The replay read the exact
stored vectors for each winning document ID and source span in the
temporary native evaluator database. It reproduced every current map row
before scoring the variants. The wider pool raised the passage-distance
limit from 0.8 to 1.0 times the smaller of the two passages' median
distances. It kept bibliography and exact-duplicate exclusions and
selected at most five links in ascending distance order.

The query check used the cached mMARCO MiniLM INT8 reranker from the
previous comparison. It scored the submitted query against each result's
title, heading, and winning text once. A candidate needed a raw logit of
at least −3.0. The symmetric rule required this of both ends. The
directional rule checked only the destination. The cutoff came from the
earlier cohort and was fixed before reviewing the fresh outputs. It is a
provisional development setting. The native run took 97.82 seconds
including indexing, and local reranking of all 850 passages took 36.78
seconds on three CPU threads. These times measure offline workloads.

The evidence counts below inspect all links from rank 1 on the six fresh
target tasks. A link counted when the matched passage added a concrete
answer or detail. Translations that repeated the center and passages
that merely shared its subject did not count. Control counts sum directed
links at fixed centers (rank 1 and 3 per control) and at all 50 possible
centers across the four fresh controls. A single reviewer judged the
passages with the query and starting passage visible.

| Rule | Useful links / shown on target tasks | Tasks with a useful link | Control links at fixed centers | Control links across all centers |
| --- | ---: | ---: | ---: | ---: |
| Current | 5 / 22 | 4 / 6 | 28 | 539 |
| Widen only | 6 / 30 | 4 / 6 | 35 | 863 |
| Current distance + query check at both ends | 4 / 12 | 3 / 6 | 0 | 2 |
| Widen + query check at both ends | 6 / 17 | 4 / 6 | 0 | 4 |
| Widen + destination query check | 6 / 17 | 4 / 6 | 3 | 46 |

- **Widening and checking both ends** kept the lossless compression,
  drinking-water, and ETag evidence. It added the Spanish TCP passage at
  rank 11 explaining byte sequence numbers and the Spanish food-safety
  passage at rank 19 explaining waterborne cholera. It lost the short
  Arabic fast-food passage on the sodium query. The sole remaining
  rank-1 sodium link repeated the center in English.
- **The destination-only check** kept the same six useful links at rank 1.
  From rank 3 on sodium, it added an NHS passage quantifying the share of
  dietary salt from everyday packaged foods. The symmetric rule closed
  that row because the center's logit was −3.38. From rank 1 on the
  earlier Arabic heat query, destination-only also surfaced the NHS rank
  23 urgent warning sign. The rank-1 center failed the query check.
- **Distance still excluded some good evidence.** Both widened checks
  recovered the Arabic seismology query's rank-29 explanation of how wave
  speeds reveal the crust–mantle boundary. The useful spring-tide passage
  at rank 42 and the heat query's rank 2 → 23 link passed query relevance
  but exceeded the widened distance bound. Conversely, the earlier
  handwashing link from rank 3 to 15 passed the distance check and failed
  query relevance at the NHS destination. Its food-handling evidence
  answers a related risk question without repeating the query's wording.
- **Controls got quieter, with residual failures.** The two-end check
  cleared the sampled control centers. Across every possible center it
  still allowed four directed links on the camera control, including a
  seismology navigation fragment linked to heat-health and telescope
  passages. The directional check left more false links around weak
  centers. For example, it linked the camera-settings query to an Arabic
  passage explaining solar-eclipse geometry.

The two-end check is a useful precision comparator. The destination-only
variant is a useful recovery comparator when the starting passage is
weak. The next replay should test whether screening boilerplate and
scoring a passage's contribution in light of its center can preserve
complementary evidence such as the NHS handwashing passage while
reducing the remaining control links. This comparison did not change the
production map, retrieval pool, or ranked List.

## Does a link add useful evidence?

This offline replay compared the widened two-end MiniLM check with a
passage-pair judgment. The native evaluator indexed the same 104 public
documents with multilingual E5 Small INT8. Each new query returned 50
documents. The rank-1 passage was the fixed center for the six fresh
tasks. For the three fresh controls, the replay used centers at ranks 1
and 3. Earlier handwashing, heat, seismology, spring-tide, and camera cases
were separate regression probes.

| Case | Fresh submission |
| --- | --- |
| Transactions | What does a database transaction guarantee when several updates must succeed together? |
| Tidal locking | What causes tidal locking and why do we usually see one side of the Moon? |
| Blood pressure | <bdi>كيف يزيد ارتفاع ضغط الدم احتمال الإصابة بالسكتة الدماغية؟</bdi> |
| Tsunami waves | <bdi>كيف أميّز بين أمواج التسونامي وأمواج البحر التي تولّدها الرياح؟</bdi> |
| DNS delegation | <bdi>How does a DNS lookup find the right name server وكيف يُفوَّض النطاق الفرعي؟</bdi> |
| Solar eclipse | <bdi>What causes a total solar eclipse ولماذا لا يحدث كسوف عند كل محاق؟</bdi> |
| Backup control | How do I restore a PostgreSQL backup from an encrypted USB flash drive on Windows? |
| Telescope cover control | <bdi>كيف أخيط غطاءً قماشياً مقاوماً للمطر لمنظار فلكي؟</bdi> |
| Song control | <bdi>How do I write a browser-cache song for a school concert وكيف أوزع الأصوات؟</bdi> |

Both arms used the 1.0 relative passage-distance limit and the same
bibliography and exact-duplicate exclusions. The baseline required a
MiniLM logit of at least −3.0 at both ends. For each selected center, the
contribution arm considered the six closest eligible passages plus the
five closest eligible destinations that cleared the MiniLM cutoff, with
overlap removed. This includes every two-end baseline link. Both arms
showed up to five accepted destinations, ordered by E5 passage distance.
The native replay reconstructed and checked the current map rows from the
stored vectors and source spans before applying either rule.

The contribution arm used cached Qwen2.5-1.5B-Instruct Q4_K_M with
llama.cpp `0d161f02` on a loopback-only server. The prompt included the
original question, the center's authored heading and matched text, and
the destination's heading and matched text. Three fixed examples covered
a useful follow-up, an equivalent translation, and topical overlap.
Greedy, grammar-constrained decoding returned `Y` or `N`. The model was
asked to accept a concrete new detail connected to the center and useful
for answering the question. This judgment took the place of the two-end
logit cutoff for that arm. Context previews and full source documents
were outside the decision input.

One reviewer marked a displayed link useful if its matched passage added
specific evidence for the task beyond the center. For example, the
Spanish tsunami passage adds vertical water displacement, while the
English translation repeats the center's explanation. The tidal-locking
links supplied spring-tide geometry or described lunar illumination
without explaining the synchronous spin and orbit. These counts describe
the sampled centers and the evidence shown. They do not estimate
whole-map precision or reader success.

| Rule | Useful links / shown on fresh tasks | Fresh tasks with a useful link | Off-task links at the six fresh control centers | Off-task links at the two earlier camera-control centers |
| --- | ---: | ---: | ---: | ---: |
| Two-end MiniLM | 4 / 12 | 2 / 6 | 0 | 3 |
| Pair contribution judge | 2 / 9 | 2 / 6 | 0 | 0 |

Both arms kept the Spanish tsunami passage at rank 3 and the Spanish
solar-eclipse passage at rank 12. The latter explains why totality needs
precise alignment and why the Moon can appear too small to cover the Sun.
The pair judge dropped two useful eclipse passages, including the
rank-3 explanation that orbital tilt usually makes the Moon's shadow
miss Earth at new moon. It kept a hypertension heading and admitted
near-equivalent Arabic and English passages about dietary sodium on a
stroke-mechanism query. The controls all concerned tasks absent from the
corpus. Two fresh control centers were bibliography entries, so the
shared filter removed their candidates before either model scored them.

| Earlier route or evidence | Result with the contribution judge |
| --- | --- |
| Handwashing, rank 1 → 3 → 15 | It restored the CDC first hop that the two-end check had hidden. At the CDC center it rejected the NHS follow-up at rank 15 even though that passage was scored. The useful rank-2 Mayo Clinic evidence survived, along with generic and translated detours at rank 1. |
| Heat emergency, rank 1 → 23 | The useful NHS warning was scored and rejected. The surviving WHO passage names heatstroke as an emergency without giving the warning sign sought by the query. |
| Seismology, rank 1 → 29 | The two-end check kept the explanation of how wave speed reveals the crust–mantle boundary. The pair judge rejected it. |
| Spring tides, rank 1 → 42 | Both arms excluded the Spanish spring-tide evidence at the shared distance check. The pair judge accepted a NOAA navigation heading at rank 3. |

The pair judge scored 110 candidate pairs across 19 centers in 122.75
seconds on four CPU threads with two local inference slots and prompt
caching. Native indexing and retrieval for the nine fresh queries took
90.01 seconds, and MiniLM scored their 450 results in 19.31 seconds on
three CPU threads. Model startup was outside the pair replay timer.
These measurements are from an offline evaluator. They give no
installed-app latency or mobile performance estimate.

Keep the two-end rule as the comparison baseline. The pair judge removed
three known false links but did not preserve the valuable deeper detours
or improve fresh-task evidence. A smaller next experiment would require
the judge to identify an exact new evidence sentence in the destination
and test that evidence on the same pairs. Keep that evaluation offline
until it can preserve useful cross-language links. The draft's production
map and ranked search stay on the existing E5 logic.

## Exact evidence quote replay

This replay reused the 110 directed passage pairs at the same 19 centers,
including the nine multilingual search and control queries and five
earlier probes in the contribution study. It used the saved native result
order, winning passages, candidate pools, and two-end and binary judge
decisions. The experiment introduced no new retrieval or score cutoff.

The same cached Qwen2.5 model got the submitted query, the center and
destination headings and matched text, and the destination's exact
sentence choices. `Intl.Segmenter` identified sentence boundaries with
the fixture's English, Arabic, or Spanish locale where available. Only
units ending in sentence punctuation were eligible. Surrounding
whitespace was trimmed, and terminal ellipses were excluded. This
punctuation check is a reproducible proxy for a complete authored
sentence. The model had to output `NONE` or one full eligible sentence as
a JSON string. The decoding grammar restricted the output to those
choices, and the evaluator verified the exact string against the winning
passage. The same order by E5 distance and cap of five displayed links
applied after judging. The reviewer assessed the selected sentence's
contribution to the question and center, including whether its meaning
was already present there.

Only 69 of the 110 pairs had an eligible sentence. The remaining 41
could return no link under this rule. Those included three important
retrieved lines. The CDC handwashing timing and the NHS food-handling
and heat-emergency passages are authored list items whose context comes
from their headings. A separate three-pair diagnostic offered each
entire original item as the only legal quote, with its heading still
available for interpretation. That result does not enter the strict
sentence comparison.

| Rule | Useful links / shown on fresh tasks | Tasks with a useful link | False links at six fresh control centers | False links at two earlier camera-control centers |
| --- | ---: | ---: | ---: | ---: |
| Two-end MiniLM | 4 / 12 | 2 / 6 | 0 | 3 |
| Binary contribution judge | 2 / 9 | 2 / 6 | 0 | 0 |
| Exact sentence judge | 2 / 26 | 2 / 6 | 9 | 5 |

The model returned 60 verified quotes and declined nine pairs. The
remaining 41 had no eligible sentence. The strict replay took 268.24
seconds with four CPU threads, two inference slots, and prompt caching,
excluding model startup and the separate list-item diagnostic. These are
offline replay measurements on the same shortlists.

For comparison, a punctuation-only post-filter on the already shown
two-end links would keep all four useful links on the fresh tasks and
remove two false leads. It would also remove one of the three earlier
camera-control links. This post-filter comparison used the prior displayed
links as-is and did not backfill positions.

On the fresh tasks, the strict judge surfaced the Spanish description
of vertical water displacement for the tsunami query. On the solar
eclipse query it quoted the timing of the Sun's return to an orbital
node. It chose an annual-frequency sentence from the English eclipse
result, omitting that passage's actual explanation about orbital tilt.
The useful Spanish alignment sentence was quoted as well, but later
in the distance order than the five displayed links. The database
transaction query acquired five detours, including a sentence about
version-control systems tracking changes to files. Each quote was exact.

| Earlier useful detour | What survived |
| --- | --- |
| Handwashing, ranks 1 → 3 → 15 | Neither hop had an eligible sentence. The separate list-item diagnostic recovered both exact quotes, first the CDC timing during food preparation and then the NHS connection to food handled with unwashed hands. |
| Heat emergency, ranks 1 → 23 | The NHS warning lacked final punctuation. The list-item diagnostic recovered the fast-breathing warning using the emergency heading for context. |
| Seismology, ranks 1 → 29 | The quoted sentence named the boundary between crust and mantle. The two-end link had exposed the next sentence explaining how a change in seismic-wave speeds identifies it. The exact quote lost that useful mechanism. |
| Spring tides, ranks 1 → 42 | The candidate was outside the shared E5 distance limit and outside this replay's inputs. |

The three list-item probes offered one exact option per pair plus the
ability to decline. They show that evidence format mattered on those
paths. The probes do not measure how a list-item rule would behave on
the full cohort or its controls.

### What the experiment supports

The passage-based map gives readers a way to follow evidence from a
specific source, and the installed Linux walkthrough verified that
Reader Back can resume the trail. The earlier matched walkthrough still
favored List for finding a useful second source quickly. It took three
inspections across the three answerable tasks, versus eight in the map.
The map's distinct opportunity is deeper discovery, illustrated by the
CDC-to-NHS handwashing path.

The link bottleneck varies by query. Some useful passages are already
among the returned documents and sit outside the neighborhood. In other
cases a useful document contributed the wrong winning excerpt, as with
the CDC floodwater result. Widening the pool with the two-end query
check was the strongest offline comparator for reducing false links on
weak controls, though it lost useful indirect evidence. The binary and
quote judges show why a model-generated decision or a verified source
string should be reviewed against the actual reading task.

## Source structure and alternate passages

The draft now filters passages marked as auxiliary by the existing index.
For structured HTML and EPUB, this covers standalone headings, marked
navigation, and other nonbody content. Authored list items remain eligible
with their original text and section headings, including items with no final
punctuation. Ranked List still shows the original results and their original
reader targets. An existing index supplies the markers where available.
When ingestion has flattened navigation into ordinary prose, the map cannot
reliably distinguish it using those markers. The public HTML evaluation
fixture, for example, flattens a NOAA navigation entry to a paragraph.

The offline replay used the 104-document public fixture, stored Small INT8
E5 vectors, and the same top 50 documents for each query. A temporary native
test exporter read the validated winners and alternate spans. It selected the
highest query-scoring, source-validated body passage with a different,
non-overlapping span per retrieved document when available. It kept centers,
document ranks, and distance medians anchored to the original winners. Each
row still admitted up to five destinations, with at most one per document.
The replay compared adding alternates under both the current E5 distance
rule and the earlier wider rule with the offline MiniLM query check on both
endpoints. The latter uses 100% of the smaller median distance and requires
a logit of at least −3 at each endpoint. No alternate passage or reranker
enters the app through this change.

Each of the 12 queries returned 50 documents, and each retrieved document
had an eligible alternate under these rules. The six fresh tasks below
were inspected at rank 1. A useful link had to provide a concrete part of
the answer in its passage. Counts are directed links, so links to the same
document from different centers are counted separately. The review was a
single-reader audit of the displayed evidence.

| Fresh query | E5 links, winners only → with alternates | Evidence found from rank 1 |
| --- | --- | --- |
| Why does Huffman coding assign shorter codes to more frequent symbols? | 1 → 1 | The wider two-end arm added Arabic compression context that mentions Huffman, without explaining length assignment. |
| Why do persistent HTTP connections improve page loading when the browser must fetch several resources? | 3 → 3 | The rank-1 passage explains connection reuse. The wider two-end arm added an Arabic HTTP introduction with no explanation of reuse. |
| ما الفرق بين تطهير مياه الشرب بالغلي أو بالكلور عند الطوارئ؟ | 5 → 5 | Alternate links described sanitation and safe water access. The boiling and chlorine distinction remained missing. |
| ما الفرق بين الموجات الزلزالية الأولية والثانوية وما الذي يمكن أن تعبره؟ | 2 → 2 | Rank 1 centered on tsunamis. Replacements still missed the difference between P and S waves. At other centers the two-end arm admitted lunar and gravity passages. |
| What can trigger heat exhaustion during exercise ومتى يجب التوقف عن المجهود؟ | 5 → 5 | Both E5 arms kept WHO advice to avoid strenuous activity in peak heat. The alternate swapped one cooling tip for another and admitted an unrelated salt-intake passage. |
| What is a DNS reverse lookup وكيف ترتبط سجلات PTR بعناوين الإنترنت؟ | 3 → 5 | Extra links led to replication and database indexes. The alternate Spanish DNS excerpt describes name resolution broadly. |

The three fresh controls asked for painting a surfboard with a tide chart,
building a database B-tree from Lego in Arabic, and baking and frosting a
lunar-eclipse cake in English and Arabic. None of the links inspected at
ranks 1 and 3 answered those tasks. E5 displayed 18 links at the six fixed
centers with winners only and 26 with alternates. Across all 150 control
centers, the raw link count rose from 370 to 466. The two-end arm displayed
zero links on all three controls in both variants. At rank 1 on the fresh
answerable tasks, the two-end arm displayed one link with winners only and
three with alternates. None of its newly displayed rank-1 links supplied a
concrete answer to the task.

Three earlier queries checked for regressions and excerpt choice. Their
full ranked result arrays, including text, scores, source positions, and
context, matched the prior exports:

- **Handwashing.** At rank 1 the alternate for the CDC document displaced
  “Before, during, and after preparing food” with “Before and after eating
  food.” The link from the original CDC passage at rank 3 to the NHS at
  rank 15 still existed. The alternate obscured the useful first step.
- **Floodwater.** A CDC alternate appeared at rank 2 under “Filter” with
  “Will not remove viruses.” That excerpt adds a limitation of filtration,
  but does not explain the benefit of boiling clear-looking floodwater.
- **Arabic heat emergency.** With alternates, the two-end check added a
  useful Mayo Clinic prevention passage from some later centers. It also
  admitted a hypertension symptom and diarrhea-related dehydration. That
  arm still offered no links from the original rank-1 center.

Keep the structural filter in the draft and keep alternate passage
selection in offline evaluation. The public corpus preparation flattened
structural markup into paragraphs. The real-document replay exercised
excerpt selection. The native structured-HTML test verified that navigation
and headings are excluded and authored lists retain their headings. A useful next
comparison is to start List and Passage map from the same reader-chosen
passage. Measure whether the map helps find a useful second source once the
starting passage is relevant, without extra reranking or a wider pool.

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
identical trimmed passages, exact bibliography labels in the passage or
its authored heading, and passages marked as auxiliary by the index.
Optional `passageMapExcluded` indices keep these endpoints out of the map's
center picker. Unmarked navigation and references can still contribute false
links. Each row has its own cap, so a visible link can be absent in the
reverse direction.

The bounded work is at most 1,225 cosine comparisons and 250 result
references for 50 returned documents. Raw vectors, and original passage
text beyond existing result fields, never enter the map payload. The map
uses the existing model, index, source cards, and IPC. `useExplorationView`
holds the presentation and trail in React memory above the reader and
search screens. The position is tied to the ready response object, so a
query, scope, model, or index change that invalidates that response also
clears its map state. Returning from the reader reuses the current result
without issuing a semantic query. The state is discarded when the app exits.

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
installed Linux desktop findings are recorded above.

On Linux, rebuild the draft with `npm run desktop -- --bundles deb` and
reuse the existing conceptual index.

1. Run a conceptual query. Edit the box without submitting and check that
   **Results for** describes the submitted search. Scope the same search
   to one document, verify the scope and result update, then clear the
   scope with the panel closed. Try an exact phrase and check that the
   displayed passage can be somewhere else in the matching document.
2. Open the menu beside **Conceptual**, select **Passage Map**, and
   inspect a neighbor. Choose **Center Map Here**. Switch to **List** and
   back to verify that the trail is still available. Select a different
   passage, verify **Nearby Text** starts closed, and choose **Open Passage**.
   Use **Back** and check that the map, center, selected passage, and trail
   are restored. Then submit a different query and confirm it
   opens in List. Reopen the map, recenter, and change the scope while
   keeping at least three results. Verify that both replacement maps begin
   at rank 1 when eligible, or the first rank with links, with an empty
   trail. Select an isolated center and check that **Back to List** returns
   focus to the first result while keeping that query. Try a one-document
   scope and check the map availability message as the ranked results settle.
3. Repeat at narrow width and enlarged RTL text using the keyboard or a
   screen reader. Check that the view switch stays in one row, the passage
   titles in the compact list are readable, and focus returns to the scope
   control after clearing it.

The updated Linux package was checked with the cleaned Git test library.
Opening the isolated passage highlighted its source in the reader. Reader Back
restored focus to **Open Passage**, and **Back to List** preserved the ranked
order and focused the first result. At 320 CSS pixels, **Jump to Preview**
focused the preview heading in both layout directions without horizontal
overflow. These checks used desktop WebKitGTK and keyboard input.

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

## Follow-up research

The [fixed-pool and knowledge-graph evaluation](search-exploration-research.md)
records the same-start comparison, extraction failures, and resource measurements.
The [held-out multilingual replay](search-exploration-held-out.md) covers the
fresh corpus, source grounding, and resource measurements. The [hybrid admission
replay](search-exploration-hybrid.md) adds a bounded shared-term comparison.
The [reader-led evaluation](passage-map-reader-evaluation.md) and
[usability review](passage-map-ux-review.md) cover the next decision on the draft.

The [hybrid retrieval replay](search-exploration-full-pass.md#offline-hybrid-search)
also tested equal-weight lexical and semantic fusion and same-document passage
replacement. Neither improved the first fully supported result over Conceptual
on that suite. The [published identifier replay](search-exploration-published-lookup.md)
preserved the existing Keyword order and exposed footer-only evidence.

### Follow-Up Evidence

The [consolidated evidence report](search-exploration-evidence.md) records
the research-intent and attribution audit, context and diversity trials,
ranking and excerpt comparisons, reader checks, and exact CLI flag work.
The [branch summary](search-exploration-synthesis.md) covers what to keep
in the draft and the remaining review gates.

## Removal

Delete the backend and frontend `exploration/` modules, map integration
and optional response field in `semantic/query.rs` and
`useConceptualSearch.ts`, the `useExplorationView` call in `App.tsx`, and
the view state and submitted-query plumbing in `ConceptualResults.tsx` and
`SearchTab.tsx`. Drop map-only locale keys, the two native map test modules,
the App reader return regression, the public comparison fixture, and this
documentation. Run the native and frontend search regressions.
Existing index files and user data require no migration.
