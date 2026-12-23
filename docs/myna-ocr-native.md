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
   For PDFs imported before recognition revisions were tracked, run text
   recognition once to refresh mixed visible and hidden text before exporting.
   Existing books are not reindexed automatically.
3. Papercut saves usable text automatically. Open **Affected Pages** and
   choose a page number to compare the PDF with the recognized text. On a
   narrow screen, switch between **Original PDF** and **Recognized Text**.
   **Retry Pages** processes only the affected pages. **Recognize Entire PDF**
   runs the chosen engine across the document, even when warnings remain.
   Use this option with Myna to check older results for damaged embedded text,
   including pages without warnings. Exporting alone doesn't rerun recognition.
   Myna may read a suspicious page twice, which can increase processing time.
   After a retry, Papercut reports how many pages it updated and how many
   it left unchanged. An update means the app saved a new result. It does
   not guarantee that every word is correct.
   Papercut keeps the earlier result if switching engines would reduce text
   coverage or if a retry would lose figures, tables or other structured blocks.
   A Tesseract rerun also checks for a sharp drop in recognized text, even when
   the remaining words have high confidence. **Done** closes the
   notice and keeps the review list available.
4. Choose **Export as HTML** on the PDF toolbar or in **Document Actions**.
   PDFs with usable indexed text can export directly. For a scan, start text
   recognition in the dialog. Export settings appear when the text is ready.
   If Myna found only images, you can still export its page previews. You can
   cancel while Papercut prepares page images. Once the save dialog opens,
   use its controls to finish or cancel the save.
   The ZIP contains `reading.html` and the complete original `original.pdf`.
   Extract both files together to open source links in a browser. Choose
   page-by-page or continuous reading, and optionally show a source link on
   every page. Choose **Selected Pages** to enter PDF page numbers or ranges.
   Unselected pages can be included as rendered images or omitted. The original
   PDF is always included. Image-only pages are not searchable or available as
   text for translation or narration. These options use committed recognition
   results and do not require another OCR job. When the HTML is imported or
   translated in Papercut, source links open the matching PDF if it is in the
   Library. HTML files larger than 25 MB can open in a browser but exceed
   Papercut’s import limit. Export fewer pages and omit the rest to reduce size.

A reading copy can include headings, lists, tables, figures, and notes. Papercut
keeps a source anchor for each page and block, links note references when their
target is clear, and joins clear paragraph continuations. Both reading layouts
use the same note styling and reference return links. PDF page labels and
meaningful bookmarks are used when available. Reciprocal PDF links with an
unambiguous number can provide additional note-destination evidence.
Library Transfer carries the original PDF. Recognized text, layout and the
review list stay on the device. Run recognition again on the receiving device
to rebuild them.

The **Text Processing** field in **About This HTML Copy** lists the methods
used on selected pages. Myna can preserve original PDF text while recovering
layout and image text. The label applies to whole pages. Review warnings apply
to selected pages when page-level review data is available.

**View Page Details** also flags unreadable glyphs and gaps in table columns
that contain numbers. A blank may be intentional. Check the original PDF
before using the values. Export leaves the cells unchanged and treats paired
chart scales with a nearly empty middle column as text. These checks apply
to saved layouts on re-export, without changing the OCR retry list.

Myna can recognize tables up to 16 columns wide when numeric values align
across rows. On narrow screens, scroll within the table. The first column
appears on the right for Arabic tables and on the left for English tables.

Try exporting again first. On builds with Myna support, an older page saved
as individual lines can become a wide table if the entire grid still has
matching text and positions. Export leaves the saved search layer untouched.
A retry can keep the original text if replacing it would lose headings.

Run recognition again if separate values were saved as one line or a native
glyph had no width. Myna uses the original PDF positions to distinguish
closely spaced values. If the PDF itself supplies one combined string, check
the original. Review warnings also cover repeated empty columns between
numbers and suspected values packed into a neighboring cell.

Re-exporting also restores nested table headings and recognizes sequences
of years above numeric columns. Papercut can reconnect detached group labels
when the original positions and repeated subheadings establish which columns
belong together. Ambiguous labels remain separate. The exported digits stay
in their original script.

For sideways native text, run Myna again. When all visible text shares a
quarter-turn orientation, recognition uses an upright page and maps selection
boxes back to the displayed PDF. This applies to 90°, 180° and 270° turns.
On visible, text-only pages with upright prose and rotated tables, Myna
checks each distinct angle separately. It keeps Arabic spacing and line
breaks, verifies the positioned text against the PDF, and requires one
complete table per rotated group. Overlapping notes, sparse body rows,
multiple tables in one group, mixed hidden text and embedded images stay
on the ordinary recognition path. Image-only scans still use Myna’s
orientation detector.

Mixed pages store optional `blockRotations` in logical reading
order. Each entry describes a newline-terminated line in display coordinates.
Older pages continue to use `textRotation`. Selection, Find and narration
refer to the same ordered text blocks. A verified grid can move the original
page into **Preview PDF Page**. Unresolved graphics keep their preview.

To refresh an older result, run **Recognize Entire PDF** or retry the affected
pages with Myna. Regional recovery requires the original native blocks or a
matching whole-page replay from the same model, including text, positions
and formatting. Changed or missing blocks and previously structured tables
are protected. Re-export alone does not start recognition.

To restore missing stamps or graphics, a regional replay must match the saved blocks
and their rotations before adding anything. A stamp enters the reading text
only when its complete painted text agrees with a whole-page OCR line inside
its bounds. A partial reading could turn “NOT APPROVED” into “APPROVED”.
If verification fails, regional reconstruction yields to the ordinary page
checks. Popup comments are never a source of reading text.

The reading copy shows the scan first on flagged Myna pages where short,
often numeric lines run down several columns and no table was recovered.
Expand **Recognized Text** to read or copy the OCR. Check amounts against
the original PDF, especially small decimal separators and Arabic-Indic digits.
Independent readers can agree on an incorrect number. The preview changes
neither the digits nor the text offsets used by Find and narration.

Re-export can promote an existing preview using the saved line positions.
If an older result has no preview, run **Recognize Entire PDF** with Myna
to generate one. The usual retry checks still protect the saved text.
Mixed rotations and structured tables bypass this fallback. A large gap
alone cannot distinguish adjacent tables from column groups in one table.

A flagged older Myna table page can require a second pass in its original
orientation to verify the old result before replacement. If that verification
fails, the saved text stays in place. Re-exporting alone cannot restore text
that earlier recognition missed.

**View Page Details** groups consecutive omitted pages into ranges. Each
range links to its first page in the HTML and the original PDF. Pages included
as images and pages to review still appear individually.

Re-exporting saved results filters repeated running headers and footers,
redundant prose previews and small crops that look like stray marks or page
numbers. It keeps captioned figures and checks saved previews for linework
such as maps and family trees. Expand **Preview PDF Page** to check artwork.
Re-exporting leaves saved text and review flags unchanged.

Both HTML layouts use the saved line breaks to separate index entries and
numbered references and to rejoin prose mistaken for headings. If two rows
were saved as one line, run recognition again to check their positions.
On contents pages, a unique chapter title can restore a link even when the
printed number is unclear. The original uncertain number stays underlined.

If a diagram has no saved preview or you see stray characters at word breaks,
choose **Recognize Entire PDF** with Myna, then export again. Check the result
against the original PDF. Faint or curved lines can still escape detection.

Uncertain contents page numbers are marked with a dotted underline.
Review warnings remain available after closing the recognition notice.
Check exact wording, numbers, and diagrams against the PDF.

## Saved Layout Compatibility

Re-export uses a temporary copy. It never replaces recognized text or changes
the stored positions used for selection, search and narration.

Recovery depends on the available evidence. A retry can correct a flagged
sideways page after verifying its original text. Re-export can pair numeric
columns with labels when the positions and order agree. Myna builds can
also reconstruct an entire wide grid from unchanged single-line blocks.

Without reliable positions or a saved direction, the writer uses the table's
letters and falls back to the document direction for a tie. Re-export can also
protect diagrams in older previews and show flagged interleaved columns as a
scan when the saved preview is available.

**Before downgrading**, back up your library. This build reads tables with
2–16 columns. Older builds with an eight-column limit reject the entire
saved text layer on a page containing a wider table. The original PDF
remains available, but text selection, narration and table export can be
affected. Reopen the library in a compatible build before running OCR
again. An older build can replace the saved result during a successful
retry, and upgrading again cannot undo that replacement.

Increment the layout version when recognition changes the output of a staged
page. Resuming requires both the current version and matching model revision.
A version change alone never discards a committed result.

## Recognition, Storage and Export

| Representation | Lifetime and ownership |
| --- | --- |
| Original PDF | Authoritative source for page images, positions and native text. Recognition never edits the file. |
| Staged OCR page | One attempt owns the candidate. A matching model revision and layout version permit reuse after interruption. |
| Committed page | Finalization publishes accepted pages. Search, selection and narration depend on the ordered blocks and their offsets. Rejected candidates leave the committed result intact. |
| Reading copy | Export works on a temporary layout. [Table recovery](../src-tauri/src/document_uploads/pdf/table_recovery.rs), visual filtering and paragraph joins affect the exported HTML only. |

When reviewing a repair, check the same page after re-export, retry and
interrupted resume. Confirm that edited lines, figures, numeric associations
and rotated text survive. Check both table direction and physical column
positions on mixed-language pages. Re-export must leave source offsets intact.

## Implementation

- The [OCR job](../src/pdf/ocr/recognizePdf.ts) owns engine selection, bounded
  page rendering, progress, cancellation, and resume. [Tesseract](../src/pdf/ocr/tesseractOcr.ts)
  owns the browser worker. [Native Myna](../src-tauri/src/document_uploads/pdf/myna/commands.rs)
  uses the app’s ONNX Runtime. Its [page reader](../src-tauri/src/document_uploads/pdf/myna/page.rs)
  handles orientation, skew, script routing, OCR, and native text reconciliation.
  [Native line preparation](../src-tauri/src/document_uploads/pdf/myna/native_lines.rs) masks painted text runs with bounded font-edge padding
  before OCR to reduce false detections from remaining glyph fragments.
  Between aligned lines that end and start with lowercase letters, Myna
  checks for a printed hyphen missing from the native text. It restores the
  hyphen and masks the mark before recognition. This check skips predominantly
  Arabic lines.
  Import and recognition separate distant PDF.js runs before they can merge
  neighboring cells. [Native Arabic extraction](../src/pdf/nativeArabic.ts)
  reorders fragmented presentation forms only when the positions support
  visual order. Repaired layers use indexed highlighting because the stored
  order can differ from PDF.js. Ambiguous marks stay in source order.
  [Page preparation](../src/pdf/ocr/recognitionPage.ts) keeps upright recognition
  coordinates separate from display coordinates. The [replacement policy](../src/pdf/ocr/recognitionReplacement.ts)
  decides whether to accept, retain or flag a page before storage. It checks
  signed quantities, percentages and identifiers. A changed table boundary
  requires evidence from positioned native text. Run recognition again to
  apply extraction changes to an existing document.
  When the combined text shows signs of corruption, the [Myna engine](../src/pdf/ocr/mynaOcr.ts)
  reads the same image again without masking embedded text. It keeps image
  coordinates for both passes. Scans without usable native runs need one pass.
  The [comparison](../src/pdf/ocr/mynaTextQuality.ts) requires fewer signs of
  corruption, comparable text length, word coverage, preserved numbers and
  structured blocks, and no new review warning. A correction can be shorter
  than a saved Myna result. Ambiguous changes keep the earlier reading.
  On mixed PDF pages, the app keeps visible PDF.js runs when it can match them
  to the painting operations and flags ambiguous pages for review.
  For visible native text, Myna ignores image fragments smaller than 8 points
  on both axes when deciding whether to keep a preview. Unknown image bounds
  still trigger a fallback. A review warning alone doesn't require a preview
  once paragraphs and lists contain at least 32 alphabetic characters.
- [PDF indexing](../src-tauri/src/document_uploads/pdf/index.rs) stages OCR
  by attempt and publishes the page layers, Find and Library search rows,
  reading layout, and coverage in one SQLite transaction. Cancellation
  discards staged work. A resumed job publishes only the page indices it
  accepted. Dismissing the interruption discards its staged results.
  New OCR layouts live in the committed page layer. File-backed pages
  retain a separate snapshot for export if geometry becomes unavailable.
  Filtered native pages use version 2 of the page layer so Find and narration
  use the filtered coordinates instead of raw PDF.js item positions. Committed layers
  drive the reader overlay and the shared narration projection.
  Indexing reads each layer once, then uses repeated page edges to exclude
  running headers from body search while keeping their literal text. The reader
  and narration cache refresh using the committed revision.
- [Document export](../src-tauri/src/document_export/mod.rs) owns ZIP writing,
  platform save pickers, and the mobile staging directory. PDF reading copies
  and translation pairs use that shared code. When unselected pages are included
  as images, the reader [stages one JPEG at a time](../src-tauri/src/document_export/pdf/images.rs)
  in the private export cache. The ZIP writer takes ownership of that directory
  and releases it on completion, cancellation or failure. PDF-specific logic lives in
  [layout preparation](../src-tauri/src/document_export/pdf/reflow.rs),
  [review warnings](../src-tauri/src/document_export/pdf/review.rs),
  [table rendering](../src-tauri/src/document_export/pdf/tables.rs),
  [HTML rendering](../src-tauri/src/document_export/pdf/html.rs),
  [navigation](../src-tauri/src/document_export/pdf/navigation.rs) and
  [footnotes](../src-tauri/src/document_export/pdf/notes.rs). The [HTML importer](../src-tauri/src/document_uploads/html/sanitize.rs)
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
runtime dependency with other native features. The Python worker and benchmark corpus
are [archived in Git at `7b78adf0`](myna-ocr-benchmark.md#reproduce-the-archived-benchmarks).
The app and CI run without them.

## Package verification

The Linux x86-64 `.deb` refreshed the OCR layer in an already-open PDF that
stayed ready, then saved its reading copy. A fresh profile downloaded all 17
files from the pinned snapshot, recognized the skewed phone scan, and exported
its ZIP. The direct Linux static build linked against the pinned Sherpa ONNX
Runtime. Android arm64 built and passed APK signature verification. Android
runtime, iOS, macOS, and Windows still need device or VM checks for this
revision. [Prior hosted package matrix](https://github.com/muhannadnouri/papercut.io/actions/runs/50406643217).
