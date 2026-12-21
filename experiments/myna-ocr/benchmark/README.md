# Stage 3 benchmark

Run from the repository root after preparing the [Stage 1 model and Python
environment](../README.md) and [frozen corpus](../fixtures/README.md). This
benchmark uses the complete pinned Myna model snapshot with one thread and
the C helpers disabled. See the [results](../../../docs/myna-ocr-benchmark.md).

Use the repository's locked npm packages, Chromium, the matching ChromeDriver,
Rust and Linux network namespaces. Prepare the default npm PDF/OCR assets as shown
below. The projector calls Papercut's production search and narration code.
CI compiles it for pull requests that change the projector or its shared
Rust modules, and for full manual runs. CI does not run the OCR benchmark.
If needed, fetch the locked Rust dependencies before building offline.

```sh
myna_bench="$PWD/experiments/myna-ocr/benchmark"
myna_cache="$PWD/.cache/myna-ocr"
myna_corpus="$myna_cache/corpus"
myna_models="$myna_cache/repro/models"
myna_python="$myna_cache/repro/venv/bin/python"
myna_stage3=$(mktemp -d "$myna_cache/stage3.XXXXXX")

env -u PAPERCUT_PDF_OCR_FROM_SOURCE npm run prepare:pdf-assets
cargo build --locked --offline --manifest-path "$myna_bench/projector/Cargo.toml" \
  --target-dir "$myna_cache/projector-target"
export PYTHONDONTWRITEBYTECODE=1

unshare --user --map-root-user --net "$myna_python" "$myna_bench/myna.py" pdf \
  --corpus "$myna_corpus" --models "$myna_models" --out "$myna_stage3"
unshare --user --map-root-user --net bash -c \
  'ip link set lo up && exec node "$@"' bash \
  "$myna_bench/browser.mjs" "$myna_corpus" "$myna_stage3"
unshare --user --map-root-user --net "$myna_python" "$myna_bench/myna.py" raster \
  --corpus "$myna_corpus" --models "$myna_models" --out "$myna_stage3"

"$myna_cache/projector-target/debug/papercut-pdf-projection-benchmark" \
  "$myna_stage3/browser-pdf.json" > "$myna_stage3/papercut-projections.json"
unshare --user --map-root-user --net bash -c \
  'ip link set lo up && exec node "$@"' bash \
  "$myna_bench/browser.mjs" "$myna_corpus" "$myna_stage3" --retry
"$myna_python" "$myna_bench/score.py" "$myna_stage3" "$myna_corpus"
printf '%s\n' "$myna_stage3"
```

Run the measured arms sequentially. The browser uses a fresh ChromeDriver
session for each arm in a namespace with only loopback enabled. It serves
local assets and fixtures and runs headless Chromium with `--no-sandbox`
inside that namespace. The browser driver expects Chromium at
`/usr/bin/chromium` and ChromeDriver on `PATH`. Use only the pinned experiment
fixtures with this driver.

The browser imports Papercut's production PDF.js loader, import/readiness
path and OCR adapter. An in-memory IPC bridge supplies fixture bytes and
captures page sidecars. The standalone Rust executable calls the shipping
search and narration functions on those sidecars. The HTML baseline simply
escapes the existing search text and wraps each nonempty line in a paragraph.
The OCR retry diagnostic uses Papercut's existing Auto layout worker option
on the original saved rasters. It bypasses the UI's retry eligibility and
acceptance logic.

Outputs include per-page text scores and block checks in `scores.json`, a
flat `text-scores.csv`, original engine JSON, source checksums, PNG checksums,
uncorrected Myna HTML and the plain-HTML baseline. The scorer expects a
complete run and can be repeated on the same outputs. Put each new engine run
in a fresh directory. Results are local and ignored by Git.

To reproduce the output parity and browser memory replay, run the same
browser command with a fresh output directory and compare raster SHA-256 and
the sidecars. Timing and sampled memory can vary across runs.
