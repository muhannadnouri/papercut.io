import {
  expect,
  it,
  vi,
} from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { createNativeMynaPdfOcrEngine } from './mynaOcr'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

it('uses the native recognition version and closes without waiting for model opening', async () => {
  const version = {
    modelRevision: 'revision-from-native',
    layoutVersion: 2,
  }
  let finish: (info: typeof version) => void = () => {}
  const open = new Promise<typeof version>(resolve => {
    finish = resolve
  })
  vi.mocked(invoke).mockImplementation(command => command === 'myna_ocr_start' ? open as never : Promise.resolve() as never)
  const engine = createNativeMynaPdfOcrEngine()
  const loading = engine.start?.()
  await engine.close()
  expect(invoke).toHaveBeenCalledTimes(2)
  const job = vi.mocked(invoke).mock.calls[0][1]
  expect(invoke).toHaveBeenLastCalledWith('myna_ocr_close', job)
  finish(version)
  await loading
  expect(engine.modelRevision).toBe(version.modelRevision)
  expect(engine.layoutVersion).toBe(version.layoutVersion)
})
