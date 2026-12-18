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

## What a PDF user can export

Today, a normal recognition job writes the PDF text layer for Find,
Library search, selection, and text-to-speech. There is no PDF OCR HTML
export. The upstream Python worker and the Stage 4 prototype can produce
HTML for review. The prototype generated a reflowable reading copy with
source links, coverage warnings, and a verified original. The app’s text
layer does not retain the block structure required to recreate that copy.
[Stage 4 examples](myna-ocr-reading-copies.md).

The product design is to make **Create Reading Copy** an explicit action
after a successful Myna job with usable layout. The copy can offer **Export
HTML**. A portable source-linked export needs relative source links and a
way to include the source PDF with the copy. Reuse the existing HTML import
and sanitization and the [desktop and mobile file export paths](../src-tauri/src/translation/export_pair.rs).
Incomplete pages must remain visible in the copy and its export.

## Review gate

Real PDFs still need native input preparation, routing and logical decoding,
hybrid-region reconciliation, and reading order. Compare complete pages
against the pinned Python worker before connecting Myna to job finalization
and exposing a download. Exercise installation, interruption, retry and
removal after the model profile is chosen. Validate quality and whole-app
peak memory on desktop and supported low-memory mobile devices before
enabling the choice. iOS, Android and store-specific distribution require
their normal packaged acceptance.

The active experiment tree keeps the corpus manifest, ground truth, checksums,
Python reference, benchmark and reading-copy/translation generators. The
one-off Stage 4–6 browser shells, shadow-checkout importer and review ZIP
scripts are available with their documentation in the
[Stage 7 review commit](https://github.com/muhannadnouri/papercut.io/tree/b3d5dc0575eca791ae31b7e1402d7d4f53c339e5/experiments/myna-ocr).
