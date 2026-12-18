# Native Myna OCR review

Papercut’s target is a single local Myna engine across Linux, Windows, macOS,
Android, and iOS/iPadOS. The desktop pilot proposal in the
[Stage 7 assessment](myna-ocr-deployment.md) is historical. Manage Models
now has an OCR section on those app platforms. It identifies Tesseract as
built in and the default. The native Myna work is opt-in for parity testing
while the full page engine and installable model are under development.

## Verified boundary

The [native PDF module](../src-tauri/src/document_uploads/pdf/myna.rs) uses
Papercut’s existing ONNX Runtime initialization. It runs the pinned
LineNet2 detector, decodes line geometry, straightens and normalizes grayscale
line crops, and calls the eight script and handwriting reader graphs. It
collapses repeat and blank frames while retaining class coordinates and
confidence for the next decoding step. Only the test references use Python.
The ordinary app build has no Myna runtime dependency.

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

The same Rust module type-checked in isolation for Windows x64, macOS
arm64, Android arm64, and iOS arm64. This checks the native Rust and ORT
API surface. Package startup and on-device inference still need verification.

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

| Measure | Previous native | Current native | Pinned Python |
| --- | --- | --- | --- |
| Pages completed | 29 of 29 | 29 of 29 | 29 of 29 |
| Exact normalized ordered-text matches with Python | 8 of 29 | 9 of 29 | Reference |
| Pooled character error against frozen gold | 12.54% | 5.94% | 13.56% |
| Arabic fixtures, including the historical Basmala | 440 edits / 877 chars | 233 / 877 | 241 / 877 |
| Misleading invisible text fixture | 200 edits / 387 chars | 17 / 387 | 54 / 387 |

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
completed archive to the existing system picker. The current PDF copy uses
page text.

The native test harness sends its structured layouts through the same PDF
writer. It derives reading order, headings, paragraphs, bullet lists, simple
tables, and numbered footnotes from line geometry. It produced 23 ZIP files
for 29 pages. Every archive included the checksum-identical original PDF,
valid per-page source links, and valid internal links. Open `reading.html`
after extracting the ZIP to inspect the reading copy alongside its source.
The harness writes examples under `"$myna_capture/structured"`.

| Frozen layout checks | Current native | Pinned Python |
| --- | --- | --- |
| Exact table grids | 8 of 9 | 8 of 9 |
| Tables with exact contents | 6 of 9 | 7 of 9 |
| Spurious tables | 0 | 1 |
| Exact lists | 4 of 5 | 5 of 5 |
| Exact first-level headings | 13 of 20 | 13 of 20 |
| Exact subheadings | 0 of 3 | 3 of 3 |
| Linked footnotes | 4 | 0 |

Figure and caption reconstruction remains open in both engines. Structured
Myna export currently runs in the parity harness. See the
[Stage 4 examples](myna-ocr-reading-copies.md) for the earlier prototype.

## Package checks

The Linux amd64 debug Debian package built and started with a disposable
profile. The final archive contains the exact compiled export UI and its
native command. The Android arm64 debug APK built with the pinned r30 NDK,
verified with APK Signature Scheme v2, and contains the corresponding UI
and command. No Android test device was connected. Windows, macOS and iOS
package execution still needs those platforms.

These packages exercise the app’s export path with Tesseract as the default.
Myna inference stays in the parity harness. Automated tests covered
snapshot isolation, page links, HTML escaping, translation archive
regressions and preservation of an existing local export after a failed write.

## Review gate

Review the remaining Arabic and layout misses, the raster fallback on
mixed-visibility pages, and the structured ZIP examples before connecting
Myna to job finalization and exposing a download.
Exercise installation, interruption, retry and
removal after the model profile is chosen. Validate quality and whole-app
peak memory on desktop and supported low-memory mobile devices before
enabling the choice. iOS, Android and store-specific distribution require
their normal packaged acceptance.

The active experiment tree keeps the corpus manifest, ground truth, checksums,
Python reference, benchmark and reading-copy/translation generators. The
one-off Stage 4–6 browser shells, shadow-checkout importer and review ZIP
scripts are available with their documentation in the
[Stage 7 review commit](https://github.com/muhannadnouri/papercut.io/tree/b3d5dc0575eca791ae31b7e1402d7d4f53c339e5/experiments/myna-ocr).
