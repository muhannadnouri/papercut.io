# Myna OCR feasibility and experiment design

Stage 0 evidence, 2026-12-18. Branch `task/myna-ocr-document-reconstruction`.
Papercut baseline `afcba25a404196ffa8b0c52c07c424c49005e7a1`, verified against live
`origin/main`. This is the same commit named in the original brief.

**Decision for review.** Approve a standalone CPU experiment. Start with the released
Python parser and its full model snapshot. The most promising product test is whether
hybrid pages and reflowable structure preserve more usable content than Papercut's
current extraction. Test OCR quality separately. An HTML reading copy can already
enter Papercut's translation workflow through file import. The existing PDF OCR
contract would require extra work to support regions on a usable native-text page.

## Upstream pins and footprint

| Item | Verified value |
| --- | --- |
| GitHub release | `v1.0.0`, published 2026-12-18 at 07:42 UTC, tag resolves to `e42db1fb7b075fb8f62a3dcecbe8e1be951a46fb`. The GitHub release asset is a demo video. |
| Upstream main inspected | `85c12e1c85b68c3615b8d1e2e1275f0cb8d814b0`. The diff from the tag is README only. |
| PyPI release | `myna-ocr==1.0.0`. The 300,649-byte wheel has SHA-256 `7bbe14f5835e55b5c76aea45782916011b51642bcfe46014549ac4219d6db707`. The 287,052-byte sdist has SHA-256 `ab9f46924a6f38e281cbdcc616afbc3d0601a06e090d0c5febe537d58acd04e3`. PyPI lists neither artifact with publishing provenance. Stage 0 installed from the Git tag. |
| Hugging Face model snapshot | `greasebird/myna-ocr@cb972d4a26b23913321752586b580e673c678feb`. Its config declares version 1.0.0, 21 graphs and 11,014,887 stored weights. |
| Download size | All 60 files total **74,700,330 B** (71.24 MiB). The 46 runtime data files total **71,002,044 B** (67.71 MiB), including **45,992,945 B** (43.86 MiB) of ONNX. The remaining runtime bytes are dictionaries, language model and metadata. Downloaded root files matched API sizes and LFS SHA-256 or Git blob IDs. The published total includes demo assets. |
| Installed footprint | **333,404,029 B** apparent size for `site-packages` after installing the tagged package and its resolved dependencies. About **386 MiB** with the runtime model files on this Linux x86-64 host, plus the Python interpreter, installer cache and outputs. This is on-disk size. Peak inference RSS, startup and throughput remain Stage 1 measurements. |

Sources [GitHub release](https://github.com/BevinV/myna-ocr/releases/tag/v1.0.0),
[PyPI files](https://pypi.org/project/myna-ocr/1.0.0/#files),
[model snapshot](https://huggingface.co/greasebird/myna-ocr/tree/cb972d4a26b23913321752586b580e673c678feb),
[model metadata API](https://huggingface.co/api/models/greasebird/myna-ocr?blobs=true).

### Provenance and distribution

- Myna's source license and model card declare Apache-2.0. The tag and model snapshot
  have matching `LICENSE`, `NOTICE` and `DATA.md`. Upstream identifies FinePDFs for
  vocabulary and language data, DocLayNet and table corpora for structure, public
  archives and Wikisource for real scans, and individually licensed arXiv papers for
  math. The underlying web documents retain their own terms.
- Latin and world-script lexicon builders consume filtered FinePDFs text (dataset
  ODC-By 1.0), with variants and script-specific filters. The snapshot ships MARISA
  tries, front-coded lists and Latin common-word flags. Upstream cannot reproduce
  the exact released Latin list and does not provide a separate per-file provenance
  manifest. Confirm attribution and exact generation sources before redistribution.
- The runtime requires Python 3.10+, NumPy, ONNX Runtime, OpenCV Headless 4.x,
  pypdfium2 4.x, python-bidi, threadpoolctl, marisa-trie and Pillow. The native helper
  fallback still uses binary wheels. ONNX Runtime declares MIT, OpenCV Apache-2.0
  with third-party notices, pypdfium2 Apache-2.0 or BSD-3-Clause plus PDFium notices,
  and python-bidi ships LGPLv3 texts and Rust dependency notices. The installed
  marisa-trie wheel declares MIT AND (BSD-2-Clause OR LGPL-2.1-or-later).
  Threadpoolctl declares BSD-3-Clause, Pillow MIT-CMU and NumPy a BSD-3-Clause and
  bundled-license combination. FlatBuffers, packaging and protobuf also resolved in
  the probe. Wheel notices, shipped shared libraries and corresponding sources need
  an artifact-specific review before distribution or F-Droid submission.
- Upstream also identifies missing layout and table dataset builders, the table-pass
  WordGraph recipe, the TabNet trainer, exact training configurations and pinned
  font inputs. Preserve source and model manifests so inference can be repeated even
  if training cannot. The new release establishes one public version. Upstream
  scores on historical scans and mixed-language pages give specific reasons to
  include them in the corpus. Its benchmarks compare other parsers and use warmed
  workers for throughput. Papercut and Tesseract need their own paired results.

Sources [training data](https://github.com/BevinV/myna-ocr/blob/v1.0.0/DATA.md),
[notices](https://github.com/BevinV/myna-ocr/blob/v1.0.0/NOTICE),
[dependency manifest](https://github.com/BevinV/myna-ocr/blob/v1.0.0/pyproject.toml),
[lexicon builders](https://github.com/BevinV/myna-ocr/tree/v1.0.0/tools),
[benchmarks and rebuild gaps](https://github.com/BevinV/myna-ocr/blob/v1.0.0/README.md).

## What the release actually does

- **Native and hybrid PDFs.** PDFium renders the page at 200 DPI and exposes
  characters, geometry, font properties and image bounds. Myna checks visible and
  unmapped glyphs, repairs some ligature, accent and broken font-map cases, and uses
  full-page OCR when the text layer is judged unusable. With usable text, raster
  area of at least 2% by default can trigger OCR, as can some outlined or suspect
  text. It can crop detection to the padded image union when the crop is below
  80% of the page area. The merge skips a candidate line if its box contains a
  trusted glyph center. This can recover text missing from an otherwise readable
  page. Small regions, overlaps and plausible-looking broken text can still lose
  content. Count native retention, OCR recovery, duplication and reading order as
  separate outcomes. [PDF path](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/pipeline.py)
- **OCR.** Detector and optional refine/orientation stages produce and straighten
  line crops. Script routing selects Latin/Cyrillic/Greek, CJK or world-script
  readers, with finer script experts and a Latin handwriting reader. The CTC
  recognition path decodes classes and character positions. Latin and W lexicons,
  CJK character language modeling, Hangul repair, script corrections and confidence
  or page-context rechecks can change the result. Script routing operates mainly at
  line granularity. A mixed-language paragraph is easier to route than a line
  mixing Arabic, English, punctuation and numbers.
  [Detector](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/detect.py),
  [routing](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/route.py),
  [recognizer](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/recognize.py)
- **Layout and reconstruction.** WordGraph classifies and groups words and lines,
  with geometry-based ordering and an optional learned ordering pass. Rule-based
  cleanup adjusts labels and grouping. Table passes use WordGraph and TabNet plus
  grid and cell reconstruction. GlyphTree can read native math or use scan glyph
  candidates, and the optional equation encoder/decoder produces LaTeX. The
  shipped optional stages are activated by the model files present. Version the
  exact inventory and record active stages before comparing sizes or quality.
  [WordGraph](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/wordgraph.py),
  [ordering](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/layout.py),
  [tables](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/tabnet.py),
  [pipeline](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/pipeline.py)
- **HTML.** Each page becomes a fragment in predicted block order. Heading levels
  depend on within-page font-size groups. Consecutive unnumbered list blocks can
  become a `ul`, while items with existing numbering can render as paragraphs.
  Tables can contain header cells and spans. Captions and footnotes usually render
  as paragraphs, with no generated reference-to-note linkage. Equations can appear
  as LaTeX text. Hyphen joining covers lines and some adjacent blocks on the same
  page and can change compound words. The CLI concatenates fragments with newline
  separators. Cross-page paragraph continuation, table continuation and repeated
  headers or notes therefore need document-level evaluation and explicit review.
  [HTML renderer](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/render.py),
  [CLI](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/cli.py)
- **Figures.** Myna can report some embedded-image boxes as textless figure blocks
  in JSON after HTML rendering. Its HTML renderer can emit words recognized within
  a figure as prose. Figure pixels, vector artwork, chart semantics and guaranteed
  caption-to-image links are outside this export contract. Annotated overlays
  visualize boxes. A later experiment can use verified boxes to crop selected
  figures, subject to reader import and provenance checks.
  [Figure logic](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/pipeline.py),
  [exporter](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/export.py)
- **JSON.** The CLI writes `{file, pages[]}`. Each page has zero-based `index`,
  width, height, DPI, page-level source (`text`, `ocr`, `hybrid`), rotation,
  ordered blocks, lines and HTML. Blocks have page-local ID, order, label, box,
  line IDs and text, with optional special HTML. Lines have an ID, nullable block
  reference, box, text, line confidence, rotation-derived direction, source and
  word entries with text and boxes. Traverse block and line IDs for reading order
  and account for unassigned lines. The four numbers are corners, not extents.
  Coordinates are exported in top-origin pixels, clamped normalized fractions
  and DPI-scaled top-origin points. Verify the frame against both renderers,
  including crop boxes and rotations. Line source is coarse provenance. Native
  glyph repair can call recognition within a segment still marked `text`.
  Export-time IDs depend on the parser result and can change across model pins.
  [Page types](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/document.py),
  [JSON exporter](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/export.py)
- **Native helpers.** The manual Linux build compiles 13 C shared libraries with
  GCC-compatible flags. The character extractor links the pypdfium2 `libpdfium.so`
  and embeds its path as an rpath. Other libraries accelerate glyph/ink tests,
  lexicon scoring, line decode and clustering, and graph operations.
  `MYNA_NO_NATIVE=1` selects fallback paths. Upstream intends parity. Compare
  outputs and timings after building the helpers in a disposable checkout.
  The bundled script targets Linux naming and linkage. Windows and macOS helper
  builds, signing, Android and iOS support require separate portability evidence.
  [Helper build](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/native/build.sh),
  [native parity tests](https://github.com/BevinV/myna-ocr/blob/v1.0.0/tests/test_native_parity.py)

### Arabic evidence

The pinned W vocabulary and the Arabic-capable W expert each contain 13 Arabic
nonspacing mark classes, including fatha, damma, kasra, shadda, sukun, tanwin and
superscript alif. Both use `classes-v1`. The decoder converts drawing order to
logical order, carrying position estimates with the characters. Its heuristic
assigns neutral punctuation to surrounding runs. This is distinct from the
geometry used to order RTL words, columns and blocks. Raw HTML fragments do not
automatically declare the document's language and base direction.

Stage 0 round-tripped authored lines through the release's training-label
`to_classes` and inference-label `from_classes_aligned` helpers. This isolates
the decoder and uses no images or model inference.

| Case | Result with NFC comparison |
| --- | --- |
| `السلام عليكم` | Exact round-trip |
| `السَّلَامُ عَلَيْكُمْ` | Exact round-trip, including the marks |
| `النص (OCR) 123 ثم العربية` | Opening parenthesis changed, yielding `النص )OCR) 123 ثم العربية` |
| `a test: السَّلَامُ ١٢٫٥ English` | Runs changed order, yielding `English السَّلَامُ a test: ١٢٫٥` |

Measure plain and diacritic-sensitive CER separately. Add mixed-direction
punctuation, both digit systems, combining marks and expected Unicode order to the
goldens. Check visual rendering and selection independently of the logical string.
[Label conversion](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/labels.py),
[expert vocabulary](https://huggingface.co/greasebird/myna-ocr/blob/cb972d4a26b23913321752586b580e673c678feb/meta_W_woth.json).

### ONNX interfaces

All 21 files passed the static ONNX checker using ONNX 1.24.0. They use IR 8 and
`ai.onnx` opset 17. All eight readers also import `com.microsoft` opset 1 and
contain `com.microsoft::Attention`. Graph parsing establishes the expected input
and output contracts. Each target runtime must still demonstrate kernel
availability and numerical parity. The tagged converter uses ONNX Runtime's CPU
provider by default. [Session construction](https://github.com/BevinV/myna-ocr/blob/v1.0.0/myna_ocr/ortsess.py).

In the table, F denotes float32, I denotes int64, and B, W, H, N, n, M and t denote
dynamic dimensions. Masks marked bool are ONNX Boolean tensors.

| Files | Inputs | Outputs |
| --- | --- | --- |
| `det` | `x F[1,1,H,W]` | `out F[1,3,h,w]`, line map |
| `orient`, `router`, `router6` | `x F[B,1,32,W]`, `widths I[B]` | `logits F[B,3]` or `F[B,6]` for `router6` |
| `refine` | `x F[B,1,48,W]`, `w I[B]` | `out F[B,2]` |
| Eight `rec_topk*` files | `x F[B,1,32/48,W]`, `widths I[B]`, plus `style F[B]` for handwriting | `ids I`, `conf F`, `lengths I[B]`, `blank F`, `topv F`, `topi I`, `script F[B,8]`, `pooled F` |
| `wordgraph_mt`, `wordgraph_tab` | `feats F[1,N,51]`, `ids I[1,N]`, `nb I[1,N,40]`, `nbm bool[1,N,40]`, `ef F[1,N,40,18]`, `mask bool[1,N]`, plus `task I[1]` for `mt` | `cls F[1,N,12]`, `tab F[1,N,4]`, `edge F[1,N,40,4]` |
| `tab` | `feats F[1,N,18]`, `ids I[1,N]`, `pairf F[1,N,N2,10]`, `mask bool[1,N]` | `pair F[1,3,N,N2]`, `node F[1,N,4]` |
| `order` | `F F[1,n,31]`, `P F[1,n,n,22]` | `S F[1,n,n]` |
| `glyphtree_mt` | `feats F[1,N,40]`, `ids/fonts I[1,N]`, `nb I[1,N,24]`, `nbm bool[1,N,24]`, `ef F[1,N,24,18]`, `mask bool[1,N]`, `src I[1]` | `rel F[1,N,11]`, `parent F[1,N,25]`, `var F[1,N,4]`, `sym F[1,N,699]` |
| `formdet` | `x F[1,1,H,W]` | `heat F[1,2,h,w]`, `box F[1,4,h,w]` |
| `mathenc` | `x F[1,1,H,W]` | cross-attention caches `ck/cv F[3,1,4,M,28]` |
| `mathdec` | `tok I[1,1]`, `step I[1]`, `past F[3,2,1,4,t,28]`, `ck/cv F[3,1,4,M,28]`, `mmask F[1,1,1,M]` | `logits F[1,720]`, `next_past F[3,2,1,4,t1,28]` |

The full operator union, including control-flow subgraphs, is `Add`, `And`,
`Cast`, `Clip`, `Concat`, `Constant`, `ConstantOfShape`, `Conv`, `DepthToSpace`,
`Div`, `Equal`, `Erf`, `Exp`, `Expand`, `Gather`, `GatherElements`, `Gemm`,
`Greater`, `HardSwish`, `Identity`, `If`, `LayerNormalization`, `Less`,
`LessOrEqual`, `Log`, `MatMul`, `Max`, `Mod`, `Mul`, `Neg`, `NonZero`,
`Not`, `Or`, `Pad`, `Range`, `ReduceL2`, `ReduceMax`, `ReduceMin`,
`ReduceSum`, `Relu`, `Reshape`, `Resize`, `ScatterElements`, `ScatterND`,
`Shape`, `Sigmoid`, `Slice`, `Softmax`, `Split`, `Sqrt`, `Squeeze`, `Sub`,
`TopK`, `Transpose`, `Unsqueeze`, `Where`, `Xor` and
`com.microsoft::Attention`.

## Papercut architecture at the baseline

| Boundary | Verified behavior and implication |
| --- | --- |
| PDF import and source | Rust stages the canonical PDF. [PDF import](../src/pdf/pdfImport.ts) uses PDF.js 6.2.108 and unnormalized native text to make page layers with scale-1 viewport geometry. It checks readiness per page and looks for image operators if native text is unusable. The [Rust PDF indexer](../src-tauri/src/document_uploads/pdf/index.rs) requires every expected sidecar, derives text and body ranges and commits the search data. The PDF `ParsedDocument` has empty `view_html`. Its [narration path](../src-tauri/src/document_uploads/pdf/narration.rs) separately reconstructs text with geometry, source mapping and repeated-edge heuristics. Use the existing extraction as the baseline for plain HTML. |
| OCR and display | [Recognition](../src/pdf/ocr/recognizePdf.ts) skips pages with usable PDF.js native text, uses a reusable locally staged [Tesseract.js 7 worker](../src/pdf/ocr/tesseractOcr.ts) in English or Arabic and renders toward 300 DPI with a 9-million-pixel cap. The adapter stores word boxes and confidence. Successful sidecars can be reused on a subsequent attempt. [PdfViewer](../src/viewers/PdfViewer.tsx) prefers usable native text before mounting the [OCR layer](../src/pdf/ocr/pdfOcrTextLayer.ts). A merged sidecar alone would leave hybrid selection and highlighting unresolved. |
| Sidecar contract | The [Rust contract](../src-tauri/src/document_uploads/pdf/page_text.rs) uses zero-based page indices, scale-1 viewport `[x,y,width,height]`, ordered text blocks and optional confidence. It caps JSON at 4 MiB, text at 2 MiB and blocks at 50,000 per page. It validates finite geometry and confidence and writes page files atomically. Viewer and indexing code treat confidence presence as an OCR marker. Blindly copying native line confidence (default 1.0), dropping missing OCR confidence, or substituting Myna confidence in Tesseract retry logic can change behavior. An adapter needs calibrated or explicit provenance semantics and page-local validation. |
| HTML import | [HTML import](../src-tauri/src/document_uploads/pipeline.rs) reads up to 25 MB, derives source identity from bytes and persists a normal upload with reader content and original bytes. [Preparation](../src-tauri/src/document_uploads/html/prepare.rs) normalizes supported emphasis before the [sanitizer](../src-tauri/src/document_uploads/html/sanitize.rs). The [parser](../src-tauri/src/document_uploads/html/parser.rs) reassigns `data-papercut-section` ordinals and extracts sections for indexing. Ammonia 4.2.5 allows ordinary table spans, figure tags and `lang`. Papercut adds `dir`, selected note roles and safe fragment links. Active content, arbitrary source styles and image URLs outside the supported raster policy are stripped. Check actual import and export before promising tag or attribute parity. |
| Reader assets and derived persistence | [ParsedDocument](../src-tauri/src/document_uploads/parsed.rs) supports owned, hash-named assets. Plain HTML import initializes an empty asset list. A relative image file next to an imported HTML file will not become an owned asset. A small raster data URL is a candidate for the first actual import test. Validate display and export within the import cap. [Derived persistence](../src-tauri/src/document_uploads/derived.rs) is an existing transactional mechanism used for draft-like documents. PDF lineage, block-to-reader mapping and transfer are separate design needs if the prototype later justifies a feature. |
| Translation | [Source loading](../src-tauri/src/translation/source.rs) accepts HTML, EPUB, TXT and Markdown and loads the sanitized reader snapshot and its assets. [Document translation](../src-tauri/src/translation/runtime/document.rs) operates on that snapshot with passage markup validation, table cells, retry and saved drafts. Existing comparison links target the imported source HTML. [Paired export](../src-tauri/src/translation/export_pair.rs) exports a translation and that source. A raw PDF page jump would need a separate validated mapping. See [offline translation](offline-translation.md) and [maintenance](offline-translation-maintenance.md). |

The baseline [PDF/OCR plan](pdf-ocr-scanning.md) already documents fixture tiers,
passage search boundaries and OCR budgets. MemSearch recall from November 3 and 5
pointed to the existing source-build PDF and OCR recipes and English/Arabic smoke
checks. The November 10 recall explained the importance of preserving sidecar text
and PDF narration offsets. Use the current code and fixtures as the evaluation
authority.

## Proposed experiment

### Stage 1 after approval

Use a standalone `experiments/myna-ocr/` folder for the runner, short README and
dependency lock. Keep the environment, weights and generated outputs outside Git,
for example under the existing ignored `.cache/myna-ocr/` or a caller-owned
directory. Use the tagged Python package and complete pinned runtime snapshot for
the first arm. Pin dependencies and wheel hashes for the tested platform, record
model hashes and reject missing files in this arm. Setup downloads happen before
conversion. Time CPU inference with networking disabled and with preloaded local
Papercut assets for any comparison. Record the isolation method and verify it
during the run.

The verified upstream CLI example is suitable for a bounded smoke test. Give it a
fresh output directory. It collects all pages before export, and specifying no
format flags additionally creates overlays and a rasterized searchable PDF.

```sh
MYNA_NO_NATIVE=1 myna-ocr input.pdf --models /path/to/models \
  --out /path/to/results --json --html --pages 3 --threads 1
```

Use `Converter.convert(..., max_pages=...)` in the benchmark worker to write
page JSON and HTML incrementally. Process one PDF per worker, one page at a time.
Keep the source read-only and verify its SHA-256 before and after, including on
failure. Establish explicit page, input, output and render-pixel bounds. Preflight
PDF geometry before rendering and apply wall-time and memory limits to the worker
process. Page count alone cannot bound a large PDF page or graph working set.
On cancellation or failure, retain completed page artifacts, mark the remainder
unprocessed and report the failing page or input-level error. Publish a complete
summary atomically only when expected pages are accounted for. Report blank pages,
handled fallback or page warnings, partial outcomes and timeout/cancellation in a
manifest. Avoid private paths in shareable artifacts, including the CLI's `file`
field. PDFium is shared native state, so use process isolation for concurrency.

Start with one native, one image-only and one mixed page. Compare the fallback run
with the same inputs, threads and pins after building the optional C helpers.
Record whether the helpers loaded. Compare page JSON and HTML and explain any
differences before crediting speed. Capture cold startup through first page, warm
page and document throughput, peak RSS, output bytes and failure classes. Record
the actual CPU, OS, Python, CPU thread count and dependency versions. The current
host is CachyOS Linux x86-64 on an Intel Core Ultra 5 325 with 8 logical CPUs and
about 23 GiB available as system RAM. The other requested machines require their
own runs.

### Stages 2 and 3 evaluation

- **Corpus.** Reuse the [column extraction fixture](../scripts/fixtures/pdf/extraction-inline-columns.pdf),
  [Unicode/diacritic wraps](../scripts/fixtures/pdf/find-unicode-wraps.md),
  [Arabic OCR image](../scripts/fixtures/pdf/source-ocr-arabic.png),
  [image-only scan](fixtures/screenshots/East%20Pier%20Scan.pdf) and
  [PDF boundary recipe](../scripts/pdf/prepare-pdf-boundary-fixtures.mjs).
  Use the existing Spanish and French [translation fixtures](../src-tauri/src/translation/tests/fixtures/)
  for candidate HTML/PDF pairs. Check their provenance and text before assigning
  them as goldens. Add deterministic native/raster/hybrid counterparts with known
  layout, noisy or photographed and historical scans, native-text corruption,
  rotated/cropped/blank pages, realistic tables, figures, notes and cross-page
  paragraphs. Keep real-document acceptance separate. The manifest records source,
  license, SHA-256, expected failures, page geometry, transformation settings and
  ground truth. Publish only fixtures and derivatives with verified rights.
- **OCR comparison.** Feed the same lossless Papercut/PDF.js page raster to both
  engines and record pixel size and any preprocessing. Use the shipping
  Tesseract.js options for English and Arabic, and Myna's image path. Report
  additional script coverage where Papercut lacks a shipping OCR arm. Separately
  compare whole-PDF flows with each engine's normal rasterization, page readiness
  or region policies and output order. Record paired CER and WER, omission,
  duplication, failures, reading-order edit distance, box alignment and coverage,
  startup and memory. Record Arabic base-letter CER and NFC mark-sensitive CER.
  Calibrate confidence only against measured correctness on the same gold pages.
- **Reconstruction comparison.** Compare existing PDF extraction, simple escaped
  HTML from that extraction, and Myna HTML and its JSON block evidence. Score
  headings, paragraphs, lists, columns, tables including spans and cell contents,
  note pointers, figures/captions, page furniture, cross-page continuation and
  hyphens. Report critical omissions or changed numbers and citations even when
  the layout looks right. Add table TEDS if spans make a structural similarity
  score worthwhile. Use the same annotated pages across arms and report by
  language, document type and degradation. Keep raw lines and final HTML so a
  reader can trace transformations.
- **Decision.** Apply the proposed clean Latin CER ≤2%, clean Arabic CER ≤5%,
  reading-order accuracy ≥95% and usable bounds ≥98% as targets, with separate
  Arabic diacritic results. Require byte-identical sources and account for every
  page. A useful win should recur on paired examples in a priority slice and
  survive human review of omissions, ordering and resource cost. If only hybrid
  recovery or layout improves, test that capability separately before expanding
  scope. A small initial set can falsify a claim and guide the next sample.

### Subsequent gates

- **Reading copy.** After a reconstruction win, reimport a test HTML file through
  Papercut's ordinary importer. Compare original PDF, current extraction, raw
  Myna and imported reader. Retain a separate mapping of PDF SHA-256, zero-based
  page, conversion-local block ID, validated bounds, engine/model pin, native/OCR
  origin and partial/review status. Let Papercut own its section ordinals.
  Keep semantic tags and audited `lang`/`dir`. Use a vetted raster crop only if
  provenance and offline display hold. Mark missing figures, suspect tables and
  unsupported math explicitly. Test final rendered HTML and export under the
  existing sanitizer. Review source correspondence and portability before using
  it for translation.
- **Translation.** For Spanish and French, compare paired ground-truth HTML,
  baseline extraction HTML and reconstructed HTML with the same Papercut model,
  quantization, settings and runtime. Review meaning, names, numbers, dates,
  negation, notes, table cells, retained text, retry and reopened/exported copies.
  Exercise View Original with the imported reading copy. Use the mapping to
  investigate source-page correspondence only after the HTML path works.
- **OCR adapter.** Pursue only after a separate OCR or region/reading-order win.
  Verify transforms, rotations, mixed native/OCR selection, confidence semantics,
  limits, cancellation, resumption, atomic finalization, Find, indexed search and
  downstream TTS. Keep Tesseract as default and fallback during any prototype.
- **Deployment.** If a single capability wins, compare a minimal subset against
  full Myna using the same fixtures. An OCR-only arm can reuse Myna's image path
  with optional layout/math disabled, or score lines before layout. A layout-only
  arm must first prove useful on native PDF text or equivalent word boxes, since
  WordGraph needs geometry and post-processing. Try a reduced model manifest only
  after checking routing and parity. The released snapshot relies on Router6 for
  W experts and does not include a general W reader graph. Removing apparently
  optional files can trade away script coverage. Desktop Python is the lowest
  implementation cost for measurements. A packaged sidecar needs platform wheels,
  offline installation, signing and source/notice review. Papercut's existing
  [ORT initialization](../src-tauri/src/onnx_runtime.rs) can help with inference
  only after confirming the contrib Attention kernel, graph parity and resource
  costs. Rust, WebView/ONNX Web, Android and iOS would also need crop/geometry,
  PDF extraction, lexicons and layout or equivalent behavior. Revisit only paths
  justified by measured gains. Review update verification, packaging, source
  builds, untrusted input handling, CI and maintenance before any product decision.

## Stage 0 verification record

```sh
git rev-parse HEAD
git ls-remote origin refs/heads/main
git ls-remote https://github.com/BevinV/myna-ocr.git HEAD refs/tags/v1.0.0
npm run test:pdf-extraction
npm test -- --run src/pdf/pdfImport.test.ts src/pdf/ocr/tesseractOcr.test.ts \
  src/pdf/ocr/pdfOcrReadiness.test.ts src/pdf/ocr/pdfOcrTextLayer.test.ts \
  src/pdf/ocr/pdfRecognitionJob.test.ts
```

- PDF.js extraction smoke passed. Five PDF/OCR test files passed, 16 tests in
  total, with Node 24.21.0 and Vitest 4.1.12.
- Used the GitHub release and PyPI JSON APIs for metadata. Fetched the Hugging Face
  model API with `blobs=true`, downloaded each root file by revision, checked
  advertised byte count and LFS SHA-256 or Git blob ID, then used
  `onnx.load(path, load_external_data=False)` and `onnx.checker.check_model(model)`
  for all 21 graphs. Inspected inputs, outputs, domains and operators recursively
  through graph attributes.
- Installed the tagged checkout using `uv venv --python 3.12` and
  `uv pip install --python /path/to/venv/bin/python /path/to/release-checkout`.
  Measured `du -sb /path/to/venv/lib/python3.12/site-packages` and verified
  `myna-ocr --help`. The host resolved CPython 3.12.14, NumPy 2.5.5, ONNX Runtime
  1.32.0, OpenCV Headless 4.14.0.94, pypdfium2 4.30.0, python-bidi 0.6.12,
  threadpoolctl 3.8.0, marisa-trie 1.4.2, Pillow 13.0.0, flatbuffers 26.12.11,
  packaging 26.4 and protobuf 7.37.1. This is a record of the probe environment.
  Stage 1 produces the reproducible lock and verifies actual sessions and offline
  inference. ONNX 1.24.0 was installed in a separate graph inspection environment.
- Reproduce the Arabic probe with `from_classes_aligned(list(to_classes(s)),
  list(range(len(to_classes(s)))))` from `myna_ocr.labels`, and compare the first
  result to `s` under NFC. This measures label conversion independent of OCR.

## Checklist and decision log

- [x] Stage 0 source, model, Papercut architecture and feasibility review material.
- [x] Stage 0 reviewed and Stage 1 approved.
- [x] Stage 1 standalone smoke, offline inference, runtime and native-helper parity.
- [x] Stage 1 reviewed and Stage 2 approved with the fallback runtime.
- [x] Stage 2 representative fixture corpus, ground truth, provenance and checksums.
- [x] Stage 2 reviewed and Stage 3 benchmark approved.
- [x] [Stage 3 paired OCR and reconstruction evaluation](myna-ocr-benchmark.md).
- [x] Stage 3 reviewed and Stage 4 approved.
- [x] [Stage 4 derived HTML import, rendering and portability checks](myna-ocr-reading-copies.md).
- [x] Stage 4 reviewed and Stage 5 approved.
- [x] [Stage 5 paired translation through the existing workflow](myna-ocr-translation.md).
- [x] Stage 5 reviewed and Stage 6 approved.
- [x] [Stage 6 shared OCR adapter, downstream checks and UI audit](myna-ocr-adapter.md).
- [x] Stage 6 reviewed and Stage 7 approved.
- [x] [Stage 7 deployment assessment and implementation proposal](myna-ocr-deployment.md).
- [ ] **Human review of the Stage 7 recommendation and release blockers.**

| Date | Decision | Reason |
| --- | --- | --- |
| 2026-12-18 | Use Git `v1.0.0` and the immutable 1.0.0 model snapshot for first comparisons. | Stable behavior and a complete reference arm before reducing dependencies or models. |
| 2026-12-18 | Begin evaluation as an isolated Python process once approved. | The CLI prepares useful smoke outputs. The converter iterator allows bounded progress and diagnostics for longer jobs. |
| 2026-12-18 | Test the existing HTML importer before exploring PDF integration. | Reflow and translation can be evaluated through supported entry points. Mixed-page PDF selection has a separate viewer boundary. |
| 2026-12-18 | Held at the Stage 0 review gate. | Waited for approval to measure the isolated runtime. |
| 2026-12-18 | Completed Stage 1 and submitted it for review. | Fallback and native matched on the smoke fixture. Use fallback for the initial corpus to avoid compiling helpers on each test host. |
| 2026-12-18 | Froze the Stage 2 fixture manifest and fallback configuration. | Keep controlled pairs, actual historical and phone samples, and input failures separately identifiable before measuring quality. |
| 2026-12-18 | Completed Stage 3 and proposed a constrained derived-HTML prototype for review. | Hybrid recovery and reconstructed lists/tables showed value. Incorrect column order, Arabic recognition and a changed table time limit broad adoption. |
| 2026-12-18 | Completed the Stage 4 prototype and held at its human review gate. | Five reading copies round-tripped through the normal HTML importer and reached their source previews in the reader. |
| 2026-12-18 | Ran the six Stage 5 translations and held at the review gate. | Review the translation gains and critical errors before validating the OCR adapter and planning deployment. |
| 2026-12-18 | Integrated the app OCR boundary and validated Myna through Find, Library search and TTS targeting. | Keep Tesseract as default. Review the verified hybrid gain, limits and OCR UI changes before Stage 7. |
| 2026-12-18 | Recommended one optional Linux CPU runtime pack, subject to release approval. | The existing pack pattern and upstream fallback preserve the measured hybrid gain with the smallest platform and maintenance scope. |

## Stage 1 results

**Decision for review.** The standalone runner is reproducible on the tested
Linux host with the full pinned snapshot. Use the fallback as the reference
arm for Stage 2. Keep the compiled helpers available for follow-up performance
checks. They improved warm conversion in this smoke test, while all-page elapsed
times overlapped and peak RSS increased.

### Setup and scope

The [standalone harness](../experiments/myna-ocr/README.md) installs from 12
hash-pinned PyPI wheels and verifies SHA-256 for all 46 model runtime files.
The 61 files shipped under `myna_ocr/` in the installed wheel matched the upstream
`v1.0.0` Git tag byte for byte before compiling any helpers. Installed wheels
from the local wheelhouse with `--no-index --require-hashes` in a fresh Linux
network namespace. Ran every timed conversion in its own fresh network namespace.
Inspection showed only loopback and an empty IPv4 route table. A separate socket
probe returned `ENETUNREACH` for a TEST-NET address in the isolated namespace.
Inference used only local artifacts.

Test host was CachyOS Linux x86-64, kernel 7.3.9, glibc 2.44, Intel Core Ultra 5
325, 8 logical CPUs and roughly 23 GiB system RAM. The runtime was CPython
3.12.14 with one ORT thread per session and OMP/OpenBLAS thread counts set to
one. The [wheel lock](../experiments/myna-ocr/requirements-linux-x86_64-py312.txt)
records the dependency versions. GCC 16.2.1 built 13 C helpers against the
pinned pypdfium2 wheel. The worker observed 12 helper libraries mapped in
native runs and zero in fallback runs. `libgtnb.so` did not load on these pages.

The six-page smoke PDF repeats three pages in this order.

| Page type | Fixture and observation |
| --- | --- |
| Native text | [Papercut's column fixture](../scripts/fixtures/pdf/extraction-inline-columns.pdf), SHA-256 `8dc8c66f00e035339bc0fd3c2863a34c81c050ee2a5ecc625499627b5fa38248`. Myna classified the two columns as a table and emitted row-wise cells. The [existing extraction check](../scripts/pdf/__tests__/check-pdf-extraction.mjs) expects the left column before the right. Include this case when grading structure and order. |
| Image only | [East Pier Scan](fixtures/screenshots/East%20Pier%20Scan.pdf), SHA-256 `e60149c995791337f822ff30949001b18fe48e479ab18d44bfb18b6c32ad6543`. OCR produced headings and paragraphs. The formatted output includes `east pier The water` where sentence punctuation should separate the clauses. |
| Mixed | A copy of the column fixture with two authored lines embedded as a JPEG below the native text. Both lines were recognized, including `Delivery reference FP 2048`. JSON identifies those lines as OCR and retains the surrounding native lines. |

The [generator](../experiments/myna-ocr/make_smoke_pdf.py) reuses repository fixtures
and adds only synthetic text and an embedded raster. The measured PDF had SHA-256
`a6a3281d93700498329912ff95470ef0118a47cafa3e79a8243e082d891b4028`. PDFium supplies
a new creation timestamp and trailer ID when regenerating the fixture. The
measured source file retained the same hash before and after every run.

### Performance and parity

Ran three sequential trials per mode with a fresh worker each time. The middle
trial ran native first. The first native page includes startup and initializes
native PDF extraction and layout. The first scan also exercises OCR startup.
Pages 4–6 repeat the first three inputs with loaded models. Cold means a new
process. The OS file cache was left warm. Times below are medians, with observed
ranges where shown. Warm pages/s measures only the three warm conversions.
Worker time includes preflight, imports, model initialization and file outputs
but excludes the parent process's source and model hashing.

| Measure | Fallback | Native helpers |
| --- | ---: | ---: |
| Model initialization | 0.553 s | 0.613 s |
| Worker start through first native page | 0.696 s | 0.755 s |
| Worker start through first scanned page | 0.904 s | 0.936 s |
| Warm native page | 34.3 ms | 31.9 ms |
| Warm scanned page | 204.7 ms | 174.4 ms |
| Warm mixed page | 60.1 ms | 53.7 ms |
| Warm throughput across the three page types | 10.08 pages/s | 11.52 pages/s |
| Six-page worker total | 1.287 s (1.286–1.317) | 1.276 s (1.265–1.331) |
| Six-page throughput including startup | 4.66 pages/s | 4.70 pages/s |
| Worker peak RSS | 367.9 MiB (367.6–368.0) | 385.5 MiB (385.3–385.6) |

The warm scanned page took about 15% less time with native helpers, and native
peak RSS was about 18 MiB higher. All 18 paired pages matched byte for byte in
both raw JSON and HTML. The same output bytes also matched across independent
repeats. Timing and diagnostic metadata are stored separately. This comparison
exercised native text, scans and hybrid recovery on a single CPU. It leaves
math, other scripts, large PDFs and other hardware for later work.

### Failure checks and artifacts

- The real pipeline reported a blank page for review, a deliberate one-page
  limit with pages 1–5 unprocessed, a 9-million-pixel preflight rejection, a
  malformed-PDF format error and a worker timeout. Source hashes matched in
  each case.
- Three [bookkeeping tests](../experiments/myna-ocr/test_run.py) passed. They cover
  wrong/missing/extra model files, timeout and SIGTERM during an incomplete
  conversion, and retention of completed page files.
- A separate execution of the documented benchmark commands regenerated the
  fixture and reproduced all page JSON and HTML bytes. Papercut's PDF
  extraction smoke and 16 targeted PDF/OCR tests also passed.
- On this host, the ignored directory `.cache/myna-ocr/stage1/` contains the
  measured `smoke.pdf`, manifests under `fallback-1` through `fallback-3` and
  `native-1` through `native-3`, and raw page JSON and HTML. For the mixed
  example, open `fallback-1/page-0003/page.html` and `page.json` in the same
  directory. Use the [setup and reproduction commands](../experiments/myna-ocr/README.md)
  to regenerate them.

**Stage 1 review.** The smoke established offline execution and measured this
workload. The Stage 2 approval selected the fallback runtime. Recognition
quality, reader import, long-document stress and production portability remain
open.

## Stage 2 corpus and verification

The [fixture manifest](../experiments/myna-ocr/fixtures/manifest.json) pins
**25 PDF inputs, 30 pages and four generated references**. The page count
includes the password control after opening it with the known fixture password.
The truncated input has no valid pages. The
[ground truth](../experiments/myna-ocr/fixtures/ground-truth.json) records
page-local text, block order, table spans, language, Arabic marks and note
links. Three generated HTML files cover English structure and the Spanish
and French translation cases. Selected synthetic cases include region boxes.
The short translation notices use authored dates, numbers, names and negation
so the HTML and the native and raster PDFs share exactly the same reference.

The [coverage and attribution guide](../experiments/myna-ocr/fixtures/README.md)
distinguishes deterministic regression controls from three real acceptance
samples. One is a cropped iPhone 5 photo of a 1745 title page under CC BY-SA
4.0. The other two are public-domain English and Arabic historical material.
The Arabic archival excerpt is a calligraphic fragment with base-letter gold.
The Arabic book-style pairs are authored. Controlled simulated phone
degradation covers skew, shadow and noise. Real phone results will describe
the selected title crop.

Used the [pinned fixture environment](../experiments/myna-ocr/fixtures/requirements-linux-x86_64-py312.txt)
to build in an isolated Linux network namespace and replay the build in a new
directory. All 25 PDFs and four references matched their SHA-256 entries and
reproduced byte for byte. PDFium confirmed the fixture page counts, embedded
content, 90° rotation, empty page, malformed error and password error.
The misleading layer and corrupted Unicode map change text extraction while
leaving the respective rendered pixels identical to the controls. The
Unicode fixture's native gold includes an emoji that can display as a fallback
question mark. Its gold specifies the raster exclusions.

After freezing the corpus, the Stage 1 runner opened two clean Arabic pages
and one mixed native/raster page offline with no native helpers loaded. All
three completed with matching source checksums. This was an ingestion check.
The generated corpus is available locally under
`.cache/myna-ocr/corpus-stage2/`. The [build commands](../experiments/myna-ocr/fixtures/README.md#build-and-verify)
reproduce it from the tracked manifest without storing large binaries in Git.

**Stage 2 review.** The frozen corpus was approved for the Stage 3 benchmark.

## Stage 3 decision

The [Stage 3 benchmark report](myna-ocr-benchmark.md) contains the paired
scores, raw-output checks, timing, memory and recommendation. The strongest
next experiment is a derived HTML reading copy for hybrid and scan-heavy PDFs
under human review. Stage 4 proceeded with that scope after approval.

## Stage 4 decision

The [reading-copy report](myna-ocr-reading-copies.md) covers the rendered
examples, provenance, sanitizer round trip and portable review bundle.
Stage 5 proceeded after approval.

## Stage 5 decision

The [paired translation report](myna-ocr-translation.md) separates
reconstruction errors from errors introduced by the translation model. The
[OCR integration proposal](myna-ocr-integration.md) describes a shared
recognition workflow and a single place to manage OCR models. Stage 6
proceeded after approval.

## Stage 6 decision

The [adapter report](myna-ocr-adapter.md) records the shared recognition
path, native Library checks and OCR wording and layout audit. Stage 7
proceeded after approval.

## Stage 7 decision

The [deployment assessment](myna-ocr-deployment.md) recommends an optional
Linux x86-64 CPU pack and records runtime measurements, release conditions
and the experiment cleanup. Production implementation is pending review.
