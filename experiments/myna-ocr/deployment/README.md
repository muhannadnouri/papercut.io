# Stage 7 measurements

The [deployment report](../../../docs/myna-ocr-native.md#model-distribution-and-maintenance) describes the
decision. [Measured results](results.json) record the offline inputs and
process bounds. Keep generated PDFs, weights and logs under the ignored
experiment cache.

From the repository root, use the pinned [Stage 1 environment](../README.md)
and [Stage 2 fixture output](../fixtures/README.md). Set `myna_python` to the
pinned Python interpreter. This repeats the two-page frozen operations scan.
PDFium may choose a new trailer identifier when saving, so compare output
against the run’s own input digest.

```bash
myna_stage7=.cache/myna-ocr/stage7-repro
mkdir -p "$myna_stage7"
"$myna_python" - "$myna_stage7" <<'PY'
from contextlib import closing
from pathlib import Path
import sys
import pypdfium2 as pdfium

root = Path(sys.argv[1])
for pages in (100, 500):
    with closing(pdfium.PdfDocument(".cache/myna-ocr/corpus/pdf/english-operations-scan.pdf")) as source, closing(pdfium.PdfDocument.new()) as repeated:
        assert len(source) == 2
        repeated.import_pages(source, pages=[index % 2 for index in range(pages)])
        with (root / f"operations-{pages}.pdf").open("xb") as stream:
            repeated.save(stream)
PY
for count in 100 500; do
  unshare --user --map-root-user --net "$myna_python" experiments/myna-ocr/run.py \
    "$myna_stage7/operations-$count.pdf" --models .cache/myna-ocr/repro/models \
    --out "$myna_stage7/stress-$count" --pages "$count" --threads 1 --timeout 240 || exit
done
```

For the compressed model size, stream the verified files in the model lock
through GNU tar and bzip2. The receipt excludes the interpreter and release
wrapper. The installed estimate counts the Stage 0 fallback
`site-packages` directory and the 46 model files.

```bash
awk 'NR > 1 {print $2}' experiments/myna-ocr/models.sha256 |
  tar --sort=name -C .cache/myna-ocr/repro/models -cf - -T - | bzip2 -6 | wc -c
```

To reproduce the reduced-model check, copy the Stage 1 runner and its model
lock into a scratch directory under the experiment cache. Omit entries
whose names begin with `math`, `glyphtree`, `formdet`, or `inl_gate` from
the copied lock and model folder. Run the four frozen PDFs listed in the
receipt with one CPU thread. Compare ordered line text, line geometry and
HTML to the full Stage 3 output.

For the initialization probe, an isolated Rust process used `ort`
`2.0.0-rc.13` with `std`, `api-17` and `load-dynamic`, seeded from the app
`Cargo.lock` for offline resolution. It passed the local Papercut Linux
runtime library's absolute path to `ort::init_from(...).commit()` and
initialized each ONNX graph with
`Session::builder()?.with_intra_threads(1)?.commit_from_file(graph)`.
For the indexed-page check, a fresh one-thread Myna fallback process opened
the original operations PDF with PDFium and called `page_from_pdf(pdf, 1)`.
The page index, dimensions, rotation, line IDs, pixel boxes, origins,
text and block-line order matched the second page from the full run.
