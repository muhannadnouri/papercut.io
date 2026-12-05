#!/usr/bin/env bash
set -euo pipefail
mkdir -p ios-evidence
bundle=io.papercut.app
app=$(find src-tauri/gen/apple "$HOME/Library/Developer/Xcode/DerivedData" -type d -path '*/Products/Applications/*.app' -print -quit)
test -d "$app"
xcodebuild -version > ios-evidence/runner.txt
uname -a >> ios-evidence/runner.txt
xcrun simctl list devices available --json > "$RUNNER_TEMP/ios-devices.json"
udid=$(jq -er '[.devices | to_entries[] | select(.key | contains("iOS")) | .value[] | select(.name | startswith("iPhone"))][0].udid' "$RUNNER_TEMP/ios-devices.json")
jq --arg udid "$udid" '.devices | to_entries[] | select(any(.value[]; .udid == $udid)) | {runtime:.key, device:(.value[] | select(.udid == $udid) | .name)}' "$RUNNER_TEMP/ios-devices.json" >> ios-evidence/runner.txt
xcrun simctl bootstatus "$udid" -b
xcrun simctl install "$udid" "$app"
data=$(xcrun simctl get_app_container "$udid" "$bundle" data)
docs="$data/Documents"
mkdir -p "$docs"
printf '%s\n' '<html lang="es"><head><title>La casa</title></head><body><p>El gato duerme en la casa.</p><p>La puerta está abierta.</p></body></html>' > "$docs/spanish.html"
python3 - "$docs/french.epub" <<'PY'
import sys, zipfile
with zipfile.ZipFile('src-tauri/tests/fixtures/translation/reader-trial/fr-chapter.epub') as source, zipfile.ZipFile(sys.argv[1], 'w') as target:
    for item in source.infolist():
        value = source.read(item)
        if item.filename == 'chapter.xhtml':
            value = b'<html xmlns="http://www.w3.org/1999/xhtml" lang="fr"><head><title>Le chien</title></head><body><p>Le chien boit de l\'eau.</p><p>La porte est ouverte.</p></body></html>'
        target.writestr(item, value)
PY

report="$docs/qualification.jsonl"
collect() {
  [[ ! -f "$report" ]] || cp "$report" ios-evidence/events.jsonl
  [[ ! -f "$docs/qualification-native.log" ]] || cp "$docs/qualification-native.log" ios-evidence/native.log
  xcrun simctl io "$udid" screenshot ios-evidence/reader.png >/dev/null 2>&1 || true
}
trap collect EXIT
launch() {
  SIMCTL_CHILD_PAPERCUT_IOS_QUALIFICATION=1 SIMCTL_CHILD_PAPERCUT_TRANSLATION_DEVICE_LOG=1 \
    xcrun simctl launch --console "$udid" "$bundle" > "ios-evidence/$1.log" 2>&1 &
  launch_pid=$!
}
wait_stage() {
  local stage=$1 deadline=$((SECONDS + $2))
  while (( SECONDS < deadline )); do
    if [[ -s "$report" ]]; then
      if jq -es 'any(.[]; .stage == "failed")' "$report" >/dev/null; then tail -8 "$report"; return 1; fi
      if jq -es --arg stage "$stage" 'any(.[]; .stage == $stage)' "$report" >/dev/null; then return 0; fi
    fi
    kill -0 "$launch_pid" || { tail -35 ios-evidence/*.log; return 1; }
    sleep 2
  done
  echo "Timed out waiting for $stage" >&2
  return 1
}
launch translation
wait_stage ready 180
parent=$(jq -r 'select(.stage == "ready") | .modelParent' "$report" | head -1)
python3 - "$parent" "$data" <<'PY'
import pathlib, sys
assert pathlib.Path(sys.argv[1]).resolve().is_relative_to(pathlib.Path(sys.argv[2]).resolve()), sys.argv[1:]
PY
modeldir="$parent/translation/models/hy-mt3-1.8b-q4-k-m"
mkdir -p "$modeldir"
name=Hy-MT3-1.8B-Q4_K_M.gguf
url="https://huggingface.co/tencent/Hy-MT3-1.8B-GGUF/resolve/02969629feae5b30a9c084179517a5de188f8862/$name"
curl -fsSL --retry 3 -o "$modeldir/weights.part" "$url?run=$GITHUB_RUN_ID-$GITHUB_RUN_ATTEMPT"
printf '%s  %s\n' bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942 "$modeldir/weights.part" | shasum -a 256 -c -
mv "$modeldir/weights.part" "$modeldir/$name"
printf '%s\n' "$url" 'SHA-256 bae6e591103654ff43ef0de7d1492f6e6df1f955505f6bb2cc52e86fc399a942 verified' > ios-evidence/model.txt
wait_stage kill-after-checkpoint 1800
wait "$launch_pid" || true
launch recovered
wait_stage cold-resume 180
wait_stage restart 2700
xcrun simctl terminate "$udid" "$bundle"
wait "$launch_pid" || true
launch reader
wait_stage passed 180
python3 - "$report" "$docs/qualification-native.log" <<'PY'
import json, re, sys
from pathlib import Path
rows = [json.loads(line) for line in Path(sys.argv[1]).read_text().splitlines()]
log = Path(sys.argv[2]).read_text(errors='replace')
for stored in (r for r in rows if r['stage'] in ('cancelled', 'stored')):
    job = stored['jobId']
    lines = log.splitlines()
    def marker(line, stage):
        if 'IOS-QUALIFICATION ' not in line:
            return False
        try:
            record = json.loads(line.split('IOS-QUALIFICATION ', 1)[1])
        except ValueError:
            return False
        return record.get('stage') == stage and record.get('jobId') == job
    start = next(i for i, line in enumerate(lines) if marker(line, 'begin'))
    end = next(i for i, line in enumerate(lines[start + 1:], start + 1) if marker(line, stored['stage']))
    placement = [line for line in lines[start:end] if re.search(r'offloaded \d+/\d+ layers|model buffer size', line, re.I)]
    print(job, *placement, sep='\n')
    actual_gpu = any(re.search(r'offloaded [1-9]\d*/\d+ layers', line, re.I) for line in placement)
    assert actual_gpu == stored['expectedGpu'], (job, placement)
PY
