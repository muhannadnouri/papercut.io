import {
  currentDesktopPlatform,
  desktopBuildEnv,
} from "../lib/desktop/platform.js"
import { ensureLinuxSharedResourceDir } from "../lib/desktop/linux.js"
import { run } from "../lib/process.js"
import { tauriCommand } from "../lib/tauri.js"

const platform = currentDesktopPlatform()
if (platform === "linux") {
  ensureLinuxSharedResourceDir()
}

const features = [
  "native-tts-shared",
  platform === "linux" ? "native-translation-vulkan" : "native-translation-llama",
]
const { command, args } = tauriCommand(["dev", "--features", features.join(",")])
await run(command, args, {
  env: desktopBuildEnv(platform, process.env),
})
