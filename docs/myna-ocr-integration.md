# Myna OCR integration proposal

See the [native Myna review](myna-ocr-native.md) for current implementation
and export status. Myna belongs in **Settings → Manage Models → OCR** when there is a supported
installable runtime. Show Tesseract as **Built in · Default**. Show Myna as an
optional download with its verified size, supported platforms, offline status,
and the tasks it enables. Downloading it should leave the default choice alone.
Use the existing model-manager category layout, model rows, progress indicator
and removal confirmation. Keep translation models in their current category.

## Where readers encounter OCR

| Surface | Role |
| --- | --- |
| Manage Models → OCR | Download, verify, resume or remove a model. Show whether it is ready for this platform. |
| PDF reader → Text Recognition | **Make Searchable** or **Recognize Missing Text** updates the PDF’s searchable text. For an installed alternative, place **Recognition engine** next to the supported language choices, with Tesseract preselected. Link to the OCR category when Myna is unavailable because it has yet to be installed. |
| Library scan setup | Keep naming and capture first. Reuse the same recognition controls wherever the selected scan flow starts OCR. The unmodified scan stays available once capture succeeds. |
| Text Recognition results | Use the existing progress, cancel, retry and acceptance surfaces for both engines. Show failed and uncertain pages, and the engine that produced the results. Preserve the chosen engine and language for a resumed job. |
| Reading copy | Give **Create Reading Copy** its own action in the PDF workflow if the deployment is approved. It creates a linked, reflowable Library item with the PDF alongside it. The existing Translate action remains on the reading copy. |

The reader and scan setup currently use separate language lists and labels.
The reader offers the bundled English and Arabic workers. Scan setup also
has an “Other” path that skips immediate OCR. Keep that capture choice and
derive actual recognition choices from the selected engine’s supported
capabilities. Fit the controls on narrow layouts, use the app’s existing
selects and status surfaces, and verify keyboard focus, enlarged text and
right-to-left locales. Current references are the
[OCR prompt](../src/pdf/ocr/PdfRecognitionPrompt.tsx),
[scan setup](../src/document-scanner/ScanSetupDialog.tsx), and
[model manager](../src/components/ManageModelsDialog.tsx).

The Stage 5 audit reproduced clipping in the current Text Recognition
popover at 320 CSS pixels and a 32 px root font. The action now wraps within
the panel. Chromium verified the full label in French and Arabic RTL without
horizontal scrolling.

## One recognition workflow

- Keep job admission, PDF page iteration, budgets, cancellation, progress,
  review and finalization at the existing recognition boundary. Give each
  engine a small adapter that owns its inference calls, input requirements and
  result mapping. Preserve the PDF.js raster path for Tesseract and benchmark
  the actual Myna inputs before selecting their production transport.
- Continue using `PdfPageTextLayer` for Find, Library search, selection and
  TTS. Stage 6 should verify its geometry and logical order before broadening
  which regions are processed. The current page-level readiness check skips
  usable native pages, including some with unrecognized raster regions. Test
  whether engine-reported regions can cover those gaps while retaining the
  native content. Keep Tesseract’s current eligibility behavior as a
  regression control.
- Make engine, version, language and attempt identity available to the
  shared job and sidecar lifecycle. Read older sidecars as they are today.
  Stage an explicit re-recognition before replacing accepted text. Reuse
  compatible results on resume. Keep user acceptance independent of numeric
  confidence across engines. Verify size ceilings, cancellation, resumption,
  concurrent admission and atomic index visibility with both adapters.
- Production Myna belongs behind a normal app OCR module and model capability.
  Keep research runners as reproducibility tools. Stage 6 should first prove
  the adapter with existing contracts, while Stage 7 decides the supported
  runtime, packaging and licensing. Reuse verified model-install patterns
  without copying translation-specific state or creating a global model
  framework ahead of the second OCR engine.

The shared code already includes the
[Library recognition lifecycle](../src/hooks/useUploadedLibrary.ts),
[PDF runner](../src/pdf/ocr/recognizePdf.ts), and [Tesseract adapter](../src/pdf/ocr/tesseractOcr.ts).
Stage 6 moved Tesseract worker and raster handling to its adapter and
validated Myna through the same job and downstream readers. The
[Stage 6 report](myna-ocr-adapter.md) records the resulting code boundaries and
control audit. Stage 7 should settle native transport and model-management
capabilities before Papercut ships the option.
