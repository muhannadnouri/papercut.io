import { beforeEach, expect, it, vi } from "vitest"

const readFileSync = vi.hoisted(() => vi.fn())
vi.mock("node:fs", () => ({ readFileSync }))

beforeEach(() => {
  vi.resetModules()
  readFileSync.mockReset()
})

it("keeps native library constants and Node configuration imports free of filesystem reads", async () => {
  readFileSync.mockImplementation(() => {
    throw new Error("unexpected filesystem read")
  })
  await import("../constants.js")
  await import("../android/constants.js")
  await import("../node-version.js")
  expect(readFileSync).not.toHaveBeenCalled()
})

it("reads the exact checkout pin on demand, ignoring trailing whitespace", async () => {
  readFileSync.mockReturnValue("22.24.0\n")
  const { readPinnedNodeVersion } = await import("../node-version.js")
  expect(readPinnedNodeVersion()).toBe("22.24.0")
  expect(readFileSync).toHaveBeenCalledWith(new URL("../../../.nvmrc", import.meta.url), "utf8")
})

it.each(["", "22", "lts/*", "22.24.0; echo unexpected"])("rejects a non-exact version: %j", async version => {
  readFileSync.mockReturnValue(version)
  const { readPinnedNodeVersion } = await import("../node-version.js")
  expect(() => readPinnedNodeVersion()).toThrow(".nvmrc must contain an exact Node.js version")
})

it("fails closed if the pin cannot be read rather than guessing a Node version", async () => {
  readFileSync.mockImplementation(() => {
    throw new Error("missing .nvmrc")
  })
  const { readPinnedNodeVersion } = await import("../node-version.js")
  expect(() => readPinnedNodeVersion()).toThrow("missing .nvmrc")
})
