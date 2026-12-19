# Myna OCR in Papercut

Myna is an optional on-device OCR engine for Papercut’s desktop and mobile
packages with native ONNX Runtime. Tesseract is the default engine and powers
automatic scan OCR. The [research report](myna-ocr-benchmark.md) records where
Myna improves recognition and where the existing paths perform better.

## Use it

1. In **Manage Models → OCR**, download Myna. An interrupted download can
   resume from its last verified file. A damaged installation offers **Repair
   download**.
2. Open a Library PDF, open **Text Recognition**, and choose **Myna**. It
   chooses script readers automatically. Review any pages Papercut flags.
   Tesseract is available in the engine selector and as a retry after a Myna
   job flags pages. With Tesseract, choose the document language, then use
   **Make Searchable** for a scan or **Recognize More Text** for a hybrid.
3. Use **Export Reading Copy** in the same menu. The ZIP contains
   `reading.html` and the original `original.pdf`. Extract both files together
   to open source links in a browser. Under **Export Options**, choose
   page-by-page or continuous reading, and optionally show a source link on
   every page. Choose **Selected Pages** to enter PDF page numbers or ranges.
   Unselected pages can be included as rendered images or omitted. The original
   PDF is always included. Image-only pages are not searchable or available as
   text for translation or narration. These options use committed recognition
   results and do not require another OCR job. When the HTML is imported or
   translated in Papercut, source links open the matching PDF if it is in the
   Library.

A reading copy can include headings, lists, tables, figures, and notes. Papercut
keeps a source anchor for each page and block, links note references when their
target is clear, and joins clear paragraph continuations. Both reading layouts
use the same note styling and reference return links. PDF page labels and
meaningful bookmarks are used when available. Reciprocal PDF links with an
unambiguous number can provide additional note-destination evidence.
The **Reading Copy Information** panel records selected pages, omissions,
image pages, and pages to review, with links to their locations and the original
PDF. Uncertain contents page numbers are marked with a dotted underline.
Review warnings remain available even after accepting the text for reading.
Check exact wording, numbers, and diagrams against the PDF.

## Implementation

- The [OCR job](../src/pdf/ocr/recognizePdf.ts) owns engine selection, bounded
  page rendering, progress, cancellation, and resume. [Tesseract](../src/pdf/ocr/tesseractOcr.ts)
  owns the browser worker. [Native Myna](../src-tauri/src/document_uploads/pdf/myna/commands.rs)
  uses the app’s ONNX Runtime. Its [page reader](../src-tauri/src/document_uploads/pdf/myna/page.rs)
  handles orientation, skew, script routing, OCR, and native text reconciliation.
  The page reader masks painted text runs with bounded font-edge padding
  before OCR to reduce false detections from remaining glyph fragments.
  On mixed PDF pages, the app keeps visible PDF.js runs when it can match them
  to the painting operations and flags ambiguous pages for review.
- [PDF indexing](../src-tauri/src/document_uploads/pdf/index.rs) stages OCR
  by attempt and publishes the page layers, Find and Library search rows,
  reading layout, and coverage in one SQLite transaction. Cancellation
  discards staged work. Process interruption can resume it. Committed layers
  drive the reader overlay and the shared narration projection. The reader
  and narration cache refresh using the committed revision.
- [Document export](../src-tauri/src/document_export/mod.rs) owns ZIP writing,
  platform save pickers, and the mobile staging directory. PDF reading copies
  and translation pairs use that shared code. The [HTML importer](../src-tauri/src/document_uploads/html/sanitize.rs)
  converts the archive’s companion links to content-addressed Library links.
  Navigation resolves an exact existing PDF ID and a valid page number.

## Model distribution and maintenance

The [model inventory](../src-tauri/src/document_uploads/pdf/myna/model-files.txt)
ships with the app and pins 17 ONNX and vocabulary files totaling 24,492,000
bytes (23.36 MiB). Manage Models downloads the files directly from the pinned
upstream snapshot, checks SHA-256 and size, and verifies that the graphs load
before publishing. Model removal preserves committed OCR and reading layouts.
The app checks the model hashes before use.

Myna v1.0.0 code and the model snapshot declare Apache-2.0. The selected
payload omits the upstream lexicons. The broader research snapshot contains
derived language data, including FinePDFs-derived material with separate
attribution and source terms. Recheck the file inventory and notices when
changing the snapshot or mirroring artifacts. [Upstream release](https://github.com/BevinV/myna-ocr/releases/tag/v1.0.0) · [Data inventory](https://github.com/BevinV/myna-ocr/blob/v1.0.0/DATA.md) · [Pinned snapshot](https://huggingface.co/greasebird/myna-ocr/tree/cb972d4a26b23913321752586b580e673c678feb).

The native engine lets all supported packages use the same code and share the
runtime dependency with other native features. The pinned Python fallback
and frozen fixture corpus remain developer tools for regression checks. The
experiment tools and their ignored outputs are outside the app package.

## Package verification

The Linux x86-64 `.deb` refreshed the OCR layer in an already-open PDF that
stayed ready, then saved its reading copy. A fresh profile downloaded all 17
files from the pinned snapshot, recognized the skewed phone scan, and exported
its ZIP. The direct Linux static build linked against the pinned Sherpa ONNX
Runtime. Android arm64 built and passed APK signature verification. Android
runtime, iOS, macOS, and Windows still need device or VM checks for this
revision. [Prior hosted package matrix](https://github.com/muhannadnouri/papercut.io/actions/runs/50406643217).
