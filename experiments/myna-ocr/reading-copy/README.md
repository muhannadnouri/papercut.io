# Myna reading-copy prototype

The [Stage 4 report](../../../docs/myna-ocr-benchmark.md#reading-copies-and-translation) covers what the
five examples show. Start with the generated review index to open the four-way
comparisons. To try an example in Papercut, use its ordinary HTML import on
`reading.html`, then follow the “Source page” and “Back to reading page” links.
Keep `provenance.json` and `original.pdf` alongside the copy for source audits.
The extracted review ZIP works from a local folder.

From the repository root, use the [pinned Stage 1 Python environment](../README.md)
with the local model cache and the [frozen corpus and Stage 3 output](../benchmark/README.md).
The [Stage 7 review tree](https://github.com/muhannadnouri/papercut.io/tree/b3d5dc0575eca791ae31b7e1402d7d4f53c339e5/experiments/myna-ocr/reading-copy)
contains the importer and Chromium checks used to produce `papercut.html`,
the browser receipts and the screenshots. Use that tree to rerun those checks
and assemble the four-way review ZIP.

```bash
myna_copy=experiments/myna-ocr/reading-copy
myna_cache="$PWD/.cache/myna-ocr"
myna_stage4="$myna_cache/stage4"
# Set myna_stage3 to the benchmark output directory before running.
# Set myna_python to the Stage 1 virtual environment's bin/python.
unshare --user --map-root-user --net "$myna_python" "$myna_copy/make_examples.py" \
  --corpus "$myna_cache/corpus" --stage3 "$myna_stage3" \
  --models "$myna_cache/repro/models" --out "$myna_stage4"
```

Use a fresh output directory for generation. The partial control reruns Myna
with `--pages 1`. The other
examples reuse the frozen Stage 3 fallback output. For a single PDF, run
`build_copy.py --help` for the input and output paths. It accepts Stage 1
fallback results, escaped plain HTML as the comparison baseline, and a JSON
file with `lang` and `dir` plus optional SHA-bound review annotations.
