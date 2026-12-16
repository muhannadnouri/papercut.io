import { readFileSync } from "node:fs"
import { expect, it } from "vitest"

it("leaves native translation out of the standard mobile build jobs", () => {
  const workflow = readFileSync(new URL("../../.github/workflows/ci.yml", import.meta.url), "utf8")
  for (const job of ["build-ios", "build-android"]) {
    const block = workflow.split("  " + job + ":")[1]?.split(/\n  [a-z-]+:\n/)[0]
    expect(block).toBeTruthy()
    const trialSteps = block.split("      - name: ").filter(step =>
      /--translation-trial|--features native-translation/.test(step)
    )
    expect(trialSteps).toHaveLength(1)
    if (job === "build-ios") {
      expect(trialSteps[0]).toContain("inputs.translation_trials && '--features native-translation-llama' || ''")
    } else {
      expect(trialSteps[0]).toContain("if: github.event_name == 'workflow_dispatch' && inputs.translation_trials")
    }
  }
})
