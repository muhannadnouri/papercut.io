# Held-out multilingual replay

The corpus contains public source excerpts from 50 checksum-pinned HTML snapshots. The protocol specifies six common-start tasks, three no-start controls, and a 12-claim reference set. Neither the corpus nor the previous 50-document fixture supplied examples for adjusting A–E after this protocol was committed. Membership of the unavailable historical 104-document corpus cannot be verified. Some of its documented themes occur here.

The manifest lists document ID, language, SHA-256, and source URL. Store the response bytes as `ID.html` and run `python prepare.py SNAPSHOTS CORPUS.json` using Python with lxml. The preparer fails on changed bytes. It retains source paragraphs and headings within the declared extraction limits. RFC 2308 and the three public-domain books use source markers, since the needed text would otherwise fall beyond the ordinary excerpt window. The documents are bounded excerpts. Every selected document is distinct from the 50-document development fixture and the two literature probes. The NASA English and Spanish lunar pages deliberately provide a translated pair.

Use the native evaluator with the cached Small INT8 model, a new report filename and `PAPERCUT_EXPLORATION_EXPORT_BODY=1`, as described in the [experiment instructions](../README.md). After producing the native report, run:

```sh
python review.py NATIVE.json
python ../compare.py NATIVE.json EMPTY-JUDGMENTS.json PATHS.json
python review.py NATIVE.json PATHS.json
python ../compare.py NATIVE.json judgments.json COMPARISON.json
python claims-audit.py NATIVE.json > TYPED-CLAIMS.json
python ../measure.py NATIVE.json original
```

Use the pinned Semantica environment for comparison, typed extraction, and measurement. The initial judgments contain just the declared start for each evidence task, `unavailable` for any start that fails the premise, and `control: true` for no-start tasks. The first review checks starts before seeing routes. The second review hides rank and arm labels, sorts passages by source ID, and exposes the union of all planned inspections up to the shared budget. Apply one label per source and query before scoring. `judgments.json` contains this run's single-reviewer judgments. A qualified statement, an equivalent translation, and unrelated subject matter remain distinct cases.

The body export audit counts every raw typed emission and validates any advertised byte span against the exact native excerpt. Judge semantic support separately against the full excerpt and attribution. The 12 predeclared claims are a small recall reference, with distinct claims rather than a census of the corpus. Report map exposure on controls alongside coverage and abstention. The output paths follow a deterministic inspection order and cannot measure reader behavior.

See [the report](../../../../../docs/search-exploration-held-out.md) for the results.
