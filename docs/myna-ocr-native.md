# Native Myna OCR review

Papercut uses one native Myna engine in desktop and mobile builds that include
ONNX Runtime. **Manage Models → OCR** offers Myna as an optional model.
Tesseract remains the built-in default, including for automatic scan OCR.
The [Stage 7 assessment](myna-ocr-deployment.md) records the earlier desktop
pilot and provenance review.

## Using Myna

1. Open **Manage Models → OCR** and download Myna.
2. In a Library PDF, open **Text Recognition** and select **Myna** as the
   recognition engine. Myna routes scripts automatically.
3. Run recognition and use **Export HTML** to save a reading copy. That same
   job publishes the ordered text and source boxes used by Find, Library
   search, and text-to-speech.

The [model file inventory](../src-tauri/src/document_uploads/pdf/myna/model-files.txt)
pins 17 ONNX and vocabulary files totalling 24,492,000 bytes (23.36 MiB).
Downloads go directly to the pinned upstream Hugging Face snapshot. The
installer verifies each file’s byte count and SHA-256 before publishing
the model and runs a local detector and graph-load check. The app verifies
the model files again when a recognition job starts. Model removal preserves
PDFs, accepted text, and their reading layouts. An interrupted job retains
its selected engine when resumed.

## Verified boundary

The [native PDF module](../src-tauri/src/document_uploads/pdf/myna.rs) uses
Papercut’s existing ONNX Runtime. It runs the pinned LineNet2 detector,
normalizes grayscale crops, and invokes the applicable script reader graphs.
Python is used for the reference run. The parity tests also check the two
additional upstream reader graphs that the app does not download.

The inputs come from the frozen Stage 3 raster captures for English operations,
mixed Arabic and English, and hybrid cargo. The Python fallback verifies
the model hashes and raster hashes before generating detector inputs,
geometry, crops, and expected reader output. The test compares map values,
line geometry and scores, crop pixels, and emitted classes and positions.
This isolates the inference and crop algorithms so future full-page comparisons
can identify whether a difference starts before or after recognition.

On Linux x86-64, the raw detector maps matched on all three pages. The
detector returned the same 33 lines with a maximum centre difference of
0.000004 pixels at the detector scale. Normalized strips matched, and the
largest resized-crop difference was 0.00000024 on a 0–1 scale. All eight
readers matched all 1,235 emitted class IDs and positions. Maximum
confidence difference was 0.000044. These checks used three reference line
strips and exclude full-page text quality.

An earlier isolation check type-checked the Rust recognition and ORT calls
for Windows x64, macOS arm64, Android arm64, and iOS arm64. See the package
checks below for app-level validation.

### Reproduce on Linux

Use the [locked fallback interpreter and pinned models](../experiments/myna-ocr/README.md)
and the [frozen Stage 3 raster capture](../experiments/myna-ocr/benchmark/README.md).
Set `myna_python` to the environment’s Python executable. Use the existing
Papercut Linux x86-64 ONNX Runtime directory for `myna_library`.

```bash
mkdir -p .cache/myna-ocr/native
myna_reference=$(mktemp -d "$PWD/.cache/myna-ocr/native/reference.XXXXXX")/tensors
myna_models="$PWD/.cache/myna-ocr/models"
myna_library="$PWD/src-tauri/tts/runtime/linux-x64-shared-libs-2.0.1"
unshare --user --map-root-user --net "$myna_python" experiments/myna-ocr/native_parity.py \
  --models "$myna_models" --stage3 .cache/myna-ocr/stage3 --out "$myna_reference"

unshare --user --map-root-user --net env LD_LIBRARY_PATH="$myna_library" \
  PAPERCUT_MYNA_MODELS="$myna_models" PAPERCUT_MYNA_REFERENCE="$myna_reference" \
  cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --offline \
  --features myna-ocr-dynamic document_uploads::pdf::myna -- --include-ignored --nocapture
```

## Model payload review

A separate Python fallback run disabled the Latin and W-script lexicons
with `MYNA_LEX=0 MYNA_LEXW=0` while retaining all other inputs. On 29
readable or control PDF pages, ordered text and HTML matched the full profile
on 26. On the other three, the mixed Arabic reading changed, a Spanish
footnote marker went from `[1]` to `[I]`, and a historical English heading
lost the hyphen in `FORTY-TWO`. The hybrid cargo output matched. The result
supports evaluating a lexicon-free candidate, with the three changed pages
included in its review. It does not establish equivalent quality across
languages.

The release needs a pinned and reviewed asset inventory, including the
upstream vocabulary, language data and attribution. The decision on
lexicon redistribution or omission affects both the model download and
how native parity should be judged. See the
[Stage 7 provenance review](myna-ocr-deployment.md#upstream-and-redistribution-review).
On mobile, package the engine in the app and deliver a reviewed model
payload through Manage Models. The existing ONNX Runtime dependency does
not itself validate Myna on Android or iOS hardware.

## Full-PDF comparison

The native candidate now detects and orients full page rasters, chooses a
script reader, decodes its text, and combines image reads with the native
PDF.js text layer. It emits page-ordered lines with source geometry.
The full-PDF comparison ran offline on all 29 readable or control pages.
It used the saved PDF.js rasters for 23 pages and PDFium rasters for the
six remaining controls after the fresh Chromium capture failed to start.
PDF.js supplied the frozen native text layers for all pages.

| Measure | Initial native | Arabic and visibility pass | Current native | Pinned Python |
| --- | --- | --- | --- | --- |
| Pages completed | 29 of 29 | 29 of 29 | 29 of 29 | 29 of 29 |
| Exact normalized ordered-text matches with Python | 8 of 29 | 9 of 29 | 9 of 29 | Reference |
| Pooled character error against frozen gold | 12.54% | 5.94% | 4.90% | 13.56% |
| Arabic fixtures, including the historical Basmala | 440 edits / 877 chars | 233 / 877 | 233 / 877 | 241 / 877 |
| Misleading invisible text fixture | 200 edits / 387 chars | 17 / 387 | 9 / 387 | 54 / 387 |

The native candidate uses Myna’s font-box refiner and its two script routers
before retrying uncertain reads. It recovered the Arabic control exactly.
Both engines missed the historical Basmala. The mixed Arabic and English
fixture still had 50 character edits against gold. The hybrid cargo reference
and its visible native text were recovered together. The rotated scan retained
its full table grid and contents after orientation.

The rerun used PDF.js paint operators from all original PDFs, including the
six PDFium raster controls, to detect invisible text. The misleading layer
is discarded and the visible bulletin is recovered by OCR. Pages mixing
visible and invisible text runs also take the raster path until the extracted
runs can be matched individually to the paint operators.

Use the [Stage 3 instructions](../experiments/myna-ocr/benchmark/README.md)
to recreate the pinned Python PDF results. Then run the page comparison.
Set `myna_python` and `myna_library` as in the line parity instructions.

```bash
myna_capture=$(mktemp -d "$PWD/.cache/myna-ocr/pdf-parity.XXXXXX")
myna_stage3="$PWD/.cache/myna-ocr/stage3"
myna_corpus="$PWD/.cache/myna-ocr/corpus-stage2"
unshare --user --map-root-user --net "$myna_python" \
  experiments/myna-ocr/benchmark/native_pages.py "$myna_capture" "$myna_stage3" --corpus "$myna_corpus"
unshare --user --map-root-user --net node \
  experiments/myna-ocr/benchmark/native_visibility.mjs "$myna_capture" "$myna_corpus"
unshare --user --map-root-user --net env LD_LIBRARY_PATH="$myna_library" \
  PAPERCUT_MYNA_MODELS="$PWD/.cache/myna-ocr/models" PAPERCUT_MYNA_PDF_CAPTURE="$myna_capture" \
  PAPERCUT_MYNA_PDF_CORPUS="$myna_corpus" \
  cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --offline \
  --features myna-ocr-dynamic recognize_full_corpus_pdfs -- --ignored --nocapture
"$myna_python" experiments/myna-ocr/benchmark/native_pages.py "$myna_capture" "$myna_stage3"
```

On a machine where Chromium starts, the Stage 3 browser runner also accepts
`--pdf-parity` for an all-PDF.js capture.

## What a PDF user can export

After OCR, **Text Recognition → Export HTML** saves a ZIP with an offline
`reading.html` and the unchanged `original.pdf`. The reading copy links
each page to its source. It reads the committed Library text, so even an
interrupted retry leaves its export consistent. The HTML includes a warning
for partial recognition and marks pages with no recognized text.

The [document export module](../src-tauri/src/document_export/mod.rs) owns
ZIP and file-destination handling. Translation uses the same writer and
Library Transfer uses the same local/Android file commit. iOS hands the
completed archive to the existing system picker. Tesseract and older OCR
layers use plain reflowed text. Myna commits typed reading layout in the same
SQLite transaction as the document’s search text.

The native test harness sends its structured layouts through the same PDF
writer. The layout pass finds column gutters, distinguishes subheadings,
and crops figures from the page raster when it finds a numbered caption
under a clear block of artwork. It also produces paragraphs, bullet lists,
simple tables, and numbered footnotes. The corpus run produced 23 ZIP files
for 29 pages. Every archive included the checksum-identical original PDF
and valid source-page and internal links. Open `reading.html`
after extracting the ZIP to inspect the reading copy alongside its source.
The harness writes examples under `"$myna_capture/structured"`.

| Frozen layout checks | Current native | Pinned Python |
| --- | --- | --- |
| Exact table grids | 9 of 9 | 8 of 9 |
| Tables with exact contents | 7 of 9 | 7 of 9 |
| Spurious tables | 0 | 1 |
| Exact lists | 4 of 5 | 5 of 5 |
| Exact first-level headings | 13 of 20 | 13 of 20 |
| Exact subheadings | 3 of 3 | 3 of 3 |
| Recovered figures and captions | 2 of 2 | 0 of 2 |
| Linked footnotes | 4 | 0 |

The academic fixture reads both Methods paragraphs before the Results
subheading and preserves the complete text of both columns. Figure crops
link to the original page, and their adjacent captions remain selectable.
Floating, uncaptioned and rotated figures fall back to the source PDF.
The simulated phone scan’s slanted table pushed cells into the wrong rows.
The native job now levels layout coordinates when long detected lines agree
on a page-wide tilt. Recognition crops and source-page coordinates are
preserved. The row check allows a little more vertical drift only on deskewed
pages. The phone fixture returned from 22 to 8 character edits out of 387,
matched all 10 table cells and their spans, and brought pooled character error
down from 5.12% to 4.90%. See the [Stage 4 examples](myna-ocr-reading-copies.md)
for the earlier prototype.

## Package checks

The Linux amd64 debug Debian package and Android arm64 debug APK both include
Manage Models, Myna’s recognition and install commands, and the shared HTML
export command. The Android APK built with NDK r30 and passed APK Signature
Scheme v2 verification. It bundles its arm64 ONNX Runtime. Myna’s weights
are an on-demand download in both builds. On Linux, a disposable packaged
app started offline with a verified local model, showed Tesseract as the
default, recognized both pages of the operations scan with Myna, and saved
a structured ZIP through the native picker. The ZIP contained the same
source PDF, the table, the figure and its caption, and links to both pages.

A separate Linux packaged run began with an empty OCR model cache. The
Manage Models download fetched all 17 pinned files from Hugging Face. Their
checksums and total size matched the inventory. The same app recognized the
operations scan and saved a structured ZIP with both source-page links.

The offline command test stages the pinned model in a disposable app
profile, runs Myna on the hybrid cargo fixture through the normal Tauri
commands, finalizes the Library entry, and removes the model. The committed
text and reading layout remain available after removal. A separate
regression verifies that an uncommitted retry leaves the accepted export
snapshot intact. Android device execution and Windows, macOS and iOS
packaged tests still require those platforms.

## Review gate

Review the column and figure reading copies, including the text-only fallback
for pages without a recognized layout. Historical Arabic calligraphy and
mixed-visibility page replacement remain quality limits. Validate whole-app
peak memory and interrupted download and recognition on supported devices.
Review upstream notices and platform acceptance before releasing the optional
download.

The active experiment tree keeps the corpus manifest, ground truth, checksums,
Python reference, benchmark and reading-copy/translation generators. The
one-off Stage 4–6 browser shells, shadow-checkout importer and review ZIP
scripts are available with their documentation in the
[Stage 7 review commit](https://github.com/muhannadnouri/papercut.io/tree/b3d5dc0575eca791ae31b7e1402d7d4f53c339e5/experiments/myna-ocr).
