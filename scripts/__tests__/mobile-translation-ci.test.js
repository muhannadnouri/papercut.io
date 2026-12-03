import { readFileSync } from "node:fs"
import { expect, it } from "vitest"

it("leaves native translation out of the standard mobile build jobs", () => {
  const workflow = readFileSync(new URL("../../.github/workflows/ci.yml", import.meta.url), "utf8")
  for (const job of ["build-ios", "build-android"]) {
    const block = workflow.split("  " + job + ":")[1]?.split(/\n  [a-z-]+:\n/)[0]
    expect(block).toBeTruthy()
    expect(block).not.toContain("native-translation")
  }
})
