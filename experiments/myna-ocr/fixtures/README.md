# Stage 2 fixture corpus

The [manifest](manifest.json) freezes 25 PDFs and 30 pages, including one
password-protected page and one malformed input with no valid pages. It records
SHA-256 for each input source, generated PDF and reference file. The
[ground truth](ground-truth.json) records logical page text, block order and
structure before running the parser. Generated PDFs, downloaded images and
reference exports live in the ignored Papercut cache.

| Cases | Coverage |
| --- | --- |
| `native-columns`, `native-unicode`, `east-pier`, `arabic-source-ocr` | Reused Papercut fixtures for inline runs, columns, Unicode wraps and English/Arabic scans. |
| `english-operations` and `english-operations-scan` | Paired native and clean raster pages with headings, lists, table spans, a footnote across pages, a continued paragraph, repeated furniture, a figure and an equation. |
| `academic-columns`, `hybrid-cargo` | Two-column prose in an academic layout and a dispatch with recognizably different native and raster content on the same page. |
| `arabic-book`, `arabic-book-degraded`, `arabic-mixed` | Paired two-page vocalized Arabic book-style fixtures and a mixed Arabic/English page with both digit systems and both base directions. |
| `spanish-notice`, `french-notice` and their `-scan` variants | Same-source HTML, native PDF and clean raster PDF. Gold includes exact times, names, counts, negation, table cells and a linked note. |
| `historical-alice`, `historical-basmala`, `phone-title-page` | Real acceptance samples. A low-resolution 1865 title leaf, a calligraphic fragment from an 1885 scan, and a title crop from a physical iPhone 5 photo of a 1745 printing. |
| `english-phone-simulated`, `rotated-scan`, `blank` | Seeded perspective distortion, shadow, blur and noise in a controlled pair, a true 90° PDF rotation, and a blank page. |
| `malformed`, `encrypted`, `misleading-text`, `corrupt-tounicode` | Parse failure, password-required failure, plausible false invisible text, and a damaged Unicode map. The last two controls render the same pixels as their intact counterparts. |

## Build and verify

Run from the repository root on the pinned Linux x86-64 CPython 3.12 setup.
Prepare a separate fixture-generation environment. Inference uses the existing
Stage 1 wheel lock. Setup below downloads only wheels and three pinned public image
sources. All PDF creation and verification runs offline.

```sh
myna_fixtures="$PWD/experiments/myna-ocr/fixtures"
myna_cache="$PWD/.cache/myna-ocr"
myna_archive="$myna_cache/corpus-sources"
mkdir -p "$myna_archive"
uv venv --python 3.12 --seed "$myna_cache/fixture-venv"
myna_python="$myna_cache/fixture-venv/bin/python"
"$myna_python" -m pip install --require-hashes --only-binary=:all: \
  -r "$myna_fixtures/requirements-linux-x86_64-py312.txt"

"$myna_python" - "$myna_fixtures/manifest.json" "$myna_archive" <<'PY'
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

manifest, directory = map(Path, sys.argv[1:])
for item in json.loads(manifest.read_text())["sources"].values():
    if "url" not in item:
        continue
    destination = directory / item["filename"]
    temporary = destination.with_suffix(".part")
    subprocess.run(["curl", "--fail", "--location", "--silent", "--show-error",
                    "--user-agent", "Papercut OCR research fixture retrieval",
                    item["url"], "-o", str(temporary)], check=True)
    if sha256(temporary.read_bytes()).hexdigest() != item["sha256"]:
        temporary.unlink()
        raise SystemExit(f"Source changed: {destination.name}")
    temporary.replace(destination)
PY

unshare --user --map-root-user --net "$myna_python" "$myna_fixtures/build.py" \
  --sources "$myna_archive" --out "$myna_cache/corpus"
```

Use a fresh `--out` path for each replay. The builder checks every source hash
before generation and rejects differences from the frozen output manifest. It
uses PDFium to verify page counts, source object types, blank content, rotation
and failure classes. It also compares the rotated page to the expected rotated
raster and checks pixel identity for the misleading and corrupted text-layer
controls. The fixture password is `papercut-fixture` for positive verification.

## Ground-truth conventions

- Each document has zero-based pages. Each block is `[id, role, content,
  optional metadata]` in expected reading order. A repeated block ID across two
  successive pages identifies the continued paragraph. `header` and `footer`
  are separate from body prose. List content is an ordered sequence of items.
  Table cells are `[tag, text]` or `[tag, text, rowspan, colspan]`.
- The manifest's `pages` array maps input page indices to the referenced
  ground-truth pages. Variants use shared gold. For the password-required and
  malformed cases, grade error handling separately from OCR.
- Reference HTML for English, Spanish and French comes from the same authored
  gold. It joins the continued paragraph, links the note, preserves table spans
  and marks emphasis. Spanish and French gold also record meaning checks in English.
  `reference/geometry.json` stores selected block envelopes in top-origin PDF page
  points as `[x0, y0, x1, y1]`. Arabic clean cases use font line bounds. These are
  block or line envelopes. Use manual review or finer annotation for word and
  glyph alignment. Degraded and rotated derivatives have no copied geometry.
- Keep deterministic regression and real acceptance results separate. For Stage 3
  compare OCR only on identical rasters and keep a separate whole-PDF comparison.
  Use logical text order, NFC and an explicit whitespace policy. Report the Arabic
  diacritic-sensitive and base-letter comparisons separately. The historical
  calligraphy has base-letter gold only. The Unicode fixture documents the glyph
  fallback and hyphen exclusions for raster scoring. Keep punctuation, case,
  digit order, names and numbers available for separate fidelity checks.
- Use the Stage 1 [fallback runner](../README.md) without `--native`. The model
  snapshot and reference thread count are in the manifest. Stage 2 freezes the
  inputs. The first paired scoring run belongs to Stage 3.

## Provenance and attribution

Authored fixtures and reused Papercut files follow the [repository MIT
license](../../../LICENSE.md). Atkinson Hyperlegible and Noto Naskh Arabic are used
under their repository [Atkinson OFL](../../../public/fonts/reader/atkinson-hyperlegible/OFL.txt)
and [Noto OFL](../../../public/fonts/reader/noto-naskh-arabic/OFL.txt). The
manifest pins the exact font files and links each external artifact to its record.

- Lewis Carroll, 1865 `Alice’s Adventures in Wonderland` title leaf. The source
  record identifies the reproduction as public domain. [Wikimedia Commons source](https://commons.wikimedia.org/w/index.php?title=File:AlicesAdventuresInWonderlandTitlePage.jpg&oldid=1049133031)
- Calligraphy from the title page of Richard F. Burton’s 1885 `Book of the
  Thousand Nights and a Night`. The source record marks it public domain.
  The transparent scan excerpt is composited onto white.
  [Wikimedia Commons source](https://commons.wikimedia.org/w/index.php?title=File:The_Book_of_the_Thousand_Nights_and_a_Night_%281885%29_-_title_page_-_arabic_text.png&oldid=875151507)
- `An Enquiry into the Foundation of the English Constitution`, Samuel Squire,
  1745. Photograph by Wikimedia Commons contributor Sgconlaw, taken on an
  iPhone 5 in 2014. The fixture crops the top of the title page and embeds it
  in a PDF. The printed text is public domain. The photo and its cropped PDF
  adaptation are CC BY-SA 4.0. Carry this credit, the source link, license and
  crop description when sharing that adaptation.
  [Wikimedia Commons source](https://commons.wikimedia.org/w/index.php?title=File:Samuel_Squire%2C_An_Enquiry_into_the_Foundation_of_the_English_Constitution_%281745%2C_title_page%29_-_20141127.jpg&oldid=1241428097)
  · [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/)
