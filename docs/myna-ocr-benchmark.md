# Myna OCR Stage 3 benchmark

2026-12-18 · Papercut `afcba25a404196ffa8b0c52c07c424c49005e7a1` ·
Myna `v1.0.0`, model snapshot `cb972d4a26b23913321752586b580e673c678feb`,
CPU fallback with no optional C helpers.

## Decision for review

**Myna is a useful candidate for a second option on difficult PDFs.**
It beat Papercut's default Tesseract path on 19 of 23 matched-raster pages
and recovered same-page raster text that Papercut skipped when the native
text looked usable. It also reconstructed usable lists and tables on several
fixtures. Tesseract had slightly lower character error on the clean English
scans, Myna missed the clean Arabic target by a wide margin, and Papercut's
native text path preserved the two column examples better.

Advance a small **Stage 4 derived HTML reading-copy prototype** if approved.
Start with hybrid and scan-heavy documents. Show the source alongside the
reading copy and make changed numbers, missing figures and uncertain reading
order visible in review. Keep Tesseract as the default OCR option and retain
Papercut's existing native PDF path. Treat any general-purpose Myna OCR
option as a separate decision after broader recognition evidence. The strongest
case for Stage 4 is additional document coverage and structure, especially
when the existing PDF readiness decision leaves content unread.

## How the comparisons were paired

- **Identical-raster OCR.** Chromium ran the shipping PDF.js loader, default
  Tesseract.js worker and Papercut's sidecar adapter. The browser rendered
  each page using the shipping 300 DPI target and 9-million-pixel cap. It
  saved a lossless PNG of the same canvas that went to the Tesseract adapter.
  Myna decoded those exact PNGs and verified each SHA-256 before inference.
  The comparison includes each engine's detection and output reading order.
  Papercut ships `eng` and `ara`. Mixed Arabic/English used `ara`. Spanish
  and French use `eng` as a Latin-script proxy for this application baseline.
- **Whole PDFs.** Papercut's actual browser import, readiness and recognition
  functions used an in-memory IPC bridge. They chose when to OCR as the app
  does. A small Rust driver called the production PDF search and narration
  functions on the captured sidecars using the app's dependency versions.
  Myna read the frozen PDFs through its own PDFium path at its default
  200 DPI and emitted the same page JSON and HTML as its standalone runner.
  The comparator uses Papercut's search projection and a deterministic
  escaped HTML file with one paragraph per nonempty projected line.
- **Scope.** The frozen [manifest](../experiments/myna-ocr/fixtures/manifest.json)
  has 25 files. The PDFs tested without a password contain 29 pages,
  including the blank page. The paired OCR arm had 23 pages. It excluded the
  blank and input-error controls, the two variants of the Unicode-wrap control
  with renderer-dependent glyph fallback, and the misleading-text duplicate
  of the clean scan. Several remaining pages are related fixture variants.
  The study has one physical phone title crop, one historic English title
  leaf and one historical Arabic calligraphic crop. The archive Arabic
  comparison uses base-letter gold.
- **Scoring.** CER and WER are Levenshtein distance divided by the number of
  gold Unicode code points or whitespace words, pooled within each slice.
  The scorer applies NFC, collapses whitespace, and removes bidi display
  controls. It preserves case, punctuation, accents and digit forms. Arabic
  base-letter CER additionally excludes Arabic marks. Formal math and list
  structure get separate checks because a LaTeX rendering or bullet marker
  can change strict text scores. For OCR, Papercut words follow the actual
  adapter order and Myna lines follow the emitted block line IDs. HTML
  structure and text are scored from the emitted markup itself.
- **Runtime.** CachyOS Linux x86-64, kernel 7.3.9, Core Ultra 5 325,
  eight logical CPUs and about 23 GiB RAM. Chromium and ChromeDriver
  159.0.8154.112, Node 24.21.0, PDF.js 6.2.108, Tesseract.js/core 7.0.0 and
  the bundled `4.0.0_best_int` language data. Chromium requested the LSTM
  relaxed SIMD core. Myna ran on CPython 3.12.14, ONNX Runtime 1.32.0 and a
  single ORT thread. Browser runs used a fresh network namespace with only
  loopback enabled for local assets. The independent Myna namespace did
  not need loopback.

The [benchmark commands](../experiments/myna-ocr/benchmark/README.md)
describe the fixture, runtime and artifact inputs. Frozen fixture manifest
SHA-256 is `801818603e6cf73553c5469fb41456257c9ae28a60016f2848ea618830e1e428`.

## Identical-raster OCR

| Slice | Pages | Tesseract CER / WER | Myna CER / WER |
| --- | ---: | ---: | ---: |
| Clean English scans | 3 | 7.48% / 12.56% | 8.30% / 9.66% |
| English native/hybrid pages forced through OCR | 5 | 28.83% / 38.55% | 18.24% / 22.09% |
| Simulated English phone degradation | 1 | 30.49% / 45.83% | 14.47% / 20.83% |
| Physical iPhone title crop | 1 | 47.46% / 122.22% | 10.17% / 66.67% |
| Historical English title leaf | 1 | 19.64% / 66.67% | 4.76% / 20.83% |
| Rotated English scan | 1 | 90.44% / 255.56% | 14.21% / 20.83% |
| Clean vocalized Arabic book | 2 | 90.83% / 314.63% | 23.85% / 85.37% |
| Clean Arabic line control | 1 | 40.00% / 120.00% | 0.00% / 0.00% |
| Degraded Arabic book | 2 | 34.86% / 114.63% | 21.71% / 78.05% |
| Mixed Arabic/English | 1 | 47.73% / 85.19% | 31.82% / 70.37% |
| Historical Arabic calligraphy, base letters | 1 | 81.82% / 100.00% | 86.36% / 100.00% |
| Spanish scan, English-worker proxy | 1 | 21.22% / 32.00% | 7.91% / 8.00% |
| French scan, English-worker proxy | 1 | 23.05% / 32.65% | 9.67% / 12.24% |
| Spanish native page forced through OCR, proxy | 1 | 21.58% / 32.00% | 8.27% / 10.00% |
| French native page forced through OCR, proxy | 1 | 22.30% / 32.65% | 8.92% / 8.16% |
| Pooled across this corpus | 23 | 32.47% / 67.33% | 14.44% / 23.71% |

Myna had lower CER on 19 pages, higher on three and tied on one. Related
variants and the severe rotation and Arabic failures affect the pooled
rates. Both engines missed the ≤2% clean English scan CER target on this
matched arm. Papercut read the clean East Pier sample with zero character
errors and Myna made one error there. On the clean Arabic book pages,
base-letter CER was **114.62% with Tesseract and 18.87% with Myna**. Error
rates can exceed 100% when the output inserts many tokens. Myna remained
well above the ≤5% clean Arabic target with or without marks. On the
mixed page both engines changed numbers or run order. Myna preserved the
English control line while mishandling Arabic around parentheses and digit runs.

Papercut already offers an Auto layout retry. On the same PNGs, forcing
just that shipped worker option reduced Tesseract CER from **90.44% to
19.12%** on the rotated scan and from **34.86% to 28.75%** on the degraded
Arabic pair. Myna remained at 14.21% and 21.71%, respectively. On the clean
Arabic pair Auto still gave 88.38% CER, and the mixed page remained at 47.73%.
This diagnostic exercised the alternate worker option. The app's retry
eligibility and candidate acceptance were outside this diagnostic.

### Order, omissions, boxes and confidence

- Exact phrase anchors ignore case, marks and punctuation. Myna recovered
  **118/150**, Tesseract **53/150**. Among recovered comparable pairs, order
  was correct for **401/468** and **77/91**, respectively. Using all 568
  expected pairs, including pairs with an absent anchor, the corresponding
  results were 70.6% and 13.6%. Neither demonstrated 95% coverage-aware
  order accuracy. Myna preserved more of the text, while both could order
  surviving phrases incorrectly.
- Across 110 gold numeric occurrences, Myna missed 17 and added 15
  unexpected numeric occurrences. Tesseract missed 35 and added 110.
  The rotation case contributed 55 of the Tesseract additions. Normalized
  word bags showed 107 missing and 120 extra tokens for Myna, and 309
  missing and 485 extra tokens for Tesseract. Substitutions contribute
  to both counts. Repeated exact phrase anchors occurred eight times for
  Myna and three for Tesseract.
- Both had valid positive in-frame word boxes for 100% of the recognized
  non-whitespace characters in emitted words, meeting the 98% usability
  target on this set. On annotated pages, **375/376** Myna and **297/297**
  Tesseract unique matched token centers fell inside the gold block or line
  envelopes. These are coarse position checks on matched tokens.
- No paired page was empty and neither engine reported an inference
  failure. Some nonempty outputs were unreadable. Confidence also
  overstated reliability. In the ≥0.8 bin, Tesseract averaged 94.0%
  word confidence with 81.5% of those words aligned exactly. Myna averaged
  99.0% line confidence on the same kind of predicted-token check, with
  90.3% exact alignment. The units differ and the corpus is small.
  Use separate engine calibration before accepting saved results.

## Whole-PDF extraction and HTML

The current Papercut column is the shipping searchable text after its
readiness and recognition decisions. The simple HTML baseline preserves
those text bytes after whitespace normalization. Myna JSON and HTML are
listed separately because its table and paragraph renderer can change order
and content after recognition.

| Slice | Pages | Papercut CER | Myna ordered JSON CER | Myna HTML CER |
| --- | ---: | ---: | ---: | ---: |
| Clean English scans | 3 | 7.48% | 4.96% | 0.81% |
| Native English prose/layout | 4 | 0.49% | 21.38% | 18.30% |
| Simulated English phone degradation | 1 | 30.49% | 14.47% | 8.27% |
| Physical iPhone title crop | 1 | 47.46% | 11.86% | 11.86% |
| Historical English title leaf | 1 | 19.64% | 7.14% | 7.14% |
| Rotated English scan | 1 | 90.44% | 13.95% | 2.07% |
| Clean vocalized Arabic book | 2 | 90.83% | 26.30% | 26.30% |
| Clean Arabic line control | 1 | 40.00% | 0.00% | 0.00% |
| Degraded Arabic book | 2 | 34.86% | 24.16% | 24.16% |
| Mixed Arabic/English | 1 | 47.73% | 30.68% | 30.68% |
| Historical Arabic calligraphy, base letters | 1 | 81.82% | 100.00% | 100.00% |
| Spanish scan, English-worker proxy | 1 | 21.22% | 8.27% | 0.36% |
| French scan, English-worker proxy | 1 | 23.05% | 10.04% | 1.49% |
| Native Spanish and French notices | 2 | 0.00% | 8.41% | 0.00% |
| Hybrid cargo page | 1 | 27.61% | 0.00% | 0.00% |
| Plausible invisible-text control | 1 | 76.74% | 13.95% | 2.07% |

- **Hybrid recovery.** Papercut classified the cargo page as ready and
  retained its native heading and prose. Myna kept them and recovered
  both embedded image lines, including `Delivery reference FP 2048`.
  Papercut also accepted the false text layer as ready. Myna rejected
  that layer on this fixture and recovered the visible report. Both
  retained the damaged text on the separate ToUnicode control, including
  `AA` and `StraightforX`. Papercut joined the intact Unicode-wrap case
  in its search text. Myna retained a separated hyphenated line ending.
- **Headings and paragraphs.** Myna emitted exactly matching heading text
  in a heading element for **16/23** expected headings and an exactly
  matching paragraph for **27/64** expected paragraph blocks. Plain
  HTML yielded **0/23** and **11/64**. The heading metric accepts any
  heading level. Myna added an erroneous table to the simple columns
  fixture and interleaved prose across the academic columns. Papercut
  preserved the left-before-right order on both. Neither HTML output
  joined the report's continued paragraph across pages.
- **Lists and tables.** Myna preserved the expected list items in list
  elements in **5/5** observations. It preserved the exact table grid in
  **8/9**, all cell content and spans in **7/9**, and 65/74 expected
  cells in their correct positions. These are only three unique tables
  with repeated variants. The plain baseline emitted simple paragraphs.
  Myna broke the grid in the simulated-photo case and changed **08:05
  to 08:95** in the French scan. The same French page had correct
  numeric occurrences in the identical-raster Myna arm. No translation
  quality or numerical safety claim follows from a low HTML CER.
- **Notes, furniture, figures and math.** Exact note text survived in
  **5/6** Myna and **4/6** plain HTML observations. Neither provided
  note links. Myna reproduced both figure captions as prose and neither
  emitted the figures. It preserved the two equation observations as
  LaTeX or visible equation text, while the plain baseline matched one.
  Repeated page headers remained in Myna HTML and one scan footer went
  missing. A later reading copy needs explicit page furniture and
  figure decisions.
- **Input failures.** Both rejected the malformed and encrypted PDFs
  consistently. Both retained the blank page with no invented text.
  Papercut reported its no-text recognition condition and Myna flagged the
  empty page for review.

## Runtime and resource measurements

| Measure | Papercut / Tesseract | Myna fallback |
| --- | ---: | ---: |
| First matched conversion, including worker or model startup | 550 ms English, 160 ms Arabic | 774 ms to first page |
| Median warm matched page, 21 same pages | 230 ms | 186 ms |
| Warm matched throughput across those pages | 3.54 pages/s | 4.86 pages/s |
| Whole-PDF processing, sum of 25 input runs | 13.02 s browser import and recognition | 19.44 s with fresh workers |
| Matched-arm peak memory observed | 938 MiB sampled Chromium tree PSS | 541 MiB single-process peak RSS |
| Whole-PDF peak memory observed | 814 MiB sampled Chromium tree PSS | 404 MiB largest worker peak RSS |

Warm matched conversion excludes rendering and PNG writes before the OCR
call. Tesseract uses the production canvas adapter and pays its own image
encoding cost. The whole-PDF sum includes the app browser's import and
recognition work or Myna's full worker as indicated. The browser uses one
session per arm and the Myna whole-PDF runner starts a fresh worker for
each file. The Chromium tree PSS includes rendering, browser overhead and
workers. Myna's RSS measures a single process. These peaks are useful for
sizing this test setup. They cannot isolate an OCR engine memory delta.

## Verification and gate

The two Chromium runs reproduced every shared PNG hash and every sidecar,
including the whole-PDF path outcomes. The fallback used those same PNG
hashes. Both arms verified the corpus source hashes. Benchmark files remain
local in `.cache/myna-ocr/stage3/`, including `scores.json`,
`text-scores.csv`, `plain-html/`, `myna-html/`, raw engine data, and the
browser memory replay. The three harness tests, PDF extraction smoke check
and 16 targeted Papercut tests passed. Desktop production workflows, mobile
devices and higher-volume documents need their own runs.

**Stage 3 review gate.** The evidence supports reviewing the constrained
reading-copy proposal. Importing reconstructed HTML and exercising the
Papercut sanitizer belong to Stage 4. A user-facing OCR engine option
requires a separate quality and integration decision.
