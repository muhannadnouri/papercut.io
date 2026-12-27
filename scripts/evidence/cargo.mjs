import {
  execFileSync,
  spawn,
} from 'node:child_process'
import { createInterface } from 'node:readline'
import { once } from 'node:events'
import {
  runDirectory,
  saveReport,
} from './output.mjs'

const [target, ...args] = process.argv.slice(2)
if (!/^[a-z0-9_-]{1,32}$/.test(target ?? '')) {
  throw Error('Expected a suite label followed by cargo test arguments')
}
const sourceCommit = execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
const summary = {
  target,
  os: process.platform,
  arch: process.arch,
  total: 0,
  passed: 0,
  failed: 0,
  skipped: 0,
  todo: 0,
  filtered: 0,
}

// Stable libtest has no stable JSON reporter. Each wrapped CI command selects
// one harness. Forward diagnostics unchanged and retain only its final counts.
const child = spawn('cargo', ['test', ...args], { stdio: ['inherit', 'pipe', 'inherit'] })
child.stdout.pipe(process.stdout, { end: false })
const lines = createInterface({
  input: child.stdout,
  crlfDelay: Infinity,
})
let found = false
lines.on('line', line => {
  const match = /^test result: (?:ok|FAILED)\. (\d+) passed; (\d+) failed; (\d+) ignored; \d+ measured; (\d+) filtered out;/.exec(line)
  if (match) {
    found = true
    const [passed, failed, skipped, filtered] = match.slice(1).map(Number)
    Object.assign(summary, {
      passed,
      failed,
      skipped,
      filtered,
      total: passed + failed + skipped,
    })
  }
})
const [code] = await once(child, 'close')
process.exitCode = code ?? 1
if (!found && code === 0) {
  // A changed output format must never invent a green or skipped test run.
  console.warn('No libtest summary recognized. Rust evidence unavailable.')
} else {
  try {
    saveReport(runDirectory('rust-' + target), {
      schemaVersion: 1,
      suite: 'rust',
      sourceCommit,
      collectedAt: new Date().toISOString(),
      status: code !== 0 || summary.failed ? 'failed' : summary.passed ? 'passed' : 'skipped',
      summary,
    })
  } catch (error) {
    console.error(error.message)
    process.exitCode ||= 1
  }
}
