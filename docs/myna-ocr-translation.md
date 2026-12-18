# Myna Stage 5 translation comparison

2026-12-18 · Branch `task/myna-ocr-document-reconstruction` · Papercut
`afcba25a404196ffa8b0c52c07c424c49005e7a1`.

The reading copies produced useful English drafts with fuller prose and tables
than current extraction. Both drafts need source review. The Spanish draft
added an incorrect weekday, and the French draft carried forward a wrong OCR
time. [Open all six exported drafts](../.cache/myna-ocr/stage5/index.html).

The panel compares two frozen, one-page scan notices, one Spanish and one
French. Each has three HTML inputs. The reference is the authored Stage 2
HTML. Current extraction is the Stage 3 searchable-text projection wrapped
in plain paragraphs. Myna uses the Stage 4 reading-copy adapter, with the
reviewed French file and the same adapter applied to the Spanish fallback
output. The English-only Tesseract worker was the shipping Latin-script
proxy in Stage 3's current-extraction arm. The contrast describes this app
baseline under those settings.

## Method

All six inputs went through the ordinary HTML import and translation IPC
commands in an isolated Tauri test Library. Every run used the same
catalog-verified **Hy-MT3 7B Q4_K_M** GGUF, balanced mode, CPU inference and
one passage at a time. The file SHA-256 was
`e08a5098918c6615e1a84fbe714637237bfdc832e17761bdde4bb65878eb17c9`.
The model ran offline on Linux x86-64 on an Intel Core Ultra 5 325. Papercut
loaded the model per document and used its normal passage validation,
recovery, saving and paired export. The review compares each saved English
draft against both its own input and the gold. The local
[reproduction commands](../experiments/myna-ocr/translation/README.md)
regenerate the artifacts.

For each notice the three prose units cover the delivery, the declined
authorization and sole follow-up action, and the closing period stated in
the note. A prose unit passes when the complete claim remains accurate and
readable in context. Numeric and name checks separately flag changes even
when the rest of the unit reads well. A linked note requires a resolving
inline reference. Table coverage is scored by cell position against gold,
with source-language labels and times counted independently of their
translation status.

## Results

✓ Complete and accurate in context. Split means adjacent fragments convey
the claim but break its paragraph. Changed means a material fact was added
or omitted. Cell scores count headers and values in their original positions.

| Input | Delivery | Authorization and follow-up | Closing note | Correct table cells | Linked note | Saved English / kept |
| --- | --- | --- | --- | ---: | --- | ---: |
| Spanish reference | ✓ | ✓ | ✓ | 6/6 | Yes | 4 / 6 |
| Spanish current extraction | Split | Changed | ✓ | 0/6 | No | 7 / 0 |
| Spanish Myna | Changed | ✓ | ✓ | 6/6 | No | 4 / 11 |
| French reference | ✓ | ✓ | ✓ | 6/6 | Yes | 4 / 6 |
| French current extraction | ✓ | Split | ✓ | 0/6 | No | 6 / 0 |
| French Myna | ✓ | ✓ | ✓ | 5/6 | No | 4 / 12 |

- **Dates, names, numbers and negation.** The reference drafts preserved the
  two dates, accented names, key counts, gate numbers and both negations.
  Both extraction drafts preserved the dates, quantities and negations but
  kept the accent loss in `Lucia` and `Elodie`. The Spanish extraction
  split “North Pier” and reduced “Only the blue signal will be checked” to two
  fragments that omit the checking action. The French extraction split the
  red-light sentence across paragraphs and kept the complete statement.
  Both Myna drafts preserved the accented names, quantities, gate numbers,
  negations and sole action. In the Spanish draft Hy-MT3 added “Mon” to
  April 14, 2026, which was a Tuesday. The Myna input has no weekday.
  The French input already had `08:95` for Quai Sud. Translation preserved
  that cell and the Stage 4 warning giving the source time `08:05`.
- **Structure.** The reference retained semantic headings, emphasis and
  both resolving note links. The extraction draft titles and note markers
  were plain paragraphs, and neither extraction contained the table.
  Myna kept both headings as `h2` and preserved the tables and note prose.
  Its HTML had plain `[1]` markers and lost the original emphasis. Translation
  kept that structure without attaching the notes.
- **Coverage, formatting and retry.** Both reference and both Myna drafts
  kept six table cells in the source language, including numeric cells.
  Papercut marked those cells `unsupported-source` during the first pass.
  Myna's five Spanish and six French protected guidance blocks also counted
  as kept. Papercut labeled those English blocks “Original Spanish/French
  (untranslated),” which overstates how much remains in the source language.
  No run triggered automatic recovery, a formatting review marker or an
  eligible saved retry. The extraction drafts’ higher passage counts reflect
  line fragments, including OCR noise such as `LJ`.

## Reopen, export and source navigation

All six drafts reopened from the saved Library. The native paired ZIPs
included the exact imported HTML bytes, and the English HTML retained each
draft’s heading, table and preview structure. Chromium opened each export
directly from a local file and followed **Open Original** to the paired
input. In Papercut’s reader component, **View Original** focused the
corresponding reconstructed paragraph for both Myna drafts. The source page
link then showed the embedded PDF preview, and **Return to Draft** reopened
the English reader. The review index also links to the exact source PDFs.
The paired exports themselves carry the original HTML and its embedded
preview. The application’s native Save dialog and packaged WebViews were
outside this run.

The real-weight panel passed, along with 178 native translation regressions,
21 targeted frontend tests, type checking and the PDF extraction check.
[Verification data](../.cache/myna-ocr/stage5/review.json) ·
[Chromium checks](../.cache/myna-ocr/stage5/browser-check.json).

## Review gate

The existing translation pipeline is sufficient for a reviewed
PDF-derived English reading copy on these fixtures. A reader-facing option
should preserve the source warnings and give users an accurate account of
what still needs review. The incorrect weekday, unverified numeric cell,
retained tables and lost note links matter when judging a draft.

Keep Tesseract as default. The [OCR integration proposal](myna-ocr-integration.md)
places an installed, supported Myna under **Manage Models → OCR** and keeps
job, index and reader behavior shared. Stage 6 is the point to validate the
adapter against the real PDF text-layer contract. Stage 7 decides platform
support and distribution. Stage 5 was approved for
[Stage 6 adapter validation](myna-ocr-adapter.md).
