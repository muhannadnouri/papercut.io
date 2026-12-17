import { fileURLToPath } from 'node:url'
import { spawnSync } from 'node:child_process'
import {
  copyFileSync,
  mkdirSync,
  mkdtempSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  expect,
  it,
} from 'vitest'

it.each([
  [[], 'No desktop smoke cases found'],
  [['DS-001-reading.mjs'], 'Unknown desktop smoke case DS-999. Available: DS-001'],
  [['DS-001-reading.mjs', 'DS-001-import.mjs'], 'Invalid or duplicate desktop smoke case'],
  // With several --case flags, one unknown ID still stops the run before it builds.
  [['DS-001-reading.mjs'], 'Unknown desktop smoke case DS-999. Available: DS-001', ['--case', 'DS-001']],
  // An empty ID is unknown too; it must not skip every case and report a pass.
  [['DS-001-reading.mjs'], 'Unknown desktop smoke case . Available: DS-001', ['--case', '']],
])('rejects invalid selection before building with files %j', (files, message, before = []) => {
  // An isolated checkout exercises CLI discovery without touching real cases or launching Papercut.
  const root = mkdtempSync(join(tmpdir(), 'papercut-case-selection-'))
  try {
    const desktop = join(root, 'scripts', 'desktop')
    const cases = join(desktop, 'cases')
    mkdirSync(cases, { recursive: true })
    const runner = join(desktop, 'smoke-desktop.mjs')
    copyFileSync(new URL('../smoke-desktop.mjs', import.meta.url), runner)
    copyFileSync(new URL('../smoke-cleanup.mjs', import.meta.url), join(desktop, 'smoke-cleanup.mjs'))
    for (const file of files) {
      writeFileSync(join(cases, file), '')
    }
    const result = spawnSync(process.execPath, [runner, ...before, '--case', 'DS-999'], { encoding: 'utf8' })
    expect(result.status).toBe(1)
    expect(result.stderr).toContain(message)
    expect(result.stdout).toBe('')
  } finally {
    rmSync(root, {
      recursive: true,
      force: true,
    })
  }
})

it('rejects an explicitly requested translation smoke without the local inputs', () => {
  const runner = fileURLToPath(new URL('../smoke-desktop.mjs', import.meta.url))
  const result = spawnSync(process.execPath, [runner, '--case', 'DS-016'], {
    encoding: 'utf8',
    env: { ...process.env, PAPERCUT_SMOKE_LIBRARY: '', PAPERCUT_TRANSLATION_SMOKE_MODEL: '' },
  })
  expect(result.status).toBe(1)
  expect(result.stderr).toContain('DS-016 requires Linux and existing paths')
  expect(result.stdout).toBe('')
})

it.each(['[]', '[null]', '{}'])('rejects invalid phases %s before starting a driver', phases => {
  const report = mkdtempSync(join(tmpdir(), 'papercut-phases-'))
  try {
    const file = join(report, 'case.mjs')
    writeFileSync(file, 'export const phases = ' + phases)
    const result = spawnSync(process.execPath, [fileURLToPath(new URL('../smoke-worker.mjs', import.meta.url)), 'unused', report, file], { encoding: 'utf8' })
    expect(result.status).toBe(1)
    expect(result.stderr).toContain('must export a nonempty array of phase functions')
    expect(result.stdout).not.toContain('passed')
  } finally {
    rmSync(report, {
      recursive: true,
      force: true,
    })
  }
})
