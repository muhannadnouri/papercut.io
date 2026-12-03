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

// Wrapper flags stop at '--'; SDK runner arguments must remain untouched.
const rawArgs = process.argv.slice(2)
const runnerIndex = rawArgs.indexOf("--")
const buildArgs = runnerIndex < 0 ? rawArgs : rawArgs.slice(0, runnerIndex)
const runnerArgs = runnerIndex < 0 ? [] : rawArgs.slice(runnerIndex)
const nativeTts = buildArgs.includes("--native-tts")
const production = buildArgs.includes("--production")
const translationWorker = buildArgs.includes("--translation-worker")
const extraArgs = [...buildArgs.filter((arg) => arg !== "--native-tts" && arg !== "--translation-worker" && arg !== "--production"), ...runnerArgs]
if (production && (!nativeTts || translationWorker || extraArgs.length > 0)) {
  throw new Error("--production requires --native-tts and uses the fixed arm64 shipping features; use custom arguments without --production")
}

const args = extraArgs.length > 0
  ? extraArgs
  : nativeTts
    ? ["android", "build", "--apk", ...(production ? [] : ["--debug"]), "--target", SHERPA_DEFAULT_ANDROID_TAURI_TARGET, "--features", "native-tts-shared,experimental-search-embeddings"]
    : ["android", "build", "--apk", "--debug"]

// Tauri accepts repeated feature options; insert before any runner '--' without replacing custom features.
if (translationWorker) {
  if (args[0] !== "android" || args[1] !== "build") {
    throw new Error("--translation-worker requires an Android build command")
  }
  args.splice(2, 0, "--features", "native-translation")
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
