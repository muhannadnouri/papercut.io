import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { checkAudit } from '../check-npm-audit.mjs'

const expiry = Date.parse('2027-01-06T04:15:00Z')

test('the CLI attempts npm audit and fails when npm is unavailable', () => {
  const script = fileURLToPath(new URL('../check-npm-audit.mjs', import.meta.url))
  const result = spawnSync(process.execPath, [script], {
    encoding: 'utf8',
    env: { PATH: '' },
  })
  assert.equal(result.status, 1)
  assert.match(result.stderr, /npm ENOENT/)
})

function fixture() {
  const packages = { '': { devDependencies: { webdriverio: '10.2.0' } } }
  const vulnerabilities = {}
  function add(name, via, severity = 'high') {
    const path = 'node_modules/' + name
    packages[path] = {
      dev: true,
      dependencies: Object.fromEntries(via.filter(item => typeof item === 'string').map(dep => [dep, '*'])),
    }
    vulnerabilities[name] = {
      name,
      severity,
      isDirect: name === 'webdriverio',
      nodes: [path],
      via,
    }
  }

  add('domutils', ['GHSA-42h4-gpjh-8xhf', 'GHSA-67qx-9g9r-35qr'].map(id => ({
    dependency: 'domutils',
    severity: 'high',
    url: 'https://github.com/advisories/' + id,
  })))
  packages['node_modules/domutils'].version = '3.2.2'
  vulnerabilities.domutils.via.push({ severity: 'moderate' })
  add('css-what', [], 'moderate')
  add('css-select', ['css-what', 'domutils'])
  add('cheerio-select', ['css-select', 'domutils'])
  add('htmlparser2', ['domutils'])
  add('cheerio', ['cheerio-select', 'htmlparser2', 'domutils'])
  add('webdriverio', ['cheerio'])

  const counts = {
    info: 0,
    low: 0,
    moderate: 1,
    high: 6,
    critical: 0,
    total: 7,
  }
  const report = {
    auditReportVersion: 2,
    vulnerabilities,
    metadata: { vulnerabilities: counts },
  }
  return {
    report,
    packages,
  }
}

test('accepts only the six high entries before the UTC cutoff and blocks them at expiry', () => {
  const { report, packages } = fixture()
  const high = ['domutils', 'css-select', 'cheerio-select', 'htmlparser2', 'cheerio', 'webdriverio']
  assert.deepEqual(checkAudit(report, packages, expiry - 1), {
    blocked: [],
    excepted: high,
  })
  assert.deepEqual(checkAudit(report, packages, expiry).blocked, high)
})

test('rejects changed versions, production use, new parents and extra copies', () => {
  for (const change of [
    ({ packages }) => { packages['node_modules/domutils'].version = '3.2.1' },
    ({ packages }) => { delete packages['node_modules/cheerio'].dev },
    ({ packages }) => { packages['node_modules/other'] = { dependencies: { domutils: '*' } } },
    ({ report }) => { report.vulnerabilities.domutils.nodes.push('node_modules/other/node_modules/domutils') },
    ({ report }) => { report.vulnerabilities.domutils.isDirect = true },
  ]) {
    const context = fixture()
    change(context)
    assert.equal(checkAudit(context.report, context.packages, expiry - 1).blocked.length, 6)
  }
})

test('fails closed on unrelated, missing, cyclic or mixed causes', () => {
  for (const cause of ['missing', 'webdriverio', { severity: 'high', url: 'other' }, { severity: 'critical' }]) {
    const { report, packages } = fixture()
    report.vulnerabilities.cheerio.via.push(cause)
    assert.deepEqual(checkAudit(report, packages, expiry - 1).blocked, ['cheerio', 'webdriverio'])
  }
  const { report, packages } = fixture()
  report.vulnerabilities.domutils.via[0].url = 'other'
  assert.equal(checkAudit(report, packages, expiry - 1).blocked.length, 6)
  report.vulnerabilities.domutils.via = [{ severity: 'moderate' }]
  assert.equal(checkAudit(report, packages, expiry - 1).blocked.length, 6)
})

test('blocks unrelated high and critical findings and rejects invalid reports', () => {
  const { report, packages } = fixture()
  const counts = report.metadata.vulnerabilities
  report.vulnerabilities.other = { severity: 'critical' }
  report.vulnerabilities.extra = { severity: 'high' }
  assert.throws(() => checkAudit(report, packages), /Invalid npm audit/)
  counts.total += 2
  counts.high++
  counts.critical++
  assert.deepEqual(checkAudit(report, packages, expiry - 1).blocked, ['other', 'extra'])
  assert.throws(() => checkAudit({ error: 'E503' }, packages), /Invalid npm audit/)
})

test('a clean audit still passes after expiry', () => {
  const { report } = fixture()
  report.vulnerabilities = {}
  Object.assign(report.metadata.vulnerabilities, {
    high: 0,
    moderate: 0,
    total: 0,
  })
  assert.deepEqual(checkAudit(report, {}, expiry).blocked, [])
})
