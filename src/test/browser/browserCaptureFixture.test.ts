import { EventEmitter } from 'node:events'
import {
  expect,
  it,
  vi,
} from 'vitest'
import { runBrowserFixture } from './browserCaptureFixture'

const spawn = vi.hoisted(() => vi.fn())
vi.mock('node:child_process', () => ({
  spawn,
  execFileSync: vi.fn(),
}))

it('preserves the deadline error when Chromium exits during a wheel delay', async () => {
  vi.useFakeTimers()
  try {
    const child = new EventEmitter()
    const output = new EventEmitter()
    const write = vi.fn((request: string) => {
      const { id, method } = JSON.parse(request.slice(0, -1))
      const result = {
        result: {
          value: {
            x: 10,
            y: 20,
          },
        },
      }
      const reply = () => output.emit('data', Buffer.from(JSON.stringify({
        id,
        result,
      }) + '\0'))
      // Leave 100 ms on the fixture clock before the 200 ms wheel delay.
      if (method === 'Input.dispatchMouseEvent') {
        setTimeout(reply, 14_900)
      } else {
        reply()
      }
    })
    spawn.mockReturnValue({
      on: child.on.bind(child),
      once: child.once.bind(child),
      stdio: [null, null, null, Object.assign(new EventEmitter(), { write }), output],
      kill: () => {
        child.emit('exit')
        child.emit('close')
      },
    })
    const result = runBrowserFixture('fixture', 'scroll.html', {
      width: 320,
      mobile: true,
      wheelSteps: 1,
    })
    const failure = expect(result).rejects.toThrow('Browser fixture timed out')
    await vi.advanceTimersByTimeAsync(15_100)
    expect(write).toHaveBeenLastCalledWith(expect.stringContaining('Input.dispatchMouseEvent'))
    await failure
  } finally {
    vi.useRealTimers()
  }
})
