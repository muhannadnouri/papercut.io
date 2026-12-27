import {
  execFileSync,
  spawnSync,
} from 'node:child_process'
import {
  readFileSync,
  rmSync,
} from 'node:fs'
import { join } from 'node:path'
import {
  runDirectory,
  saveReport,
} from './output.mjs'
import { ROOT } from '../lib/paths.js'
import {
  searchReport,
  validate,
  vitestReport,
} from './report.mjs'

const read = path => JSON.parse(readFileSync(path, 'utf8'))

function collect(suite, input) {
  const directory = runDirectory(suite)
  const raw = join(directory, 'raw.json')
  try {
    const search = suite === 'search'
    const commit = search ? null : execFileSync('git', ['rev-parse', 'HEAD'], {
      cwd: ROOT,
      encoding: 'utf8',
    }).trim()
    const selection = suite === 'frontend' ? ['--exclude', '**/*.browser.test.ts'] : ['--no-file-parallelism', '.browser.test.ts']
    // Explicit reporters replace Vitest defaults, including PR failure annotations.
    const reporters = ['--reporter=default', '--reporter=json']
    if (process.env.GITHUB_ACTIONS === 'true') {
      reporters.push('--reporter=github-actions')
    }
    const args = search
      ? ['scripts/search/search-eval.mjs', raw]
      : ['node_modules/vitest/vitest.mjs', 'run', ...selection, ...reporters, '--outputFile', raw]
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
    saveReport(directory, report)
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
