import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { ROOT } from '../lib/paths.js'

const count = value => Number.isSafeInteger(value) && value >= 0
const duration = value => Number.isFinite(value) && value >= 0
const ratio = value => value === null || (duration(value) && value <= 1)
const sha = value => typeof value === 'string' && /^[a-f0-9]{40}$/.test(value)
const label = value => typeof value === 'string' && /^[a-z0-9_-]{1,32}$/.test(value)

// Closed records protect the export boundary even when validating a file from disk.
// Keep raw assertions, stack traces, query text and hardware identifiers local.
function fields(value, rules) {
  assert(value && typeof value === 'object' && !Array.isArray(value), 'Expected record')
  assert.deepEqual(Object.keys(value).sort(), Object.keys(rules).sort(), 'Unexpected report fields')
  for (const [name, check] of Object.entries(rules)) {
    assert(check(value[name]), `Invalid ${name}`)
  }
  return true
}

const counts = {
  total: count,
  passed: count,
  failed: count,
  skipped: count,
  todo: count,
}
const tests = value => fields(value, counts)
const platform = {
  os: label,
  arch: label,
}
const rust = value => fields(value, {
  ...counts,
  ...platform,
  target: label,
  filtered: count,
})
const smoke = value => fields(value, {
  ...counts,
  ...platform,
  cases: cases => {
    assert(Array.isArray(cases) && cases.length && cases.length === value.total)
    const ids = new Set()
    const totals = {
      passed: 0,
      failed: 0,
      skipped: 0,
      todo: 0,
    }
    for (const item of cases) {
      fields(item, {
        id: id => typeof id === 'string' && /^DS-\d{3}$/.test(id),
        status: status => ['passed', 'failed', 'skipped', 'not-run'].includes(status),
        durationMs: duration,
      })
      assert(!ids.has(item.id))
      ids.add(item.id)
      totals[item.status === 'not-run' ? 'todo' : item.status]++
    }
    for (const key of Object.keys(totals)) {
      assert.equal(value[key], totals[key])
    }
    return true
  },
})
const quality = value => fields(value, {
  recallAt10: ratio,
  mrrAt10: ratio,
  ndcgAt10: ratio,
})
const search = value => fields(value, {
  corpusVersion: count,
  corpusSha256: hash => typeof hash === 'string' && /^[a-f0-9]{64}$/.test(hash),
  documents: count,
  sections: count,
  queries: count,
  sqliteBytes: count,
  os: label,
  arch: label,
  build: name => ['debug', 'release'].includes(name),
  peakRssKiB: size => size === null || count(size),
  document: quality,
  passage: quality,
  firstP95Ms: duration,
  warmP95Ms: duration,
})

export function validate(report) {
  const evaluation = report?.suite === 'search'
  fields(report, {
    schemaVersion: version => version === 1,
    suite: suite => ['frontend', 'chromium', 'search', 'rust', 'desktop-smoke'].includes(suite),
    sourceCommit: sha,
    collectedAt: stamp => typeof stamp === 'string' && new Date(stamp).toISOString() === stamp,
    status: status => evaluation ? status === 'measured' : ['passed', 'failed', 'skipped'].includes(status),
    summary: {
      search,
      rust,
      'desktop-smoke': smoke,
    }[report?.suite] ?? tests,
  })
  const s = report.summary
  if (evaluation) {
    assert(s.documents && s.sections && s.queries, 'Empty search evaluation')
  } else {
    assert.equal(s.total, s.passed + s.failed + s.skipped + s.todo, 'Inconsistent test totals')
    if (report.status !== 'failed') {
      assert.equal(s.failed, 0)
      if (report.suite === 'desktop-smoke') {
        assert.equal(s.todo, 0)
      }
      assert.equal(report.status, s.passed ? 'passed' : 'skipped')
    }
  }
  return report
}

export function vitestReport(raw, suite, commit, exitCode) {
  assert(['frontend', 'chromium'].includes(suite))
  assert.equal(typeof raw.success, 'boolean')
  assert(Array.isArray(raw.testResults))
  const summary = {
    total: raw.numTotalTests,
    passed: raw.numPassedTests,
    failed: raw.numFailedTests,
    skipped: raw.numPendingTests,
    todo: raw.numTodoTests,
  }
  // Collection errors can fail a file without producing a failed assertion.
  const failed = exitCode !== 0 || !raw.success || summary.failed || raw.testResults.some(file => file.status === 'failed')
  return validate({
    schemaVersion: 1,
    suite,
    sourceCommit: commit,
    collectedAt: new Date().toISOString(),
    status: failed ? 'failed' : summary.passed ? 'passed' : 'skipped',
    summary,
  })
}

function scores({ recallAt10, mrrAt10, ndcgAt10 }) {
  return {
    recallAt10,
    mrrAt10,
    ndcgAt10,
  }
}

export function searchReport(raw) {
  // Only the checked-in fixture is eligible. Never ingest --library exports.
  const bytes = readFileSync(join(ROOT, 'scripts/fixtures/search-v2/corpus.json'))
  assert.equal(raw.corpusSha256, createHash('sha256').update(bytes).digest('hex'), 'Unexpected search corpus')
  const fixture = JSON.parse(bytes)
  assert.equal(raw.corpusVersion, fixture.version)
  assert.equal(raw.corpus.documents, fixture.documents.length)
  assert.equal(raw.corpus.queries, fixture.queries.length)
  const { documents, sections, queries, sqliteBytes } = raw.corpus
  const { os, arch, build, peakRssKiB } = raw.device
  return validate({
    schemaVersion: 1,
    suite: 'search',
    sourceCommit: raw.sourceCommit,
    collectedAt: new Date().toISOString(),
    status: 'measured',
    summary: {
      corpusVersion: raw.corpusVersion,
      corpusSha256: raw.corpusSha256,
      documents,
      sections,
      queries,
      sqliteBytes,
      os,
      arch,
      build,
      peakRssKiB,
      document: scores(raw.metrics.all.document),
      passage: scores(raw.metrics.all.passage),
      firstP95Ms: raw.performance.firstMs.p95,
      warmP95Ms: raw.performance.warmPhases.total_ms.p95,
    },
  })
}

export function smokeReport(cases, sourceCommit) {
  const tally = status => cases.filter(item => item.status === status).length
  const summary = {
    os: process.platform,
    arch: process.arch,
    total: cases.length,
    passed: tally('passed'),
    failed: tally('failed'),
    skipped: tally('skipped'),
    todo: tally('not-run'),
    cases,
  }
  return validate({
    schemaVersion: 1,
    suite: 'desktop-smoke',
    sourceCommit,
    collectedAt: new Date().toISOString(),
    status: summary.failed || summary.todo ? 'failed' : summary.passed ? 'passed' : 'skipped',
    summary,
  })
}
