import {
  existsSync,
  mkdirSync,
} from "node:fs"
import { readPinnedNodeVersion } from "../node-version.js"
import {
  SHERPA_LINUX_SHARED_OUT_DIR,
  linuxSherpaSourceDir,
} from "../linux/constants.js"
import {
  runSync,
  shQuote,
  exitFromResult,
} from "../process.js"

export function prepareLinuxDesktopBuild() {
  if (isFlatpak() && !process.env.PAPERCUT_HOST_BUILD) {
    delegateToHost()
  }

  ensurePatchelf()
  ensureLinuxSharedResourceDir()
}

// Linux AppImage packaging needs NO_STRIP for hosts with newer ELF formats.
export function linuxDesktopEnv(baseEnv) {
  return {
    ...baseEnv,
    // Fedora and Debian use different bzip2 sonames. Link the crate's bundled copy.
    BZIP2_NO_PKG_CONFIG: "1",
    NO_STRIP: baseEnv.NO_STRIP ?? "1",
    ORT_LIB_LOCATION: baseEnv.ORT_LIB_LOCATION ?? linuxSherpaSourceDir(baseEnv),
  }
}

// Detect sandboxed editor terminals that cannot see host WebKitGTK/GTK.
function isFlatpak() {
  return existsSync("/.flatpak-info") || Boolean(process.env.FLATPAK_ID)
}

// linuxdeploy needs host libraries. Pass build switches as positional arguments so
// Flatpak preserves the selected bundles and features without shell interpolation.
// Pin Node in the host shell too: its nvm selection is independent of the editor.
function delegateToHost() {
  const command = `
set -eu
cd ${shQuote(process.cwd())}
# tauri-env.sh sets Flatpak pkg-config paths for direct in-sandbox Tauri
# commands. The delegated desktop build runs on the host, so remove those
# paths before compiling and before linuxdeploy probes host WebKitGTK/GTK.
unset PKG_CONFIG_PATH
unset PKG_CONFIG_SYSROOT_DIR
unset PKG_CONFIG_LIBDIR
export PAPERCUT_HOST_BUILD=1
export NO_STRIP=1
export NVM_DIR="$HOME/.nvm"
[ -s "$NVM_DIR/nvm.sh" ] && . "$NVM_DIR/nvm.sh"
if command -v nvm >/dev/null 2>&1; then
  nvm use ${shQuote(readPinnedNodeVersion())} >/dev/null
fi
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"
npm run desktop -- "$@"
`.trim()

  console.log("[desktop-build] Flatpak environment detected; running the desktop build on the host OS so linuxdeploy can resolve WebKitGTK.")
  const result = runSync("flatpak-spawn", ["--host", "bash", "-lc", command, "desktop", ...process.argv.slice(2)])
  exitFromResult(result, "[desktop-build] Failed to start host build: ")
}

// Tauri's GStreamer AppImage plugin patches each bundled plugin's runtime path.
function ensurePatchelf() {
  const result = runSync("patchelf", ["--version"], { stdio: "ignore" })
  if (!result.error && result.status === 0) {
    return
  }

  console.error("[desktop-build] patchelf is required to bundle AppImage audio. Install the documented Linux build dependencies and retry.")
  process.exit(1)
}

// Linux config always declares the shared-lib resource dir, even for static builds.
export function ensureLinuxSharedResourceDir() {
  // Tauri validates configured resource paths before bundle hooks run, so the
  // gitignored directory must exist even when the selected link mode is static.
  mkdirSync(SHERPA_LINUX_SHARED_OUT_DIR, { recursive: true })
}
