import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import {
  mkdtempSync,
  readFileSync,
  readdirSync,
  rmSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { ROOT } from '../lib/paths.js'
import {
  smokeReport,
  validate,
} from './report.mjs'

test('smoke distinguishes omitted, skipped and interrupted cases', () => {
  const cases = ['passed', 'skipped', 'failed', 'not-run'].map((status, i) => ({
    id: 'DS-00' + i,
    status,
    durationMs: 0,
  }))
  const report = smokeReport(cases, 'a'.repeat(40))
  assert.equal(report.status, 'failed')
  assert.equal(report.summary.total, 4)
  assert.equal(report.summary.todo, 1)
  assert.equal(report.summary.skipped, 1)
  assert.throws(() => validate({
    ...report,
    status: 'passed',
  }))
  assert.throws(() => smokeReport([cases[0], cases[0]], report.sourceCommit))
  assert.throws(() => smokeReport([{
    ...cases[0],
    log: 'private',
  }], report.sourceCommit))
  assert.equal(smokeReport(cases.slice(0, 2), report.sourceCommit).status, 'passed')
})

// Exercise the subprocess boundary on the Linux checks runner without compiling Rust.
test('forward Cargo flags and exit codes, export only counts', { skip: process.platform === 'win32' }, t => {
  const dir = mkdtempSync(join(tmpdir(), 'evidence-test-'))
  t.after(() => rmSync(dir, {
    recursive: true,
    force: true,
  }))
  writeFileSync(join(dir, 'cargo'), `#!/bin/sh
echo "$*"
echo private >&2
echo "$LINE"
exit "$CODE"
`, { mode: 0o700 })
  function run(code, line, expected) {
    const result = spawnSync(process.execPath, ['scripts/evidence/cargo.mjs', 'lib', '--lib', '--', '--ignored'], {
      cwd: ROOT,
      encoding: 'utf8',
      env: {
        ...process.env,
        PATH: dir + ':' + process.env.PATH,
        GITHUB_ACTIONS: 'true',
        RUNNER_TEMP: dir,
        CODE: String(code),
        LINE: line,
      },
    })
    assert.equal(result.status, code, result.stderr)
    assert.match(result.stdout, /^test --lib -- --ignored/)
    assert.match(result.stderr, /private/)
    if (!expected) {
      assert.match(result.stderr, /unavailable/)
      assert.doesNotMatch(result.stdout, /results.json/)
      return
    }
    const file = result.stdout.trim().split('\n').at(-1)
    const raw = readFileSync(file, 'utf8')
    assert.doesNotMatch(raw, /private|ignored/)
    const report = validate(JSON.parse(raw))
    assert.equal(report.status, expected)
    return report.summary
  }
  const ok = 'test result: ok. 3 passed; 0 failed; 2 ignored; 0 measured; 8 filtered out; finished in 0.01s'
  const summary = run(0, ok, 'passed')
  assert.equal(summary.total, 5)
  assert.equal(summary.filtered, 8)
  assert.equal(summary.skipped, 2)
  assert.equal(run(101, ok.replace('ok.', 'FAILED.').replace('0 failed', '1 failed'), 'failed').failed, 1)
  assert.equal(run(101, 'compile error', 'failed').total, 0)
  run(0, ok.replace('3 passed', '0 passed'), 'skipped')
  run(0, 'unknown output')
  assert.equal(readdirSync(join(dir, 'papercut-evidence')).length, 4)
})
