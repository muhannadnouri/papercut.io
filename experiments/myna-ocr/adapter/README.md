# Stage 6 OCR adapter acceptance

Use the [frozen corpus and Stage 3 fallback output](../benchmark/README.md).
The acceptance fixture checks the source and model pins, then sends PDF.js and
Myna output through Papercut’s recognition job. Its local bridge delegates
storage, SQLite search and narration to the native acceptance test in the
ordinary PDF module.

From the repository root on Linux, build the native test binary. Use the
executable path Cargo prints as `myna_test_binary`. Prepare the normal
Papercut browser PDF assets and have Chromium and ChromeDriver on PATH.

```bash
npm run prepare:pdf-assets
cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --offline \
  replay_ocr_reader_library --no-run

unshare --user --map-root-user --net bash -c 'ip link set lo up && exec node "$@"' bash \
  experiments/myna-ocr/adapter/check.mjs \
  .cache/myna-ocr/corpus-stage2 .cache/myna-ocr/stage3 \
  "$myna_test_binary" .cache/myna-ocr/stage6
```

The browser test writes the per-fixture receipts, gold geometry comparison
and OCR control screenshots into the output directory. The
[report](../../../docs/myna-ocr-adapter.md) describes the scope and findings.
