# Myna OCR research and reproduction

**Myna earned a place alongside Tesseract.** On the frozen matched-raster
corpus, the upstream fallback beat the Tesseract baseline on 19 of 23 pages.
The largest gains were on difficult scans, rotation, Arabic book pages, and
hybrid PDFs with text inside images. Tesseract had lower pooled error on the
clean English scan slice. The native PDF.js extraction path was strongest
on the English born-digital prose and column fixtures. Papercut keeps
Tesseract as the default and offers the native Myna model as an option.
[Using Myna and exporting a reading copy](myna-ocr-native.md).

## Corpus and comparisons

The frozen corpus has 25 PDFs,
29 readable or control pages, one password-protected page, and a malformed
input. The archived manifest records
source provenance, licenses and SHA-256. The ground truth
records logical reading order, text, and structure. Related fixture variants
and the small set of real scans limit generalization.

The matched arm fed both engines identical PNGs from the production
Tesseract.js canvas at a 300 DPI target with a nine-megapixel cap. It used
Papercut’s shipped English and Arabic workers. Spanish and French used the
English worker as a Latin-script proxy. The whole-PDF arm let Papercut use
native PDF.js text, readiness and OCR as it normally would. The pinned Python
fallback used its 200 DPI PDFium path. Papercut’s HTML baseline wrapped its
projected text in paragraphs. CER uses Unicode code-point edit distance after
NFC and whitespace normalization. WER uses the same rules over words.

| Identical-raster slice | Pages | Tesseract CER / WER | Myna CER / WER |
| --- | ---: | ---: | ---: |
| All paired pages | 23 | 32.47% / 67.33% | 14.44% / 23.71% |
| Clean English scans | 3 | 7.48% / 12.56% | 8.30% / 9.66% |
| Physical phone title crop | 1 | 47.46% / 122.22% | 10.17% / 66.67% |
| Rotated English scan | 1 | 90.44% / 255.56% | 14.21% / 20.83% |
| Clean vocalized Arabic book | 2 | 90.83% / 314.63% | 23.85% / 85.37% |
| Mixed Arabic and English | 1 | 47.73% / 85.19% | 31.82% / 70.37% |
| Historical Arabic calligraphy, base letters | 1 | 81.82% / 100.00% | 86.36% / 100.00% |
| Spanish scan, English-worker proxy | 1 | 21.22% / 32.00% | 7.91% / 8.00% |
| French scan, English-worker proxy | 1 | 23.05% / 32.65% | 9.67% / 12.24% |

On the whole-PDF arm, Papercut’s native English prose/layout text scored
0.49% CER against the Python worker’s 21.38% in ordered JSON and 18.30% in
HTML. On the hybrid cargo fixture, Papercut skipped image text and scored
27.61% CER. The fallback JSON and HTML had zero errors. The deliberately
misleading invisible-text fixture scored 76.74% with the old extraction
flow and 2.07% in fallback HTML. Both OCR engines missed the clean English
scan target of 2% CER in the identical-raster arm. Myna also missed the clean
Arabic book target of 5% CER. Tesseract’s separate Auto layout diagnostic
improved the rotated scan from 90.44% to 19.12% CER.

## Offline runtime and native parity

The Stage 1 six-page Python smoke ran three paired trials with optional C
helpers off and on. All 18 emitted JSON and HTML page pairs matched. Median
worker time was 1.287 s for the fallback and 1.276 s with helpers. The warm
scan took 205 ms and 174 ms, respectively. Peak RSS was 368 MiB and 386 MiB.
On the 21 warm matched pages in Stage 3, median time was 230 ms for the
browser baseline and 186 ms for Python. Browser-tree PSS and Python-worker
RSS measure different scopes. These timings are Linux component measurements.

The app now uses pinned ONNX graphs directly. The Rust/Python tensor check
matched 33 detected line geometries within 0.000004 pixels and all 1,235
emitted class IDs and positions across eight reader graphs. The
full-PDF component rerun completed 29 pages offline at 4.88% CER against gold
and 13.56% for the pinned Python worker. The skewed phone crop reached all
10 target words and went from 22 to 8 character edits with the deskew pass.
The component capture reused 23 PDF.js PNGs from the 300 DPI Tesseract arm
and six PDFium control PNGs. The packaged native engine targets 200 DPI
subject to its canvas limits. Use packaged runs for production timings and
end-to-end behavior.

## Optional layout graph screening

The pinned WordGraph, OrderNet, and TabNet models were screened on the 27
frozen pages with text gold. All arms used the same native recognized lines
and line bounds. The graph arms estimated word boxes from character offsets
within each line. This isolates the proposed integration's layout behavior
from changes in recognition, but cannot measure the upstream models with
their original word geometry.

| Fixed native text arm | Ordered CER | Exact tables | Emitted tables |
| --- | ---: | ---: | ---: |
| Native layout | 4.54% | 7/9 | 9 |
| WordGraph and XY order | 14.93% | 5/9 | 16 |
| WordGraph and OrderNet | 14.93% | 5/9 | 16 |
| WordGraph table pass and TabNet ensemble | — | 5/9 | 16 |

OrderNet completed 20 inference calls without an error and did not change
the observed ordering score. The upstream graph
misclassified prose columns and some Arabic text as tables. The single-thread
probe loaded the graphs in 0.15–0.18 s and measured about 84 MiB peak process
RSS. These are isolated Python screening measurements, not additional native
app memory or production timings. The optional graphs therefore stay outside
the shipping model inventory.

## Reading copies and translation

The review prototype paired
filtered Myna HTML with source previews and reviewed passage joins. It
preserved image text in the hybrid cargo fixture and exposed problems such
as the French scan’s `08:95` for `08:05`, mixed Arabic order, incomplete pages,
and the operations fixture’s equation. Its manual review annotations were
specific to the fixtures. Production ZIPs come from the native export writer. On the frozen corpus,
that writer recovered 2 of 2 figure-caption pairs, 3 of 3 subheadings, 4 of 5
ordered lists, and 7 of 9 exact tables. It linked 5 of 6 expected footnotes.
The native operations-scan export joined the page 1 and 2 paragraph and kept
both source anchors.

Papercut’s existing Hy-MT3 pipeline translated the curated reference,
current extraction, and fallback HTML to English. The Spanish Myna arm
preserved all six table cells but changed delivery wording. The French Myna
arm preserved five cells and the three checked prose facts. Current extraction
preserved zero table cells in both. The reference preserved six cells and a
linked note in each. The two Myna inputs lacked that note link. These are two
notices and measure source quality together with translation behavior.

The reader acceptance exercise followed OCR hits through Find and Library
search into PDF highlights and TTS. It covered hybrid image text, the second
page of an operations scan, a 90° page, mixed Latin/Arabic, and the Tesseract
control. Current integration uses the same commit for OCR-derived geometry,
search, narration, and export.

## Reproduce the Archived Benchmarks

Commit `7b78adf0d9884963a002972aedda20e0eded54f7` contains the Python worker,
fixture generator, ground truth, licenses, checksums and scoring tools.
Use a separate worktree so the benchmark runs against the matching app code.

```bash
git worktree add --detach ../papercut-myna-research 7b78adf0d9884963a002972aedda20e0eded54f7
cd ../papercut-myna-research
```

Follow **Reproduce** in that checkout’s `docs/myna-ocr-benchmark.md` for the
Linux setup and parity commands. The archived instructions link to the
individual experiments. Models and generated outputs must be prepared locally.

The native archive scorer checks the original PDF hash, page links, global
anchors, heading rank, ordered list contents, table grids, and figure-caption
pairs. The [stage reports at the prior review commit](https://github.com/muhannadnouri/papercut.io/tree/67e3369e073049bf2da9f2058df5910a9cc64ddf/docs)
preserve the original measurements and stage-by-stage decisions.

## Selective Line Rereading

This local Rust experiment checks whether a second Myna reading could repair
one damaged character. It runs only in tests. It never writes to the library,
changes an export or runs on a user's device during recognition.

Run from the repository root with the pinned model files and ONNX Runtime
available to the dynamic loader. Use a private folder of trusted PNG pages.
The test prints filenames and recognized text, so keep its output local.

```sh
PAPERCUT_MYNA_MODELS=/path/to/models \
PAPERCUT_MYNA_RASTERS=/path/to/pages \
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib \
  --features myna-ocr-dynamic -- reread --include-ignored --nocapture
```

By default Myna reads each page from scratch. To evaluate existing text,
put a matching JSON file beside the PNG. For example, `page.json` supplies
lines for `page.png` as `[["cl�ar text", [20, 30, 240, 64]]]`. Each box
uses left, top, right and bottom pixel coordinates on the upright raster.
Convert PDF coordinates and group runs into lines before replay. A sidecar
replaces the initial read. It does not exercise PDF import or library storage.

The test looks for a replacement character or a stray parenthesis between
Latin or Arabic letters. It skips ambiguous lines and rotated first reads.
It searches for quiet rows near the line edges, adds white padding and runs
Myna on the crop. A candidate must replace only the marker with one letter
of the same script. Every other character must match exactly, including
spaces, numbers, direction controls and diacritics.

Each page reports rotation, line count and total retry time in milliseconds.
For each valid crop, compare the full detector (`page`) with a horizontal
strip sent straight to the same script router and readers (`direct`). Arabic
targets also run the existing Arabic fallback reader at the same height
(`arabic`). Each method reports its reading, outcome and time in microseconds
(`us`). An invalid crop skips all three. Compare candidates with the page image. Count missed
repairs and false changes separately. A page with no retries tells us about
the trigger's coverage and says nothing about recognition accuracy.

### Phase 3A Pilot Results

A local CPU run used 23 existing benchmark rasters and 18 pages from four
books. Fresh Myna reads triggered no retries on those 41 pages. Two rotated
pages were skipped. In a separate replay, Poppler supplied embedded text and
line boxes scaled to the PNG dimensions. Across 49 pages (1,798 lines) from
the four books, nine lines triggered a retry. Two candidates matched visual
inspection. All nine triggers came from one book. The other books included
valid parentheses inside words. These samples overlap and cannot establish
a general correction rate.

Six deliberately damaged synthetic lines produced no candidates. Four
contained Arabic or mixed text. Myna treated two crops as rotated and three
did not return a single line. The remaining read changed script. Two clean
controls triggered no retries.

### Phase 3B Paired Comparison

Run the same command with `--release` before the test separator. Both methods
receive the same upright crop and white border. Direct reading assumes a
horizontal centre line. It skips page orientation, line detection, geometry
refinement and page context. The normal recognition pipeline still runs all
those steps.

| Local sample | Page detector | Direct line |
| --- | ---: | ---: |
| Embedded text, 49 pages, 2,000 px long edge | 2/9 | 2/9 |
| Same pages downsampled to 1,280 px | 2/9 | 2/9 |
| Synthetic damaged lines | 3/28 | 8/28 |
| Arabic targets within that synthetic set | 1/14 | 3/14 |
| Two phone images, four seeded lines | 1/4 | 0/4 |
| Arabic and mixed-language fixtures, three seeded lines | 1/3 | 0/3 |

Counts show candidates passing the unchanged single-letter check out of
triggered lines. Sample sets overlap. The synthetic test rendered 20 strings
in DejaVu Sans at 24 and 44 px. All candidates matched the original strings.
The 12 clean controls triggered no retries. The 23 fresh benchmark rasters
also produced no retries. For the phone and mixed-language comparison,
I manually marked line boxes and inserted one damaged character per line.
The only phone success came from the simulated image. Neither approach
recovered the two widely spaced headings on the physical phone capture.

On the nine natural triggers I compared each affected word with the
printed page. Both methods recovered five target words, including two
hyphenated compounds. Only two whole lines passed. One reread recovered
the word but changed the copyright sign. Four transliterations still lost
or changed diacritics. Agreement between readers is insufficient evidence
for automatic corrections because they share a recognizer.

Explicit Arabic routing passed the same three synthetic cases as automatic
routing and neither of the two Arabic targets on the additional fixtures.
It sometimes recovered the word while changing Arabic-Indic digits or the
order of a Latin label and number in RTL text. The guard rejected those
lines. Keep comparisons in logical text order.

Three Linux CPU release runs produced identical readings on the paired
inputs. Median time per natural retry was 11.0 ms for page detection and
5.6 ms for direct reading at 2,000 px. At 1,280 px it was 10.1 ms and
5.1 ms respectively. These timings exclude shared cropping and initial
recognition. Page detection ran first and could warm the shared reader.
The Android ARM64 library passed a compile check. Neither downsampling nor
phone imagery measures device latency, battery use or peak memory.

Keep the experiment offline. Next, compare word-only repairs using known
word boundaries and verified neighbouring text. Include clean but unusual
words, real Arabic scans and additional books with damaged text. Measure
false replacements and verify on a physical phone before integration.

### Phase 3C Word-Level Recovery

The same test now reports a `word` field for each reading alongside the
Phase 3B outcome. A non-null value is the original line with only the
replacement character (`�`) changed. The benchmark never writes the result
back. The earlier whole-line check remains available for comparison.

The immediate whitespace-delimited neighbours must identify a unique target
in both readings, in logical order. At a line edge the same boundary must
match, with at least one neighbouring token. The rest of the target,
including punctuation and diacritics, must match exactly. Only a single
letter from the adjacent script or an ASCII hyphen between Latin letters
can fill the gap. This excludes isolated words, ambiguous repeats and
parenthesis repairs. Any changes elsewhere in the reread are discarded.

#### What Changed in the Results

The table counts lines with at least one proposal from any reader. Multiple
proposals for a line count once. These are offline comparisons, with no
automatic selection between conflicting proposals. Exactness means the
missing character matches the printed target, including diacritics. It does
not imply that the rest of the source line is accurate.

| Input | Triggered | Whole-line proposals | Word proposals | Exact word repairs |
| --- | ---: | ---: | ---: | ---: |
| Original 49-page replay | 9 | 2 | 4 | 4 |
| Same replay at 1,280 px | 9 | 2 | 4 | 4 |
| Additional 28 pages with natural damage | 40 | 9 | 16 | 4 |
| Seeded English and Spanish text from seven other PDFs | 84 | 69 | 78 | 78 |
| Same lines at 900 px with Gaussian blur | 84 | 68 | 78 | 78 |
| Phase 3B synthetic damage | 28 | 9 | 13 | 13 |
| Additional synthetic Arabic RTL lines | 60 | 10 | 27 | 27 |
| Phone captures with seeded damage | 4 | 1 | 2 | 2 |
| Arabic and mixed fixtures with seeded damage | 3 | 1 | 2 | 2 |

The initial replay gained a hyphen and a letter while preserving a copyright
sign elsewhere in the source. On the additional pages, manual image checks
found only **4 exact repairs in 16 proposed locations**. The whole-line
check got 3 of 9 right. The word check added one correct repair and six
incorrect ones. One location produced conflicting letters. Requiring the
page and direct readers to agree still left nine errors in 13 proposals.
Repeated names with marks below letters accounted for many misses, so
these observations are correlated. This is a failure case, not a population
estimate. The 28 pages were the first additional pages with a replacement
character between letters in extracted text from the same book.

The other seven PDFs supplied 21 pages with four lines each. I replaced one
interior letter in a lowercase word and compared against the extracted
original, also testing the clean lines. The smaller versions used a 900 px
long edge and 0.55 px blur. The RTL set rendered ten phrases at 26 and 44 px
in Noto Naskh Arabic, Noto Sans Arabic and Noto Kufi Arabic. It included
Arabic-Indic times and decimals. Page detection recovered 11 of 60, direct
reading 20, and explicit Arabic routing 24. No clean counterpart triggered
a retry. These controlled substitutions cannot establish accuracy on
unseen natural damage.

Both phone successes came from the simulated capture. The physical photo
still yielded no repairs. These were desktop CPU tests with phone images.
The Android ARM64 library compiled, but the test-only benchmark has no
on-device latency, memory or battery measurements.

**Decision:** keep word proposals out of production. Context matching
protects neighbouring text but cannot verify the missing letter. Before
further integration, compare an independent source of evidence for
diacritics against manually transcribed lines from unrelated scans.
