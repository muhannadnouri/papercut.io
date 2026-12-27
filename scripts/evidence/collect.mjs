import {
  execFileSync,
  spawnSync,
} from 'node:child_process'
import {
  mkdirSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { join } from 'node:path'
import { ROOT } from '../lib/paths.js'
import {
  searchReport,
  validate,
  vitestReport,
} from './report.mjs'

const read = path => JSON.parse(readFileSync(path, 'utf8'))

// Per-run directories prevent a failed invocation from reusing old measurements.
function collect(suite, input) {
  const base = join(ROOT, '.cache/evidence')
  mkdirSync(base, { recursive: true })
  const directory = mkdtempSync(join(base, suite + '-'))
  const raw = join(directory, 'raw.json')
  const output = join(directory, 'results.json')
  try {
    const search = suite === 'search'
    const commit = search ? null : execFileSync('git', ['rev-parse', 'HEAD'], {
      cwd: ROOT,
      encoding: 'utf8',
    }).trim()
    const selection = suite === 'frontend' ? ['--exclude', '**/*.browser.test.ts'] : ['--no-file-parallelism', '.browser.test.ts']
    const args = search
      ? ['scripts/search/search-eval.mjs', raw]
      : ['node_modules/vitest/vitest.mjs', 'run', ...selection, '--reporter=default', '--reporter=json', '--outputFile', raw]
    const child = input ? { status: 0 } : spawnSync(process.execPath, args, {
      cwd: ROOT,
      stdio: 'inherit',
    })
    if (child.error) {
      throw child.error
    }
    process.exitCode = child.status ?? 1
    if (child.status === null || (search && child.status !== 0)) {
      throw new Error('Runner did not complete')
    }
    const report = search ? searchReport(read(input ?? raw)) : vitestReport(read(raw), suite, commit, child.status)
    if (report.status === 'failed' && !process.exitCode) {
      process.exitCode = 1
    }
    writeFileSync(output, JSON.stringify(report, null, 2) + '\n', {
      flag: 'wx',
      mode: 0o600,
    })
    console.log(output)
  } finally {
    rmSync(raw, { force: true })
  }
}

const [command, path, ...extra] = process.argv.slice(2)
try {
  if (command === 'validate' && path && !extra.length) {
    validate(read(path))
    console.log('Valid Papercut evidence v1')
  } else if (!extra.length && (command === 'search' || (['frontend', 'chromium'].includes(command) && !path))) {
    collect(command, path)
  } else {
    throw new Error('Usage: node scripts/evidence/collect.mjs frontend | chromium | search [fixture-report.json] | validate results.json')
  }
} catch (error) {
  console.error('Evidence collection failed:', error.message)
  process.exitCode ||= 1
}
