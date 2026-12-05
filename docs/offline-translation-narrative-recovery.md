# Narrative recovery and passage coverage

The desktop reader reports measured delivery for partial drafts with saved
counts. A passage count describes coverage. It cannot establish whether an
action, object or negation survived translation. A confidence percentage
would need a defined success criterion, independently graded examples and
calibration on representative new documents. A generator can systematically
favor its own wording. [WMT study of uncertainty and translation quality](https://aclanthology.org/2025.wmt-1.72/)

## Fresh narrative controls

Run the native ignored test `compare_one_recovery_cut` with
`PAPERCUT_HY_TEST_MODEL`, `PAPERCUT_HY_TEST_LANGUAGE` and the corresponding
[Spanish](../src-tauri/tests/fixtures/translation/narrative-recovery/es.html)
or [French](../src-tauri/tests/fixtures/translation/narrative-recovery/fr.html)
reader HTML on stdin. Output is aggregate by default. For the supplied
generic fixtures, set `PAPERCUT_PUBLIC_EXAMPLE_OUTPUT=1` to grade the English.
Use `PAPERCUT_TEST_CUT_FIRST_GROUP=1` to measure the alternative on the first
group even when its ordinary draft already passed. This control does not
count as a recovered refusal. These trials enter recovery directly on one
loaded Intel Vulkan Hy-MT3 7B Q4_K_M. They do not measure rate of first-pass
failure or time to save a document.

| Narrative | Ordinary recovery | Source comparison of the resulting English |
| --- | --- | --- |
| Spanish station, 147 words | Both groups passed | The tickets, key, returned glove and unopened doors survived. English “neighbor” leaves the neighbor’s gender unspecified. |
| Spanish market, 96 words | Both groups passed | Three coins and the absence of a refund survived. The second group assigns the act of setting aside change to “he” instead of Teresa. |
| French lighthouse, 142 words | Both groups passed | Three wicks and a missing fourth are correct initially. Later the wicks become bundles, and Nora becomes “him.” |
| French greenhouse, 110 words | Both groups passed | The gardener receives the package and promises seeds after harvest. Both envelopes remain in the greenhouse. |

In the four narratives the two-sentence italic ranges, bold words nested
inside them and all four link scopes and destinations survived. The two
additional controls put all sentences inside a single italic span. The
planner declined both with zero generation calls and preserved their
originals. An intact first-pass translation could still succeed on such a
short passage.

## English with formatting marked for review

The research test `compare_formatting_review_fallback` unwraps only
attribute-free bold and italic elements on a disposable document and checks
that the visible source text stays identical. It then uses the ordinary
sentence planner and validator. No candidate is deliverable unless every
group passes. Numeric link labels and link destinations must survive.
Inspect the English for omissions, continuity and note placement separately.
The original reader remains available for comparison. Desktop uses this approach only after exact recovery fails and labels successful
paragraphs **Formatting Needs Review**.

All six fresh narratives and controls produced structurally accepted English
under the reduced formatting requirement. This was a counterfactual for the
four already accepted paragraphs. The market still assigned the coins to
the wrong person, and the lighthouse still changed wicks to bundles. In the
Spanish uncuttable control, Elena leaving a box became “He left her next to
the bench.” All the words being English is a poor proxy for successful
translation in that example. The French control kept Lise, the bag and both
ropes. Four of the six inputs had links and the English kept all four.
The earlier 520-word French bulletin with 80 marks had a genuine refusal.
The alternative produced all five groups in 53.2 seconds. The same
unsupported “floor plans” wording observed in the plain control survived.

In the packaged desktop run on Intel Graphics (PTL) with Vulkan, the same
520-word French bulletin entered automatic recovery at 100 seconds. All 40
numbered entries appeared in order in one marked English paragraph at 219
seconds. The database recorded one draft insert. The English narrowed *plans*
to “floor plans.” The review label tells the reader where emphasis was
simplified. It does not detect that change in meaning.

In the first-group comparison, both halves passed for each of the four
narratives. The added generation took 12.8 and 10.0 seconds in Spanish and
12.1 and 9.7 seconds in French. It introduced “two bills” where the ordinary
Spanish draft had correctly said “two tickets.” The other three probes kept
their main events and nested emphasis. None repaired an actual refusal on
this panel. Keep the extra cut limited to experiments on failed groups.

A [French note control](../src-tauri/tests/fixtures/translation/narrative-recovery/fr-note.html)
kept note 1 immediately after “ribbon,” restored the original local target
and anchor ID, and kept the buttons as a separate charge. Its protected
paragraph produced no calls. This control tests source-owned links and
numeric labels. It cannot determine whether arbitrary translated sentences
preserve all the meaning. The desktop reader distinguishes English needing formatting review from
passages still in the original. A canceled job preserves the prior save.

For reproduction, the reduced-format test emits JSON-framed candidate HTML
only with `PAPERCUT_TEST_EMIT_REVIEW_HTML=1`. Without that switch it reports
outcomes and timings. Use a private local destination when explicitly saving
a review copy. This test does not replace a Library entry.
