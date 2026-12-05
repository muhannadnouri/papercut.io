#!/usr/bin/env bash
set -euo pipefail

test_name=$1
mode=$2
log="evidence/$mode.log"
"$TESTBIN" "$test_name" --ignored --test-threads=1 --nocapture 2>&1 | tee "$log"
grep -q 'test result: ok. 1 passed;' "$log"

case "$mode" in
  cpu)
    ! grep -E 'offloaded [1-9][0-9]*/[0-9]+ layers to GPU' "$log" || exit 1
    ;;
  accelerated)
    if grep -Fq '(Metal GPU) acceleration=true' "$log"; then
      grep -E 'offloaded [1-9][0-9]*/[0-9]+ layers to GPU' "$log" | tee -a "$GITHUB_STEP_SUMMARY"
    elif grep -Fxq 'device_count=0' evidence/metal.log; then
      echo 'The hosted VM exposes zero Metal devices. Accelerated translation used CPU fallback.' | tee -a "$GITHUB_STEP_SUMMARY"
    else
      echo 'macOS enumerated Metal hardware, but the job selected CPU.' | tee -a "$GITHUB_STEP_SUMMARY"
      exit 1
    fi
    ;;
esac
