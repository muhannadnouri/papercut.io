import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import test from 'node:test'
import { ROOT } from '../lib/paths.js'
import {
  searchReport,
  validate,
  vitestReport,
} from './report.mjs'

const commit = 'a'.repeat(40)
const vitest = {
  success: true,
  numTotalTests: 3,
  numPassedTests: 1,
  numFailedTests: 0,
  numPendingTests: 1,
  numTodoTests: 1,
  testResults: [{
    status: 'passed',
    name: '/private/path',
    message: 'sensitive',
  }],
}

test('omit raw diagnostics and preserve failure even when assertions passed', () => {
  const report = vitestReport(vitest, 'frontend', commit, 0)
  assert.equal(report.status, 'passed')
  assert.doesNotMatch(JSON.stringify(report), /private|sensitive/)
  assert.equal(vitestReport(vitest, 'frontend', commit, 1).status, 'failed')
  const collectionError = {
    ...vitest,
    testResults: [{ status: 'failed' }],
  }
  assert.equal(vitestReport(collectionError, 'frontend', commit, 0).status, 'failed')
  const skipped = {
    ...vitest,
    numPassedTests: 0,
    numPendingTests: 2,
  }
  assert.equal(vitestReport(skipped, 'chromium', commit, 0).status, 'skipped')
  assert.throws(() => vitestReport({
    ...vitest,
    numFailedTests: 1,
  }, 'frontend', commit, 1))
})

test('reject unknown versions, ambiguous provenance, raw fields and dishonest totals', () => {
  const report = vitestReport(vitest, 'frontend', commit, 0)
  for (const patch of [{ schemaVersion: 2 }, { sourceCommit: 'main' }, { debug: true },
    {
      summary: {
        ...report.summary,
        total: -1,
      },
    }, {
      summary: {
        ...report.summary,
        path: 'sensitive',
      },
    }]) {
    assert.throws(() => validate({
      ...report,
      ...patch,
    }))
  }
})

test('preserve null grades and measured zeroes, reject private or malformed reports', () => {
  const bytes = readFileSync(join(ROOT, 'scripts/fixtures/search-v2/corpus.json'))
  const fixture = JSON.parse(bytes)
  const scores = {
    recallAt10: 0,
    mrrAt10: null,
    ndcgAt10: 0.5,
    excerpt: 'sensitive',
  }
  const raw = {
    sourceCommit: commit,
    corpusVersion: fixture.version,
    corpusSha256: createHash('sha256').update(bytes).digest('hex'),
    corpus: {
      queries: fixture.queries.length,
      documents: fixture.documents.length,
      sections: 34,
      sqliteBytes: 100,
    },
    device: {
      os: 'linux',
      arch: 'x86_64',
      build: 'debug',
      peakRssKiB: null,
      cpu: 'sensitive',
    },
    metrics: {
      all: {
        document: scores,
        passage: scores,
      },
    },
    performance: {
      firstMs: { p95: 2 },
      warmPhases: { total_ms: { p95: 0 } },
    },
    queries: ['sensitive'],
  }
  const report = searchReport(raw)
  assert.equal(report.status, 'measured')
  assert.equal(report.summary.document.mrrAt10, null)
  assert.equal(report.summary.warmP95Ms, 0)
  assert.doesNotMatch(JSON.stringify(report), /sensitive/)
  assert.throws(() => searchReport({
    ...raw,
    corpusSha256: 'b'.repeat(64),
  }))
  assert.throws(() => searchReport({
    sourceCommit: commit,
    queries: [],
  }))
  scores.recallAt10 = 1.2
  assert.throws(() => searchReport(raw))
})
