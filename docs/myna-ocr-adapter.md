# Myna Stage 6 OCR adapter

The Myna adapter lives in Papercut’s OCR module and runs through the same
recognition job as Tesseract. The job owns page selection, progress,
cancellation, resume, sidecar storage and finalization. Tesseract remains the
built-in default. The acceptance run supplies checksum-bound Myna 1.0.0
fallback results from Stage 3. The transport for installed Myna weights is a
Stage 7 decision.

## Shared workflow

- [Recognition job](../src/pdf/ocr/recognizePdf.ts) now calls an engine at its
  inference boundary. The [Tesseract adapter](../src/pdf/ocr/tesseractOcr.ts)
  owns its worker and bounded canvas. The
  [Myna adapter](../src/pdf/ocr/mynaOcr.ts) maps the pinned model’s ordered
  lines to the same page-text contract. The Library and PDF reader share their
  existing job and downstream services.
- The mapper checks the zero-based page index, raster aspect ratio, PDF
  rotation, explicit line order and finite page-local bounds. It maps Myna’s
  top-left raster coordinates to PDF.js viewport points. A page can carry a
  common text rotation for selection and highlights. Mixed line rotations,
  ambiguous native text and intersecting native/OCR regions fail validation.
- Myna layers carry the engine and model revision with null per-block
  confidence. Existing schema-v1 layers still open. Legacy Tesseract layers
  are recognized by their stored confidence. The job reuses completed
  sidecars and protects accepted text in both directions when the other
  engine is tried.
- The existing renderer now shares its OCR display-to-source mapping with
  TTS highlights. Narration segments resolve through the saved chunk source
  runs, and the player highlights the selected OCR text for either engine.

## Offline acceptance

Chromium ran Papercut’s PDF reader and recognition job. A disposable native
Library performed real PDF import, page-text writes, SQLite indexing, Find,
Library phrase search and narration projection. The test followed each
Library hit to its highlighted PDF passage, then ran Find and resolved the
selection to a TTS chunk with a highlight on the source word. The OCR model
outputs came from the pinned offline inference run. The Tesseract control
used the bundled worker during this run.

| Fixture | Find, Library jump and TTS | Geometry |
| --- | --- | --- |
| Hybrid cargo | The image-backed `Delivery reference FP 2048` went from zero matches to one. The native `Nora Vale` match remained present once. | 100% mapped box overlap with the annotated stamp region |
| English operations scan | `night crew` opened on the second page. After cancellation, page 1 was reused and only page 2 was processed. | 99.4% overlap with the continuation region |
| Rotated scan | The 90° page rendered the `North Pier Operations` match and speech marker vertically. | 99.8% overlap with the rotated heading region |
| Mixed Arabic and English | The Latin `Code AB-704` control resolved. Earlier Arabic recognition errors still apply. | 85.4% overlap with the annotated control region |
| Tesseract Spanish scan | The bundled default found `tres llaves` and used the same reader and narration paths. Myna preserved the saved Tesseract layer. | 100% overlap for the highlighted block |

Overlap is the share of a selected block’s bounds inside its fixture region.
It measures these five anchors. Myna outputs line boxes, so sub-line word
highlights use the rendered text’s position within the line.

Cancellation preserved the first page’s complete sidecar and blocked Find,
Library results and narration before initial finalization. An attempted
finalization with a missing page left the old index and OCR marker in place.
The backend rejected negative coordinates, more than 50,000 blocks, more
than 2 MiB of text and more than 4 MiB of serialized sidecar data without
changing the previous layer. The canonical PDFs kept their original digests.

Page replacement and SQLite indexing have separate atomic boundaries. This
experiment verifies initial publication and resume. A single committed
generation for accepted page layers, the OCR marker and FTS is still needed
for a user-facing engine switch or replacement. Myna’s assigned line order
can omit detections that the upstream layout did not place. The sample uses
one stable source rotation per page.

[Geometry checks](../.cache/myna-ocr/stage6/geometry-check.json) ·
[Hybrid reader](../.cache/myna-ocr/stage6/hybrid-cargo.png) ·
[Rotated reader](../.cache/myna-ocr/stage6/rotated-scan.png) ·
[Reproduction commands at the Stage 7 review commit](https://github.com/muhannadnouri/papercut.io/blob/b3d5dc0575eca791ae31b7e1402d7d4f53c339e5/experiments/myna-ocr/adapter/README.md).

## OCR wording and controls

The copy audit covered the reader prompt, scan and photo setup, the Library
recognition badges, progress, failure, retry and review. **Make Searchable**
works for a scan because it tells the reader what they gain. **Recognize
Missing Text** describes the action when some text is already searchable.
The descriptions cover search, copying, listening and on-device processing
where those details help. The submit action now carries the recognition
icon alongside its accessible text label.

**Document Language** uses the shared AppSelect border, colors and focus
ring. Scan setup uses the same label and **Import Without Text Recognition**
explains the skip decision. In review, **Retry Failed Pages**, **Try a
Different Layout** and **Use This Text** describe distinct actions. The
updated copy covers all eight app locales. Chromium verified English
keyboard interaction, French and Arabic at 320 px with enlarged text,
light and dark styling, and the retry and acceptance callbacks. After a
no-text result, the toolbar exposes the localized explanation and readers
can correct the language and retry.

[English prompt](../.cache/myna-ocr/stage6/ocr-prompt-en.png) ·
[French dropdown](../.cache/myna-ocr/stage6/ocr-dropdown-fr.png) ·
[Arabic prompt](../.cache/myna-ocr/stage6/ocr-prompt-ar.png) ·
[Retry and review](../.cache/myna-ocr/stage6/ocr-review-en.png) ·
[UI checks](../.cache/myna-ocr/stage6/ocr-ui-audit.json).

## Review gate

The hybrid result supports a second OCR option for difficult PDFs. Stage 3
also found that Myna had lower character error on 19 of 23 matched pages,
while Tesseract had lower character error on the clean English slice and
Myna fell short of the clean Arabic target. Keep Tesseract as default and
review the adapter evidence before evaluating runtime deployment. Speech
synthesis and packaged WebViews were outside this acceptance run.
Stage 6 was approved for the [deployment assessment](myna-ocr-deployment.md).
