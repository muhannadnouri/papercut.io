import {
  currentDesktopPlatform,
  desktopBuildEnv,
} from "../lib/desktop/platform.js"
import { ensureLinuxSharedResourceDir } from "../lib/desktop/linux.js"
import { run } from "../lib/process.js"
import { tauriCommand } from "../lib/tauri.js"

const platform = currentDesktopPlatform()
const windowsVulkan = platform === "windows" && process.arch === "x64"
if (platform === "linux") {
  ensureLinuxSharedResourceDir()
}
if (windowsVulkan && !process.env.VULKAN_SDK) {
  throw new Error("Run scripts/desktop/setup-windows-vulkan.ps1 in this PowerShell session before starting desktop development")
}

const features = [
  "native-tts-shared",
  platform === "linux" || windowsVulkan ? "native-translation-vulkan" : "native-translation-llama",
]
const { command, args } = tauriCommand(["dev", "--features", features.join(",")])
await run(command, args, {
  env: desktopBuildEnv(platform, process.env),
})
