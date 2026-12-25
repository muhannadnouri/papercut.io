# Exact lookup on published EPUBs and PDFs

Keep the current Keyword ranking. The offline preference for the exact spelling of a standalone identifier produced the same order on all 26 frozen queries. The replay did find a source-evidence issue. A document can rank first with the right identifier while its preview gives the reader little beyond a repeated footer.

## Corpus and method

Imported eight unmodified public publications through the packaged Linux app's native file-open route. The app used its EPUB parser and its PDF.js text-layer pipeline. The resulting disposable library comprised four EPUBs and four PDFs, with 25,359 indexed sections and pages. The Apollo PDFs had searchable text and also offered recognition for image-backed pages. The replay used their existing text layers.

- **NASA and Apollo reports.** `Beyond Earth` supplied mission and instrument names in an EPUB, and the Apollo 10 and 11 operation reports supplied closely related designations in historical PDFs. [NASA EPUB publication](https://www.nasa.gov/history/history-publications-and-resources/nasa-history-series/beyond-earth/) · [Apollo 10 report](https://apollojournals.org/afj/ap10fj/pdf/a10-prelaunch-rep.pdf) · [Apollo 11 report](https://apollojournals.org/alsj/a11/A11_MissionOpReport.pdf)
- **USGS Landsat publications.** A data user's handbook and calibration description supplied document codes, cross-references, and repeated identifiers. [Landsat 9 handbook](https://www.usgs.gov/media/files/landsat-9-data-users-handbook) · [Landsat calibration and validation publication](https://www.usgs.gov/media/files/landsat-8-9-calibration-validation-algorithm-description-document)
- **Other EPUBs.** The EPUB 3.0 specification supplied encoding and encryption identifiers. The published `Pro Git` and Spanish `Don Quijote` editions provided contrast for document scope, prose quotes, and filename handling. [IDPF EPUB 3.0 specification release](https://github.com/IDPF/epub3-samples/releases/tag/20230704) · [Pro Git release](https://github.com/progit/progit2/releases/tag/2.1.450) · [Project Gutenberg edition](https://www.gutenberg.org/ebooks/2000)

The [frozen protocol](../scripts/search/experiments/hybrid-retrieval/published-lookup.json) pins the original files by SHA-256 and records queries and reference documents chosen before inspecting search results. This is a small, author-graded suite built from new publications. It checks known references and controls. It leaves broader relevance and independent-reader judgments open.

Ran Papercut's existing query parser and native All Words evaluator against a read-only copy of the imported index. The offline trial retained the candidate set and used the same stable preference as the [earlier HTML diagnostic](search-exploration-full-pass.md#exact-lookup-diagnosis). It applied only to a standalone uppercase identifier with one ASCII hyphen. Promotion required an exact bounded identifier in a contiguous excerpt verified against its stored body section and PDF page. The scorer kept the app's punctuation, case, and scope behavior for all other requests.

## Results

| Frozen cases | Native All Words | Literal-identifier preference |
| --- | --- | --- |
| 15 answerable identifiers eligible for reranking | Reference first on 15/15 | Reference first on 15/15 |
| 6 other answerable queries | Reference first on 6/6 | Reference first on 6/6 |
| 5 unavailable or out-of-scope controls | 0 returned results | 0 returned results |

Only two of the 15 eligible answerable queries had multiple candidate documents. Both candidates already used the exact spelling in their displayed excerpts. The leading document was the intended reference in both cases. The run therefore has limited power to estimate improvement on competitive lookups.

A separate diagnostic checked `LSDS-1822`, the additional code found with an exact spelling in one imported publication and a spaced alias in another. Both source excerpts verified. The handbook with the exact form already ranked above the calibration document with the alias. The preference preserved that order. The publication designated by this identifier was outside the imported set, so this check scores spelling behavior between references only.

### What the evidence showed

| Finding | Example |
| --- | --- |
| Exact spelling gives little information about the usefulness of a preview. | `LSDS-1747` led to the intended report. Its lead showed the code in a page footer, while the handbook's second result supplied a descriptive cross-reference. |
| The ASCII spelling gate can abstain on useful extracted text. | The first `AS-506` excerpt contained an interior space after the hyphen. The text and page verified, and the exact ASCII preference abstained. Other indexed pages retained the joined spelling. |
| Location and passage verification answer different questions. | The lead targets lined up with stored sections and PDF page indices across this replay. Nineteen of 21 reference excerpts passed the contiguous-byte check. Two clipped leads from a quoted or mixed query did not pass. Their document ranks stayed first. |

Packaged reader checks opened the `IOV-72` result in the EPUB and verified the identifier highlight. The `NOAA-21` result opened the calibration PDF at page 786, where the page rendered and its text layer contained the identifier. Both source files came from the same disposable import. A second native run reproduced all 26 result orders and evidence records, and the input database checksum stayed unchanged. The existing query-parser tests and 36 focused native Keyword tests passed. Replaying the older HTML exact-lookup score produced a byte-identical output.

## Reproduction

Download the files at the URLs in the protocol, keeping the listed filenames and verifying their hashes. Import into an isolated Papercut profile and wait for PDF indexing to finish. Take a consistent SQLite backup of that profile's search database outside the checkout. The replay harness checks the imported bytes, document formats, source sections, and query identities before scoring.

```bash
experiment=scripts/search/experiments/hybrid-retrieval
python -B "$experiment/published_lookup.py" prepare "$DISPOSABLE_DB" "$REQUESTS"
CARGO_NET_OFFLINE=true node scripts/search/search-eval.mjs \
  --library "$DISPOSABLE_DB" "$REQUESTS" "$NATIVE_REPORT"
python -B "$experiment/published_lookup.py" score "$DISPOSABLE_DB" "$SCORED_REPORT" "$NATIVE_REPORT"
```

Use new output files outside the checkout for the native evaluator. For the cross-reference diagnostic, pass a single All Words query for `LSDS-1822` to the same native evaluator.

## Next decision

Resume one human Task 1 session with an unfamiliar reader before further Passage Map changes. Use the existing [pilot packet](passage-map-reader-evaluation.md). If search evidence is the higher priority, the observed footer-only preview gives a narrower next experiment. Compare the lead with a title-bearing passage from the same PDF and judge which helps a reader verify the source. Keep that change offline until it shows a repeatable gain.

Physical-device accessibility coverage remains open. No Android device was connected for this stage. The exact 104-document replay still depends on recovery of its original bundle, and Stage 8 remains at the review gate.
