import { readFileSync } from "node:fs"

// Read only at the build boundary that needs the pin; importing native runtime
// constants must not touch the filesystem. Resolve relative to this module so
// callers in a different working directory still use this checkout's .nvmrc.
export function readPinnedNodeVersion() {
  const version = readFileSync(new URL("../../.nvmrc", import.meta.url), "utf8").trim()
  // Releases need an exact version, not an nvm alias or a moving semver range.
  if (!/^\d+\.\d+\.\d+$/.test(version)) {
    throw new Error(".nvmrc must contain an exact Node.js version (major.minor.patch)")
  }
  return version
}
