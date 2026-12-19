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

The [frozen corpus](../experiments/myna-ocr/fixtures/README.md) has 25 PDFs,
29 readable or control pages, one password-protected page, and a malformed
input. The [manifest](../experiments/myna-ocr/fixtures/manifest.json) records
source provenance, licenses and SHA-256. The [gold data](../experiments/myna-ocr/fixtures/ground-truth.json)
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
the shipping model inventory. Reproduce with the pinned Python environment
and the [layout probe](../experiments/myna-ocr/benchmark/layout_probe.py):

```bash
"$myna_python" experiments/myna-ocr/benchmark/layout_probe.py \
  "$myna_capture" "$myna_models" "$myna_capture/layout-probe.json"
```

## Reading copies and translation

The [review prototype](../experiments/myna-ocr/reading-copy/README.md) paired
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
[Translation reproduction](../experiments/myna-ocr/translation/README.md).

The reader acceptance exercise followed OCR hits through Find and Library
search into PDF highlights and TTS. It covered hybrid image text, the second
page of an operations scan, a 90° page, mixed Latin/Arabic, and the Tesseract
control. Current integration uses the same commit for OCR-derived geometry,
search, narration, and export.

## Reproduce

Run from the repository root on Linux x86-64. Prepare the [pinned Python
worker and models](../experiments/myna-ocr/README.md), build the
[frozen corpus](../experiments/myna-ocr/fixtures/README.md), and run the
[browser, projector and Python comparisons](../experiments/myna-ocr/benchmark/README.md).
Use the `myna_stage3` directory reported by that run in the following recipe.
The reference and capture directories can be reused for score-only reruns.

```bash
myna_cache="$PWD/.cache/myna-ocr"
myna_python="$myna_cache/repro/venv/bin/python"
myna_models="$myna_cache/repro/models"
myna_corpus="$myna_cache/corpus"
myna_library="$PWD/src-tauri/tts/runtime/linux-x64-shared-libs-2.0.1"
myna_reference=$(mktemp -d "$myna_cache/reference.XXXXXX")/tensors
myna_capture=$(mktemp -d "$myna_cache/capture.XXXXXX")

unshare --user --map-root-user --net "$myna_python" experiments/myna-ocr/native_parity.py \
  --models "$myna_models" --stage3 "$myna_stage3" --out "$myna_reference"
unshare --user --map-root-user --net env LD_LIBRARY_PATH="$myna_library" \
  PAPERCUT_MYNA_MODELS="$myna_models" PAPERCUT_MYNA_REFERENCE="$myna_reference" \
  cargo test --lib --manifest-path src-tauri/Cargo.toml --locked --offline \
  --features myna-ocr-dynamic matches_python_detector_and_all_line_readers -- --ignored

"$myna_python" experiments/myna-ocr/benchmark/native_pages.py \
  "$myna_capture" "$myna_stage3" --corpus "$myna_corpus"
node experiments/myna-ocr/benchmark/native_visibility.mjs "$myna_capture" "$myna_corpus"
unshare --user --map-root-user --net env LD_LIBRARY_PATH="$myna_library" \
  PAPERCUT_MYNA_MODELS="$myna_models" PAPERCUT_MYNA_PDF_CAPTURE="$myna_capture" \
  PAPERCUT_MYNA_PDF_CORPUS="$myna_corpus" \
  cargo test --lib --manifest-path src-tauri/Cargo.toml --locked --offline \
  --features myna-ocr-dynamic recognize_full_corpus_pdfs -- --ignored
"$myna_python" experiments/myna-ocr/benchmark/native_pages.py "$myna_capture" "$myna_stage3"
```

The native archive scorer checks the original PDF hash, page links, global
anchors, heading rank, ordered list contents, table grids, and figure-caption
pairs. The [stage reports at the prior review commit](https://github.com/muhannadnouri/papercut.io/tree/67e3369e073049bf2da9f2058df5910a9cc64ddf/docs)
preserve the original measurements and stage-by-stage decisions.
