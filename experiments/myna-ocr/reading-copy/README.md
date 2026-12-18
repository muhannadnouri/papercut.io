# Myna reading-copy prototype

The [Stage 4 report](../../../docs/myna-ocr-reading-copies.md) covers what the
five examples show. Start with the generated review index to open the four-way
comparisons. To try an example in Papercut, use its ordinary HTML import on
`reading.html`, then follow the “Source page” and “Back to reading page” links.
Keep `provenance.json` and `original.pdf` alongside the copy for source audits.
The extracted review ZIP works from a local folder.

From the repository root, use the [pinned Stage 1 Python environment](../README.md)
with the local model cache and the [frozen corpus and Stage 3 output](../benchmark/README.md).
For the importer check, use an existing Linux Papercut dev setup with
`node_modules`, `dist`, the TTS runtime, Cargo’s cached dependencies, Chromium
and ChromeDriver. The script archives committed app code and adds the import
test to that isolated copy under the ignored research cache.

```bash
myna_copy=experiments/myna-ocr/reading-copy
myna_output=.cache/myna-ocr/stage4-review-build
# Set myna_python to the Stage 1 virtual environment's bin/python.
unshare --user --map-root-user --net "$myna_python" "$myna_copy/make_examples.py" \
  --corpus .cache/myna-ocr/corpus-stage2 --stage3 .cache/myna-ocr/stage3 \
  --models .cache/myna-ocr/models --out "$myna_output"
bash "$myna_copy/check_import.sh" "$myna_output" --nocapture
unshare --user --map-root-user --net bash -c 'ip link set lo up && exec node "$@"' bash \
  "$myna_copy/check_reader.mjs" "$myna_output"
python "$myna_copy/bundle.py" "$myna_output"
```

Use a fresh output directory for generation. The browser step writes the
comparison frame, receipts and screenshots after the Rust import test writes
`papercut.html`. The partial control reruns Myna with `--pages 1`; the other
examples reuse the frozen Stage 3 fallback output. For a single PDF, run
`build_copy.py --help` for the input and output paths. It accepts Stage 1
fallback results, escaped plain HTML as the comparison baseline, and a JSON
file with `lang` and `dir` plus optional SHA-bound review annotations.
