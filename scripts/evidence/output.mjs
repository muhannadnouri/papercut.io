import {
  mkdirSync,
  mkdtempSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { ROOT } from '../lib/paths.js'
import { validate } from './report.mjs'

// Keep CI uploads outside the checkout and isolate retries from stale raw reports.
export function runDirectory(suite) {
  const base = process.env.GITHUB_ACTIONS === 'true' && process.env.RUNNER_TEMP
    ? join(process.env.RUNNER_TEMP, 'papercut-evidence')
    : join(ROOT, '.cache/evidence')
  mkdirSync(base, { recursive: true })
  return mkdtempSync(join(base, suite + '-'))
}

export function saveReport(directory, report) {
  const output = join(directory, 'results.json')
  writeFileSync(output, JSON.stringify(validate(report), null, 2) + '\n', {
    flag: 'wx',
    mode: 0o600,
  })
  console.log(output)
}
