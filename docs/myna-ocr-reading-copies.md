# Myna Stage 4 reading copies

2026-12-18 · Branch `task/myna-ocr-document-reconstruction` · Papercut baseline
`afcba25a404196ffa8b0c52c07c424c49005e7a1` · Myna 1.0.0 fallback, model
`cb972d4a26b23913321752586b580e673c678feb`.

The standalone prototype turns hybrid and scan-heavy PDFs into reflowable HTML
that opens through Papercut’s ordinary HTML import. Each reading page links to
an embedded preview of its source page and back. The review bundle includes the
byte-identical original PDF and links that open it at the corresponding page in
PDF viewers that support page fragments. Tesseract remains Papercut’s default.

## Rendered examples

Open the [review index](../.cache/myna-ocr/stage4/index.html) locally, or extract
the [portable review bundle](../.cache/myna-ocr/stage4/stage4-review.zip) and open
`index.html`. The [reproduction commands](../experiments/myna-ocr/reading-copy/README.md)
regenerate those files. Each comparison shows the original PDF, Stage 3’s
current Papercut extraction, Myna’s layout output, and the reading copy after
the Papercut sanitizer. The bundle also includes narrow screenshots of
Papercut’s reader, importable HTML, and source mapping JSON.

| Example | What to check | Mapped blocks | Imported sections / images |
| --- | --- | ---: | ---: |
| [Hybrid cargo](../.cache/myna-ocr/stage4/hybrid-cargo/review.html) | Keeps native prose and recovers the two image-backed lines, including `Delivery reference FP 2048`. Both origins appear in provenance. | 5 | 9 / 1 |
| [English operations scan](../.cache/myna-ocr/stage4/english-operations-scan/review.html) | Has real list items and table spans. A reviewed paragraph spans pages 1 and 2 and links to both. Page 2 has one reviewed chart crop and a source check for the equation and note. | 14 | 19 / 3 |
| [French notice scan](../.cache/myna-ocr/stage4/french-notice-scan/review.html) | The table still shows Myna’s incorrect `08:95`. A visible note gives the source value `08:05`. | 5 | 10 / 1 |
| [Mixed Arabic and English](../.cache/myna-ocr/stage4/arabic-mixed/review.html) | Arabic/RTL document with automatic block direction. Look at the damaged Arabic, mixed runs and digits alongside the warning and source. | 6 | 11 / 1 |
| [Partial operations control](../.cache/myna-ocr/stage4/partial/review.html) | The conversion processed page 1 only. Page 2 is labeled unprocessed and its source preview is still visible. | 8 | 16 / 2 |

The operations join, furniture removal, chart crop, French time discrepancy
and Arabic warning are fixture-specific. The join and crop are tied to the
known source hash and the exact emitted block text. Operations page 1's
omitted printed page number and other furniture are visible in the source
previews. Equations and the note remain as text for source verification.
There is no general figure, footnote or math recovery here.

## Source correspondence and import

- The sidecar identifies the original SHA-256, engine and model, conversion
  status, page previews and their hashes. It records stable page/block IDs,
  per-page parser dimensions and rotation, validated pixel bounds where
  available, native or OCR origins, and each block’s reading target and
  disposition. The join maps both source blocks to the same target. The crop
  carries its source page, bounds and image checksum. Ambiguous matches can
  stay page-linked. All emitted blocks in these five copies matched uniquely
  before the fixture-specific edits.
- The adapter keeps semantic markup with an allowlist. The raw comparison
  keeps Myna's original block layout with a safe display wrapper. Papercut’s
  sanitizer preserves headings, lists, table spans, internal anchors,
  embedded PNGs and language/direction metadata. It removes the standalone
  stylesheet and head metadata, adds link safety attributes and assigns its
  own section locators. A negative import control confirmed that local PDF
  hrefs, remote image sources and active content are removed. The comparison
  frame reapplies a small display stylesheet to the sanitized payload so
  previews fit its column. `papercut.html` stores the exact reader HTML.
- Inside the app, source links go to the embedded previews. The relative PDF
  links live in the companion comparison pages. HTML import stores the
  original HTML bytes and retains the inline images without separately
  managed reader assets. Papercut’s derived-document persistence and
  reader-asset storage are available for a future integrated workflow.
  The standalone copy travels as one importable HTML file. Carry the bundle
  when the original PDF and detailed provenance need to travel with it.

## Verification and review gate

The native test used Papercut’s normal batch importer, SQLite library and
stored-source reader with an isolated Tauri test runtime. All five HTML files
imported, reopened and reimported from the sanitized bytes with matching text
and image and anchor counts. Duplicate opens resolved to the original library
entries. With only loopback available, Chromium rendered the real Papercut
reader at a narrow viewport. It decoded every image, checked for horizontal
overflow, and followed source and return links in every example without
changing the app URL fragment. Chromium rendered all four comparison panes
from local files both before and after the archive was extracted into a
different directory. The archive passed byte-for-byte verification, and
an independent offline build reproduced the five generated copies.
Papercut’s PDF extraction check and 12 targeted OCR tests also passed.
Packaged desktop and mobile WebViews were outside this check.

**OCR decision so far.** Stage 3 measured 14.44% Myna versus 32.47% Tesseract
character error overall on 23 identical rasters, with Myna ahead on 19 pages.
Tesseract had slightly lower character error on the clean English slice,
and Myna missed the clean Arabic target. The strongest case for a second
option is source-linked reconstruction on difficult PDFs. The set does not
establish a production OCR option across languages.
[Stage 3 benchmark](myna-ocr-benchmark.md)

**Human review is due now.** Review the rendered differences, the joined
paragraph and source links, the flagged French table cell, and the relocated
bundle or HTML reimport. Stage 4 was approved for
[Stage 5 translation](myna-ocr-translation.md).
