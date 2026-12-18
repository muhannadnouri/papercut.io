#!/usr/bin/env bash
set -euo pipefail

prototype_dir=$(cd -- "$(dirname -- "$0")" && pwd)
repo=$(git -C "$prototype_dir" rev-parse --show-toplevel)
examples=$(realpath "$1")
shift
cache="$repo/.cache/myna-ocr"
target="$repo/src-tauri/target"
mkdir -p "$cache"
sandbox=$(mktemp -d "$cache/reader-import.XXXXXX")
git -C "$repo" archive HEAD src-tauri scripts/fixtures | tar -x -C "$sandbox"
ln -s "$repo/dist" "$sandbox/dist"
ln -s "$repo/src-tauri/tts/runtime" "$sandbox/src-tauri/tts/runtime"
cp "$prototype_dir/check_import.rs" "$sandbox/src-tauri/src/document_uploads/myna_stage4_import.rs"
printf '\n#[cfg(test)]\n#[path = "myna_stage4_import.rs"]\nmod myna_stage4_import;\n' \
  >> "$sandbox/src-tauri/src/document_uploads/pipeline.rs"

cd "$sandbox/src-tauri"
MYNA_COPY_EXAMPLES="$examples" CARGO_TARGET_DIR="$target" cargo test --lib --locked --offline \
  myna_stage4_imports_reading_copies -- "$@"
