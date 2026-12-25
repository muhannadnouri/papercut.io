# Offline Passage Map comparison

The inputs are ranked winners and map rows from the ignored native evaluator. The comparison never changes retrieval, and it uses no network during inference. Prepare the 35 checksum-verified public HTML snapshots with the existing preparation script. Run `prepare.py PUBLIC_CORPUS MIXED_CORPUS` in this directory to add 15 authored diagnostic HTML documents and queries. The added sources are fictional diagnostic material except for generic technical examples. They are neither a human user study nor unseen natural-language data.

Run the native evaluator on each input as documented in [the map experiment](../../../../docs/search-exploration.md#validation-and-local-smoke-test). Use the same cached E5 Small INT8 directory on both runs. Use a fresh output path, since the evaluator refuses to overwrite it.

## Protocol before looking at links

Use a preselected document and its original winning excerpt as each task's common starting point. A task is unavailable if that winner is absent, auxiliary, or does not establish the selected topic. A valid map with an isolated start is an available response with zero reachable neighbors. Use the first three new passages in traversal order or stop at the first useful passage. List starts after excluding the common passage, and inspects remaining results in original rank order. Map and graph arms follow the first unseen neighbor from the current passage and backtrack along the inspected trail when needed. All arms can use the original excerpt and the same source metadata. Scripted presentation alternates A-first and B-first across tasks. The script cannot measure human interaction time, effort, or card-level entry-point behavior.

Use the predeclared tasks and judge the excerpts before generating traversal results. A useful passage answers the part of the question identified for follow-up with different evidence from a different document. Equivalent translations or repeated claims count as duplicates. Relevant background can be on-topic without being useful. Controls have no legitimate starting passage. Report their graph edges as false-link exposure across eligible centers. Titles alone cannot establish passage usefulness.

| Arm | Fixed-pool traversal |
| --- | --- |
| A | Unchanged ranked List |
| B | Unchanged Passage Map |
| C | B reordered by the count of shared exact two-word terms, with original neighbor order breaking ties |
| D | Shared exact two-word terms plus one within-passage co-occurrence step. Associations have no factual predicate |
| E | Join passages by exact observed entity text at an endpoint of a Semantica pattern relation. Both passages must supply such a relation |

Use Unicode case folding and remove combining marks for term matching. Terms are adjacent pairs of letter words, with no stemming, query-specific aliases, language model, or query-specific thresholds. Preserve body/auxiliary exclusions when reported. Raw typed outputs remain candidates with their source excerpt and exact match offsets. A unique matching substring verifies location. A review still has to verify meaning, attribution, conditionality, and polarity. Compare independently specified reference claims with emitted claims. Report abstention beside precision. Compare rank/IPC stability via existing tests. The production app never imports this experiment.

The Semantica arm pins `semantica==0.8.0` on Python 3.12. Install its base wheel in a disposable virtual environment. No extras, credentials, or model files are needed. Run `compare.py NATIVE_RESPONSE JUDGMENTS OUTPUT` with that interpreter. Output records inspected rank paths, per-arm coverage, and raw extracted candidates with source locations. Repeat offline with a fresh output file to check deterministic output, disregarding timing.

H1 and H3 require useful, novel evidence on a typed path, including paths absent from B. H2 compares off-topic inspections and control links. H4 compares success and inspections within budget. H5 needs multilingual identity and passage evidence, including failures to separate ambiguous terms or to recognize translations. H6 measures an isolated Python experiment only, so it cannot establish the cost of a future native or mobile feature.

Set `PAPERCUT_EXPLORATION_EXPORT_BODY=1` for a separate full-body run. This adds the native index-derived `bodyPassages` inventory to the report. It validates UTF-8 spans and verifies content digests against the test database's source snapshots. Run `measure.py NATIVE_FULL_BODY_REPORT 50` for the actual 50-document workload, then use 100, 250, and 500 for replicated scale tests. `probes.py` runs additional local linguistic checks with the same pinned package. The supplied judgments cover the 50-document fixed pool only.

For example, after generating the native report, run these commands from this directory with Python 3.12. Installation needs access to the pinned wheels. The remaining commands can run offline.

```sh
python3.12 -m venv /tmp/papercut-graph-env
/tmp/papercut-graph-env/bin/python -m pip install -r requirements.txt
/tmp/papercut-graph-env/bin/python compare.py /tmp/mixed-native.json judgments.json /tmp/graph-results.json
/tmp/papercut-graph-env/bin/python probes.py
/tmp/papercut-graph-env/bin/python measure.py /tmp/mixed-native.json 50
```
