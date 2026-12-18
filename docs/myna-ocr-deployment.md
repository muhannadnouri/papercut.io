# Myna Stage 7 deployment assessment

2026-12-18 · `task/myna-ocr-document-reconstruction`

The [native Myna review](myna-ocr-native.md) tracks the subsequent decision
to target desktop and mobile with one app engine. This assessment records
the original desktop pilot and the evidence behind it.

**Use Myna selectively. Keep Tesseract as Papercut’s built-in default.**
The lowest-maintenance release candidate is one optional Linux x86-64 CPU
pack with a pinned upstream Myna worker, its interpreter and model data.
Papercut already supports an on-demand Linux CPU pack for SILMA. Reuse the
install and verification pattern and feed Myna through the Stage 6 OCR
adapter. A production dependency and redistribution need separate approval.
[SILMA pack precedent](../src-tauri/tts/silma-runtime-packs.json) ·
[Shared OCR adapter](myna-ocr-adapter.md).

Myna produced lower character error on 19 of 23 matched pages. On this
corpus its pooled character error was 14.44%, compared with 32.47% for
Papercut’s shipping Tesseract settings. Tesseract had slightly lower
character error on clean English scans. Myna missed the clean Arabic target
and had reading-order and numeric errors. Its strongest measured use is
recovering image-backed text on a page that already has native text, or
making a source-linked reading copy of a difficult scan. Translation inherits
recognition errors and can introduce its own. The first optional release
should expose searchable text for PDFs. A reading-copy action can be reviewed
separately. [OCR and layout results](myna-ocr-benchmark.md) ·
[Translation results](myna-ocr-translation.md).

## Deployment routes

| Route | Evidence and maintenance cost | Decision |
| --- | --- | --- |
| Self-contained desktop CPU pack | Preserves the measured Myna pipeline and existing OCR adapter. Papercut would build a pinned interpreter and wheels as one separately installable pack. No system Python setup at install or runtime. Each platform adds a wheel and binary qualification matrix. | First candidate on Linux x86-64 |
| System Python and pip | Already works for reproducible research. User environments, dependency installation, and native-library compatibility would become support issues. | Developer workflow |
| Optional upstream C helpers | All 18 Stage 1 paired pages matched fallback output. Warm scan conversion went from 205 to 174 ms and peak RSS rose from 368 to 386 MiB. The helper toolchain adds builds and ABI checks. | Use fallback initially |
| Existing Papercut ONNX Runtime | The shipped-format Linux ORT 1.28.2 library initialized all 21 graphs through the app’s pinned Rust bindings. That includes all eight readers with `com.microsoft::Attention`. An ORT session leaves PDFium extraction, crop generation, routing, lexicons, bidi, geometry, and layout to the caller. | Keep for a future port if deployment evidence warrants it |
| Full Rust implementation | Could share Papercut’s ORT environment and avoid a second interpreter. It would require recreating or binding the upstream preprocessing and layout pipeline and maintaining parity across releases. | Defer |
| WebView/WebAssembly or WebGPU | ORT Web offers CPU WASM and a subset of kernels on GPU providers. The exact contrib graphs, threading, memory and offline asset loading would need validation on the shipped WebViews. The preprocessing and layout pipeline would still need a browser implementation. | Defer |
| Windows and macOS sidecars | Add per-architecture builds, dependency resolution, clean-installer tests, and signing. Windows needs a clean VM test for native dependencies and pack startup. macOS needs a signed and notarized worker plus dependent-library tests under Gatekeeper. | Expand after Linux acceptance |
| Android and F-Droid | Papercut already has a source-build and signing recipe. Python wheels and a downloaded executable would add a different native build and review path. A later candidate would bundle a validated native runtime and assess separately downloaded model data with F-Droid. | Keep Myna outside mobile scope |
| iOS | A native in-bundle implementation and separately reviewed model data would need graph parity, device memory and App Review validation. Apple’s code-download rules make the desktop runtime pack unsuitable. | Keep Myna outside mobile scope |

[Tauri sidecar targets](https://v2.tauri.app/develop/sidecar/) ·
[ORT Web provider coverage](https://onnxruntime.ai/docs/tutorials/web/) ·
[ORT contrib operators](https://onnxruntime.ai/docs/reference/operators/ContribOperators.html) ·
[Apple notarization](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution) ·
[App Review guidelines §2.5](https://developer.apple.com/app-store/review/guidelines/#software-requirements) ·
[F-Droid inclusion policy](https://f-droid.org/docs/Inclusion_Policy/) ·
[Papercut’s Android source-build guide](android-production-packaging.md).

## Linux measurements

The model snapshot `cb972d4a26b23913321752586b580e673c678feb` has 46
verified runtime files. The table separates measurements from installer
estimates.

| What was counted | Bytes | MiB |
| --- | ---: | ---: |
| Full model files after extraction | 71,002,044 | 67.71 |
| Model files in a test tar.bz2 stream | 53,646,665 | 51.16 |
| Twelve pinned CPython 3.12 wheels | 118,186,548 | 112.71 |
| Compressed model plus wheels | 171,833,213 | 163.87 |
| Installed fallback Python dependencies plus model | 408,202,767 | 389.29 |

The last two rows are planning figures. The download sum uses the compressed
model and wheel files. The installed sum uses measured `site-packages` and
model bytes. Both exclude the interpreter, the release wrapper and its
packaging and notices. Measure the actual artifact, installed footprint and
peak temporary disk use before displaying a size in Manage Models. The pinned
ORT and OpenCV wheels use a manylinux glibc 2.28 floor. The packaged
interpreter and any additional libraries must meet the selected distro
baseline as well.

The CPU was an Intel Core Ultra 5 325 on Linux x86-64, with one inference
thread and no optional C helpers. Stage 3 observed up to 541 MiB worker RSS
on the matched-raster corpus. Those figures exclude the WebView and other app
processes. The oldest supported CPU, complete application RSS and behavior
under memory pressure need clean-machine measurements.
[Pinned wheels](../experiments/myna-ocr/requirements-linux-x86_64-py312.txt) ·
[Paired runtime measurements](myna-ocr-benchmark.md#runtime-and-resource-measurements).

The long-document probe alternated the two frozen operations scan pages.
It measured the offline upstream worker with the existing harness, including
JSON and HTML output. It did not exercise a packaged app or measure quality
on heterogeneous long documents.

| Selected pages | Completed | Worker time | Peak worker RSS |
| ---: | ---: | ---: | ---: |
| 100 | 100 | 18.33 s | 402.8 MiB |
| 500 | 500 | 89.14 s | 398.2 MiB |

Both runs finished with contiguous page indices and unchanged source
digests. The 500-page run produced 16.95 MiB of JSON and HTML. Each of the
two alternating pages kept a stable HTML output throughout each run.

A direct read of zero-based page 1 on the operations scan produced the same
adapter inputs as full-document conversion. Use that entry point to resume a
job without reprocessing finished pages. Confirm parity on hybrid PDFs,
unusual page boxes and the final worker. The ORT probe initialized graphs
from the local copy of Papercut’s Linux library. Numerical inference parity,
coexistence in the full app process and other platform libraries remain open.
[Measurement receipt and reproduction notes](../experiments/myna-ocr/deployment/README.md).

Omitting the optional math files saved 7,473,438 B of installed model data
(7.13 MiB). Ordered line text, geometry and HTML matched on five pages
covering hybrid cargo, operations, rotation and mixed Arabic and English.
This small panel does not qualify a math-free profile or resolve lexicon
rights. Keep one pinned upstream profile for the first candidate.

## Manage Models and runtime contract

1. Add **OCR** to Manage Models. List **Tesseract** as **Built in · Default**.
   For an eligible build, show **Myna** as an optional download with its
   verified size, local processing and platform support. Reuse Papercut’s
   model row, progress and removal controls. Expose Myna only after its
   runtime and model pass installation verification and a local self-test.
2. Select the engine from the PDF’s **Text Recognition** controls. Installing
   Myna leaves the job default on Tesseract. Offer it for eligible scans and
   hybrid pages, with a link back to the OCR category if it needs to be
   installed. Keep the original PDF and the last accepted text available
   while a new result is running. Record the engine and model for resumed jobs.
3. Prepare one versioned pack using pinned interpreter, wheels, Myna and
   model inventory. Put exact URL, compressed size, manifest version and
   SHA-256 in the release catalog. Bound decompression and member paths,
   check the unpacked inventory, and test a staged pack before promoting it.
   Keep the previous verified version usable after an interrupted update.
   Removal should coordinate with active jobs and preserve accepted text.
4. A Rust-owned process uses a fixed executable and a narrowly scoped page
   request protocol. Derive the canonical PDF location from the Library.
   Pass page index and source identity through the existing Stage 6 adapter
   interface. Keep process, per-page memory, time and output budgets
   explicit. Test every internal render path. Upstream’s optional high-res
   formula path can rerender at a larger pixel budget than the initial page.
5. Publish the final sidecar and search generation together for replacements.
   Stage 6 verified an initial commit and resumed partial pages. A failed
   update must leave Find, Library search and TTS on the previous accepted
   generation. Keep Tesseract available when Myna is unavailable or a job
   fails. Keep replacement explicit and avoid cross-engine confidence
   comparisons.

PDFium and native image codecs parse untrusted PDF content. Run the worker
with read access to the selected PDF and pack, bounded scratch storage, no
network, and a constrained process lifetime. A separate process helps bound
crashes. Confirm the release containment on supported hosts. Reuse the
existing Rust sidecar validation and HTML sanitizer for outputs. A pack
contains executable code, so verify it before launch under the app’s trust
boundary. Keep protocol diagnostics free of user document content.

## Upstream and redistribution review

The pinned release is Myna 1.0.0. The release is young and the published
artifacts are primarily a Python package and model snapshot. Preserve the
source tag, model SHA-256 list, dependency locks, receipts and compatibility
tests per update. Keep a supported version pinned and gate upgrades on the
same paired fixtures and a packaged offline run.
[Upstream release](https://github.com/BevinV/myna-ocr/releases/tag/v1.0.0) ·
[PyPI release](https://pypi.org/project/myna-ocr/1.0.0/) ·
[Model snapshot](https://huggingface.co/greasebird/myna-ocr/tree/cb972d4a26b23913321752586b580e673c678feb).

The code and model declare Apache-2.0. The full snapshot contains packaged
lexicons and language data derived in part from FinePDFs. The dataset’s
ODC-By terms and the underlying documents’ terms are distinct. The
upstream release records attribution and reports gaps in the exact recipe
for the released Latin dictionary. Before mirroring the model, get a
file-level provenance and notice decision for the lexicons and other
derived data. Separately inventory the frozen interpreter and shared
libraries, including the `python-bidi` wheel’s LGPL and third-party notices,
OpenCV’s bundled libraries and PDFium notices. A runtime pack needs its own
notices and any required corresponding source. An Apache label alone
does not settle those artifact-specific questions.
[Myna source and data inventory](https://github.com/BevinV/myna-ocr/blob/v1.0.0/DATA.md) ·
[FinePDFs dataset card](https://huggingface.co/datasets/HuggingFaceFW/finepdfs) ·
[ODC Attribution terms](https://opendatacommons.org/licenses/by/1-0/) ·
[Stage 0 provenance findings](myna-ocr-feasibility.md#provenance-and-distribution).

## Experiment code and fixtures

Yes, do a focused cleanup before release. The current audit added ignore
rules for Python bytecode, virtual environments and the test projector’s
Cargo output. Keep downloaded models, wheelhouses, historic fixture
downloads, build outputs, raw PDFs, screenshots and review exports in the
ignored cache. The public review source includes manifests and recipes
with attribution and checksums. It does not require copying raw fixtures
or model files into Git.

Keep the adapter, validation and downstream regressions in the app. Keep
the frozen manifest, ground truth, hashes, scanner inputs and opt-in
reproduction harness in the repository while they support review or
quality regressions. The benchmark, HTML comparison and translation
runners remain tools for research. Once a packaged worker is approved,
reuse its acceptance tests and retire a harness only after its replacement
reproduces the same evidence. Keep normal CI limited to synthetic
regressions and lightweight mocked lifecycle checks. Build the pack and
run real-weight, packaged offline acceptance only in a gated release job.
[Corpus and attribution](../experiments/myna-ocr/fixtures/README.md) ·
[Experiment runner](../experiments/myna-ocr/README.md).

## Implementation proposal for approval

Start with one Linux x86-64 CPU pack and the shared OCR adapter. Review
redistribution and a production Python runtime first. Then validate
packaged install, repair, offline input, cancellation, resume, atomic
replacement, and uninstall on a clean supported Linux system. Capture
actual compressed and installed size, app-plus-worker peak memory, and
Find, Library search and audio playback on representative fixtures before
turning on the OCR row in a release. Decide on further platforms only
after this acceptance pass.
