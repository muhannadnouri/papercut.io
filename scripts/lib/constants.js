import { readFileSync } from "node:fs"

export const NODE_VERSION = readFileSync(new URL("../../.nvmrc", import.meta.url), "utf8").trim()
export const SHERPA_VERSION = "2.0.1"
export const SHERPA_REQUIRED_LIBS = ["libsherpa-onnx-c-api.so", "libonnxruntime.so"]

export const PIPER_VERSION = "1.5.9"
export const PIPER_SOURCE_REVISION = "dae4d2d831f9f0817355f7c0e8abd98c2fb0a49d"
