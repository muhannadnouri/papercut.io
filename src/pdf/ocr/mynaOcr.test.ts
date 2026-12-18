import {
  expect,
  it,
  vi,
} from 'vitest'
import { invoke } from '@tauri-apps/api/core'
import { createNativeMynaPdfOcrEngine } from './mynaOcr'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))

it('uses the native model revision and closes without waiting for model opening', async () => {
  let finish: (revision: string) => void = () => {}
  const open = new Promise<string>(resolve => {
    finish = resolve
  })
  vi.mocked(invoke).mockImplementation(command => command === 'myna_ocr_start' ? open as never : Promise.resolve() as never)
  const engine = createNativeMynaPdfOcrEngine()
  const loading = engine.start?.()
  await engine.close()
  expect(invoke).toHaveBeenCalledTimes(2)
  const job = vi.mocked(invoke).mock.calls[0][1]
  expect(invoke).toHaveBeenLastCalledWith('myna_ocr_close', job)
  finish('revision-from-native')
  await loading
  expect(engine.modelRevision).toBe('revision-from-native')
})
