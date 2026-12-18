# Stage 5 translation comparison

This panel pairs each frozen Spanish and French scan with three HTML inputs.
It uses the authored gold, Papercut's Stage 3 plain extraction, and the Stage 4
reading-copy adapter. The French arm uses the verified Stage 4 file. The
Spanish arm runs that same adapter on the frozen fallback output.

The opt-in app acceptance test uses the native HTML import and translation
commands. It runs one translated draft per input, reopens stored reader HTML,
and builds the paired ZIP with Papercut's export code. The test creates an
isolated Library and a temporary hard link to the pinned model. Put its temp
directory on the model's filesystem.

From the repository root, set `myna_python` to the
[Stage 1 environment](../README.md) interpreter. Set `PAPERCUT_HY_MT3_MODEL` to
the installed catalog-pinned `Hy-MT3-7B-Q4_K_M.gguf` file.
Use the generated [Stage 3](../benchmark/README.md) and
[Stage 4](../reading-copy/README.md) artifacts.

```bash
myna_panel="$PWD/.cache/myna-ocr/stage5"
myna_tools=experiments/myna-ocr/translation

"$myna_python" "$myna_tools/prepare.py" --corpus .cache/myna-ocr/corpus-stage2 \
  --stage3 .cache/myna-ocr/stage3 --stage4 .cache/myna-ocr/stage4 --out "$myna_panel"
mkdir -p "$myna_panel/tmp"

unshare --user --map-root-user --net env TMPDIR="$myna_panel/tmp" \
  PAPERCUT_PDF_TRANSLATION_PANEL="$myna_panel" PAPERCUT_HY_MT3_MODEL="$PAPERCUT_HY_MT3_MODEL" \
  cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --offline \
  --features native-translation-llama compare_ocr_reading_copy_translations -- --ignored --nocapture

unshare --user --map-root-user --net bash -c \
  'ip link set lo up && node "$1/review.mjs" "$2" && exec node "$1/check_review.mjs" "$2"' \
  bash "$myna_tools" "$myna_panel"
```

Open the output `index.html` for all six exported drafts and their inputs.
`review.json` records structure, translation coverage and recovery events.
The browser test uses local Chromium and ChromeDriver for the reader's
comparison controls, exported HTML, and OCR prompt layout. It uses a local
fixture shell with Papercut's real reader component.
