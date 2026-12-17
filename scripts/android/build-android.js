import assert from "node:assert/strict"
import { createHash } from "node:crypto"
import {
  existsSync,
  readFileSync,
} from "node:fs"
import { join } from "node:path"
import { ROOT } from "../lib/paths.js"
import {
  androidProductionEnv,
  runTauriAndroidBuild,
} from "../lib/android/build-env.js"
import {
  PAGEFIND_SOURCE_REVISION,
  PAGEFIND_WASM_PATH_PREFIX,
  SHERPA_DEFAULT_ANDROID_ABI,
  SHERPA_DEFAULT_ANDROID_RUST_TARGET,
  SHERPA_DEFAULT_ANDROID_TAURI_TARGET,
} from "../lib/android/constants.js"
import {
  androidSherpaLibDir,
  clearAndroidSherpaLibs,
  ensureAndroidSherpaLibs,
} from "../lib/android/sherpa.js"

// Keep the separator with the runner arguments so Tauri does not parse them as build options.
const rawArgs = process.argv.slice(2)
const runnerIndex = rawArgs.indexOf("--")
const buildArgs = runnerIndex < 0 ? rawArgs : rawArgs.slice(0, runnerIndex)
const runnerArgs = runnerIndex < 0 ? [] : rawArgs.slice(runnerIndex)
const nativeTts = buildArgs.includes("--native-tts")
const production = buildArgs.includes("--production")
const translationTrial = buildArgs.includes("--translation-trial")
const extraArgs = buildArgs.filter((arg) => arg !== "--translation-trial" && arg !== "--native-tts" && arg !== "--production")
if (translationTrial && (production || extraArgs.length || runnerArgs.length)) throw new Error("--translation-trial uses the fixed arm64 debug APK")
if (production && (!nativeTts || extraArgs.length || runnerArgs.length)) {
  throw new Error("--production requires --native-tts and uses the fixed arm64 shipping features; use custom arguments without --production")
}

const features = nativeTts ? ["native-tts-shared", "experimental-search-embeddings"] : []
// CPU is the qualified mobile backend. Keep Vulkan in the separately selectable device trial.
features.push(translationTrial ? "native-translation-vulkan" : "native-translation-llama")
const defaultArgs = [
  "android", "build", "--apk",
  ...(production ? [] : ["--debug"]),
  "--target", SHERPA_DEFAULT_ANDROID_TAURI_TARGET, "--features", features.join(","),
]
const args = [...(extraArgs.length ? extraArgs : defaultArgs), ...runnerArgs]

// NDK r30 headers require an API-versioned clang target, including during bindgen.
if (!extraArgs.length) {
  process.env.ANDROID_PLATFORM = "android-26"
  if (translationTrial) process.env.CMAKE_PROJECT_INCLUDE = join(ROOT, "scripts/android/translation-headers.cmake")
  const key = "BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android"
  process.env[key] = [process.env[key], "--target=aarch64-linux-android26"].filter(Boolean).join(" ")
}

if (nativeTts) {
  await runNativeTtsAndroidBuild(args)
} else {
  await clearAndroidSherpaLibs()
  await runTauriAndroidBuild(args)
}

// Production uses fixed arm64/TTS/search arguments; custom Tauri args replace defaults and can otherwise drop features.
async function runNativeTtsAndroidBuild(args) {
  process.env.SHERPA_ONNX_LIB_DIR ||= join(ROOT, ".cache/android-production/source-arm64")
  process.env.SHERPA_REQUIRE_SOURCE = "1"
  const abi = SHERPA_DEFAULT_ANDROID_ABI
  const rustTarget = SHERPA_DEFAULT_ANDROID_RUST_TARGET
  const libDir = androidSherpaLibDir(abi)

  await ensureAndroidSherpaLibs()

  if (!existsSync(join(libDir, "libsherpa-onnx-c-api.so"))) {
    throw new Error("Missing Android sherpa native libraries at " + libDir)
  }
  const pagefindDirectory = join(ROOT, ".cache/android-production/source-pagefind")
  const pagefind = join(pagefindDirectory, "pagefind")
  if (production) {
    const receiptPath = join(pagefindDirectory, "source-receipt.json")
    const rebuild = " Run scripts/fdroid/build-android-release.sh first."
    assert(existsSync(pagefind) && existsSync(receiptPath), "Missing source-built Pagefind or its receipt." + rebuild)
    const receipt = JSON.parse(readFileSync(receiptPath, "utf8"))
    assert.equal(receipt.tools?.filePrefix, PAGEFIND_WASM_PATH_PREFIX, "Missing Pagefind built with normalized WASM paths." + rebuild)
    assert.equal(receipt.sources?.pagefind, PAGEFIND_SOURCE_REVISION, "Pagefind source revision differs from the release pin." + rebuild)
    const binary = readFileSync(pagefind)
    assert(binary.length > 0, "Empty source-built Pagefind binary." + rebuild)
    assert.deepEqual(receipt.artifacts?.pagefind, {
      bytes: binary.length,
      sha256: createHash("sha256").update(binary).digest("hex"),
    }, "Pagefind binary differs from its receipt." + rebuild)
  }

  console.log("[sherpa-android-build] SHERPA_ONNX_LIB_DIR=" + libDir)
  console.log("[sherpa-android-build] voice and embedding models are downloaded on demand; Arabic preprocessing is embedded")
  console.log("[sherpa-android-build] target=" + rustTarget)
  await runTauriAndroidBuild(args, {
    ...(production ? {
      ...androidProductionEnv(),
      PAPERCUT_PDF_OCR_FROM_SOURCE: "1",
      PAGEFIND_EXTENDED_BINARY_PATH: pagefind,
    } : {}),
    SHERPA_ONNX_LIB_DIR: libDir,
    ORT_LIB_LOCATION: libDir,
  })
}
