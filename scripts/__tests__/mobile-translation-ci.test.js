import { readFileSync } from "node:fs"
import { expect, it } from "vitest"

const workflow = readFileSync(new URL("../../.github/workflows/ci.yml", import.meta.url), "utf8")

// These assertions cover dispatch wiring. shipping-builds.test.js checks the effective native features.
it("uses the Android CPU release build for hosted packaging", () => {
  const android = workflow.split("\n  build-android:\n")[1]?.split(/\n  [a-z-]+:\n/)[0]
  expect(android).toContain("run: bash scripts/fdroid/build-android-release.sh")
  expect(android).not.toContain("--translation-trial")
})

it("uses the standard iOS simulator and device builds for hosted packaging", () => {
  const ios = workflow.split("\n  build-ios:\n")[1]?.split(/\n  [a-z-]+:\n/)[0]
  expect(ios).toContain("run: npm run ios:ci -- --native-tts")
  expect(ios).toMatch(/run: npm run ios:ci:device\s*\n/)
})
