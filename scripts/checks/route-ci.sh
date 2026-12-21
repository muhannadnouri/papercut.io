#!/usr/bin/env bash
set -euo pipefail
android_packaging=false
code_checks=false
desktop_packaging=false
desktop_smoke=false
ios_packaging=false
pdf_projector=false
silma_runtime=false

# Write every output so a skipped job and a failed routing step stay distinguishable.
emit_outputs() {
  echo "android_packaging=$android_packaging" >> "$GITHUB_OUTPUT"
  echo "code_checks=$code_checks" >> "$GITHUB_OUTPUT"
  echo "desktop_packaging=$desktop_packaging" >> "$GITHUB_OUTPUT"
  echo "desktop_smoke=$desktop_smoke" >> "$GITHUB_OUTPUT"
  echo "ios_packaging=$ios_packaging" >> "$GITHUB_OUTPUT"
  echo "pdf_projector=$pdf_projector" >> "$GITHUB_OUTPUT"
  echo "silma_runtime=$silma_runtime" >> "$GITHUB_OUTPUT"
}

if [ "$EVENT_NAME" = "workflow_dispatch" ]; then
  code_checks=true
  case "$VALIDATION_SCOPE" in
    full)
      pdf_projector=true
      android_packaging=true
      desktop_packaging=true
      ios_packaging=true
      silma_runtime=true
      ;;
    desktop-smoke)
      # The dedicated smoke matrix builds the checkout once per OS.
      code_checks=false
      desktop_smoke=true
      ;;
    desktop)
      desktop_packaging=true
      ;;
    mobile)
      android_packaging=true
      ios_packaging=true
      ;;
    silma-runtime)
      silma_runtime=true
      ;;
    cheap)
      ;;
    *)
      echo "Unsupported validation_scope: $VALIDATION_SCOPE" >&2
      exit 1
      ;;
  esac
  emit_outputs
  exit 0
fi

if [ "$EVENT_NAME" = "schedule" ]; then
  code_checks=true
  emit_outputs
  exit 0
fi

# Read NUL-delimited Git paths so whitespace and non-ASCII filenames route correctly.
while IFS= read -r -d '' path; do
  printf 'Changed: %q\n' "$path"
  case "$path" in
    experiments/myna-ocr/benchmark/projector/* | src-tauri/src/document_uploads/pdf/narration.rs | src-tauri/src/document_uploads/pdf/page_text.rs)
      pdf_projector=true
      ;;
  esac
  # Keep the required workflow present, but skip its runner-heavy job
  # only for known content/metadata surfaces that cannot affect the app.
  case "$path" in
    src-tauri/licensing/*)
      code_checks=true
      ;;
    *.md | \
    .github/FUNDING.yml | \
    RELEASE_NOTES/* | \
    docs/* | \
    site/*)
      ;;
    *)
      code_checks=true
      ;;
  esac
  case "$path" in
    # Narrow platform helpers take their own routes below. Other shared helpers
    # still fan out because packaging scripts across platforms can import them.
    scripts/lib/desktop/* | scripts/lib/linux/* | scripts/lib/macos/* | \
    scripts/lib/android/* | scripts/lib/ios/*)
      ;;
    .github/workflows/ci.yml | \
    scripts/checks/route-ci.sh | \
    package.json | \
    package-lock.json | \
    .cargo/config.toml | \
    src-tauri/Cargo.toml | \
    src-tauri/Cargo.lock | \
    src-tauri/build.rs | \
    src-tauri/build/* | \
    src-tauri/tests/* | \
    src-tauri/tauri.conf.json | \
    src-tauri/licensing/* | \
    src-tauri/plugins/* | \
    src-tauri/src/* | \
    src-tauri/tts/* | \
    scripts/lib/* | \
    scripts/search/build-search-index.js)
      android_packaging=true
      desktop_packaging=true
      ios_packaging=true
      ;;
  esac
  # App code a user can reach: run the fast desktop smoke group on the PR.
  case "$path" in
    index.html | \
    package-lock.json | \
    vite.config.ts | \
    src/* | \
    src-tauri/Cargo.lock | \
    src-tauri/tauri.conf.json | \
    src-tauri/plugins/* | \
    src-tauri/src/* | \
    scripts/desktop/* | \
    scripts/lib/desktop/* | scripts/lib/linux/* | scripts/lib/macos/*)
      desktop_smoke=true
      ;;
  esac
  case "$path" in
    src-tauri/icons/ios/*)
      ;;
    src-tauri/windows-app-manifest.xml | \
    src-tauri/tauri.windows.conf.json | \
    src-tauri/tauri.linux.conf.json | \
    src-tauri/tauri.macos.conf.json | \
    src-tauri/Entitlements.plist | \
    src-tauri/icons/* | \
    scripts/desktop/build-desktop.js | \
    scripts/desktop/copy-* | \
    scripts/desktop/verify-* | \
    scripts/desktop/setup-windows-*.ps1 | \
    scripts/desktop/test-windows-install.ps1 | \
    .github/workflows/windows-install.yml | \
    scripts/lib/desktop/* | \
    scripts/lib/linux/* | \
    scripts/lib/macos/* | \
    scripts/lib/windows/*)
      desktop_packaging=true
      ;;
  esac
  case "$path" in
    scripts/android/build-android.js | \
    scripts/android/assemble-source-archive.js | \
    scripts/android/prepare-license-notices.js | \
    scripts/android/verify-android-apk.js | \
    scripts/fdroid/* | \
    scripts/pdf/prepare-pdf-assets.js | \
    vite.config.ts | \
    .github/actions/setup-android-build/* | \
    src-tauri/tauri.android.conf.json | \
    src-tauri/gen/android/* | \
    scripts/checks/check-mobile-provider-inference*.mjs | \
    scripts/checks/__tests__/check-mobile-provider-inference*.mjs | \
    scripts/lib/android/*)
      android_packaging=true
      ;;
  esac
  case "$path" in
    .github/actions/setup-ios-build/* | \
    src-tauri/tauri.ios.conf.json | \
    src-tauri/gen/apple/* | \
    src-tauri/icons/ios/* | \
    scripts/ios/build-ios.js | \
    scripts/ios/check-ios-device-build.js | \
    scripts/checks/check-mobile-provider-inference*.mjs | \
    scripts/checks/__tests__/check-mobile-provider-inference*.mjs | \
    scripts/lib/ios/*)
      ios_packaging=true
      ;;
  esac
  case "$path" in
    sidecars/silma/* | \
    scripts/silma/prepare-silma-sidecar.js | \
    scripts/silma/package-silma-runtime-pack.js | \
    src-tauri/tts/silma-runtime-packs.json | \
    .github/workflows/ci.yml | \
    scripts/checks/route-ci.sh | \
    .github/workflows/silma-runtime.yml)
      silma_runtime=true
      ;;
  esac
done
emit_outputs
