import { readFileSync } from "node:fs"
import { expect, it } from "vitest"

const workflow = readFileSync(new URL("../../.github/workflows/ci.yml", import.meta.url), "utf8")

// These assertions cover dispatch wiring. shipping-builds.test.js checks the effective native features.
it("runs the normal Android release build and gates the Vulkan trial on manual dispatch", () => {
  const android = workflow.split("\n  build-android:\n")[1]?.split(/\n  [a-z-]+:\n/)[0]
  expect(android).toContain("run: bash scripts/fdroid/build-android-release.sh")
  const trialSteps = android.split("      - name: ").filter(step => step.includes("--translation-trial"))
  expect(trialSteps).toHaveLength(1)
  expect(trialSteps[0]).toContain("if: github.event_name == 'workflow_dispatch' && inputs.translation_trials")
  expect(trialSteps[0]).toContain("npm run android:apk:native-tts -- --translation-trial")
})

it("passes translation features to the iOS device check only when trials are requested", () => {
  const ios = workflow.split("\n  build-ios:\n")[1]?.split(/\n  [a-z-]+:\n/)[0]
  expect(ios).toContain("run: npm run ios:ci -- --native-tts")
  const trialSteps = ios.split("      - name: ").filter(step => step.includes("--features native-translation"))
  expect(trialSteps).toHaveLength(1)
  expect(trialSteps[0]).toContain("npm run ios:ci:device -- ${{ inputs.translation_trials && '--features native-translation-llama' || '' }}")
})
