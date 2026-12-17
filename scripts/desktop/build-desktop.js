import { copyFileSync, existsSync, mkdirSync } from "node:fs"
import { resolve } from "node:path"
import { ROOT, SRC_TAURI_DIR } from "../lib/paths.js"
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
const platform = currentDesktopPlatform()
const cuda = process.argv.includes("--cuda")
const windowsVulkan = platform === "windows" && process.arch === "x64" && !cuda
const vulkanRuntime = resolve(SRC_TAURI_DIR, "target/windows-vulkan-runtime")
const bundles = desktopBundles()
if (cuda && (!["linux", "windows"].includes(platform) || process.arch !== "x64")) {
  throw new Error("--cuda requires Linux or Windows x64")
}
if (windowsVulkan && (!process.env.VULKAN_SDK ||
  !["vulkan-1.dll", "VulkanRT-License.txt"].every(name => existsSync(resolve(vulkanRuntime, name))))) {
  throw new Error("Run scripts/desktop/setup-windows-vulkan.ps1 before building the Windows desktop installer")
}
const translationFeature = cuda ? "native-translation-cuda"
  : platform === "linux" || windowsVulkan ? "native-translation-vulkan" : "native-translation-llama"
const linkMode = isStatic ? "static" : "shared"
const ttsFeature = isStatic ? "native-tts-static" : "native-tts-shared"
const feature = [
  ttsFeature,
  ...(!isStatic ? ["experimental-search-embeddings"] : []),
  translationFeature,
].join(",")

prepareDesktopBuild(platform, { isStatic })
const env = desktopBuildEnv(platform, {
  ...process.env,
  // Cargo also links app_lib as a cdylib. nvcc needs PIC even for a static ggml archive.
  ...(cuda ? {
    CMAKE_POSITION_INDEPENDENT_CODE: "ON",
    // Tauri cleans its AppImage output before bundling, including other flavors.
    CARGO_TARGET_DIR: resolve(ROOT, process.env.CARGO_TARGET_DIR || "src-tauri/target", "cuda"),
  } : {}),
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
  if (platform === "windows" && (!isStatic || cuda || windowsVulkan)) {
    // Rust stages these verified DLLs before Tauri reads its resources. WiX also
    // scans siblings of app.exe, while NSIS needs each dependency declared.
    const dllDir = resolve(env.CARGO_TARGET_DIR || resolve(SRC_TAURI_DIR, "target"), "release", "deps")
    const names = isStatic ? [] : ["onnxruntime.dll", "onnxruntime_providers_shared.dll", "piper_phonemize_core.dll",
      "sherpa-onnx-c-api.dll", "sherpa-onnx-cxx-api.dll"]
    const resources = Object.fromEntries(names.map(name => [resolve(dllDir, name), name]))
    if (windowsVulkan) {
      // The app-local loader lets Windows start on a CPU-only machine without a system Vulkan runtime.
      resources[resolve(vulkanRuntime, "vulkan-1.dll")] = "vulkan-1.dll"
      resources[resolve(vulkanRuntime, "VulkanRT-License.txt")] = "licensing-vulkan/VulkanRT-License.txt"
    }
    if (cuda) {
      if (!env.CUDA_PATH) throw new Error("Set CUDA_PATH to the Windows CUDA 12.8 toolkit")
      // Tauri normalizes resource paths against its working drive. The toolkit
      // can live on a different drive, so stage its redistributables first.
      const cudaDir = resolve(SRC_TAURI_DIR, "target", "windows-cuda-runtime")
      mkdirSync(cudaDir, { recursive: true })
      for (const name of ["cudart64_12.dll", "cublas64_12.dll", "cublasLt64_12.dll"]) {
        const staged = resolve(cudaDir, name)
        copyFileSync(resolve(env.CUDA_PATH, "bin", name), staged)
        resources[staged] = name
      }
      resources[resolve(SRC_TAURI_DIR, "licensing-cuda/CUDA-12.8.txt")] = "licensing-cuda/CUDA-12.8.txt"
    }
    tauriArgs.push("--config", JSON.stringify({ bundle: { resources } }))
  }
  if (cuda && platform === "linux") tauriArgs.push("--config", "src-tauri/tauri.cuda.conf.json")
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
