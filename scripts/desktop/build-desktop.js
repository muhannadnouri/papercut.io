import {
  currentDesktopPlatform,
  desktopBuildEnv,
  prepareDesktopBuild,
  prepareDesktopBundleResources,
} from "../lib/desktop/platform.js"
import {
  runSync,
  exitFromResult,
} from "../lib/process.js"
import { tauriCommand } from "../lib/tauri.js"
import { productionBuildRevision } from "../lib/build-revision.js"

const isStatic = process.argv.includes("--static")
const translationEnabled = !process.argv.includes("--no-translation")
const bundles = desktopBundles()
const linkMode = isStatic ? "static" : "shared"
const ttsFeature = isStatic ? "native-tts-static" : "native-tts-shared"
const feature = [
  ttsFeature,
  ...(!isStatic ? ["experimental-search-embeddings"] : []),
  ...(translationEnabled ? ["native-translation-ctranslate2", "native-translation-llama"] : []),
].join(",")
const platform = currentDesktopPlatform()

prepareDesktopBuild(platform, { isStatic })
const env = desktopBuildEnv(platform, {
  ...process.env,
  PAPERCUT_BUILD_REVISION: productionBuildRevision(),
  PAPERCUT_NATIVE_TTS_LINK: linkMode,
})

await prepareDesktopBundleResources(platform, {
  linkMode,
  feature,
  env,
})
runTauriBuild(env, bundles)

function runTauriBuild(env, bundles) {
  const tauriArgs = ["build", "--features", feature]
  if (bundles) {
    tauriArgs.push("--bundles", bundles)
  }
  const { command, args } = tauriCommand(tauriArgs)
  const result = runSync(command, args, { env })
  exitFromResult(result, "[desktop-build] Failed to start Tauri build: ")
}

// Use Tauri's configured bundles unless a caller requests a narrower bundle set.
function desktopBundles() {
  const index = process.argv.indexOf("--bundles")
  if (index >= 0) {
    const value = process.argv[index + 1]
    if (!value || value.startsWith("--")) {
      console.error("[desktop-build] --bundles requires a Tauri bundle list, for example: --bundles appimage")
      process.exit(1)
    }
    return value
  }
  return process.env.PAPERCUT_DESKTOP_BUNDLES || ""
}
