import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

const advisories = new Set([
  'https://github.com/advisories/GHSA-42h4-gpjh-8xhf',
  'https://github.com/advisories/GHSA-67qx-9g9r-35qr',
])
const expires = Date.parse('2027-01-06T04:15:00Z')
const lowerSeverities = ['info', 'low', 'moderate']

// Only the desktop smoke driver's Cheerio subtree may inherit these findings.
// Check the lockfile too. npm's audit effects can omit intermediate parents.
const parents = {
  domutils: ['cheerio', 'cheerio-select', 'css-select', 'htmlparser2'],
  'css-select': ['cheerio-select'],
  'cheerio-select': ['cheerio'],
  htmlparser2: ['cheerio'],
  cheerio: ['webdriverio'],
  webdriverio: [],
}

function isSmokeTree(packages) {
  if (!packages['']?.devDependencies?.webdriverio || packages['node_modules/domutils']?.version !== '3.2.2') {
    return false
  }
  for (const [name, allowed] of Object.entries(parents)) {
    if (packages['node_modules/' + name]?.dev !== true ||
        !allowed.every(parent => packages['node_modules/' + parent]?.dependencies?.[name])) {
      return false
    }
    for (const [path, pkg] of Object.entries(packages)) {
      if (pkg.dependencies?.[name] && !allowed.some(parent => path === 'node_modules/' + parent)) {
        return false
      }
    }
  }
  return true
}

export function checkAudit(report, packages, now = Date.now()) {
  const { vulnerabilities, metadata, auditReportVersion, error } = report
  if (error || auditReportVersion !== 2 || !vulnerabilities ||
      typeof vulnerabilities !== 'object' || Array.isArray(vulnerabilities) ||
      !packages || typeof packages !== 'object') {
    throw new Error('Invalid npm audit report or lockfile')
  }

  const entries = Object.entries(vulnerabilities)
  const severities = [...lowerSeverities, 'high', 'critical']
  if (entries.some(([, entry]) => !severities.includes(entry?.severity))) {
    throw new Error('Invalid npm audit severity')
  }
  for (const severity of severities) {
    if (metadata?.vulnerabilities?.[severity] !== entries.filter(([, entry]) => entry?.severity === severity).length) {
      throw new Error(`Invalid npm audit count for ${severity}`)
    }
  }
  if (metadata.vulnerabilities.total !== entries.length) {
    throw new Error('Invalid npm audit total')
  }

  // npm combines direct advisories and package names in via. Keep moderate
  // causes visible without letting them qualify a package for the exception.
  function tracesOnlyToException(name) {
    const entry = vulnerabilities[name]
    if (!Object.hasOwn(parents, name) || entry?.name !== name || entry.severity !== 'high' ||
        entry.isDirect !== (name === 'webdriverio') || !Array.isArray(entry.nodes) ||
        entry.nodes.length !== 1 || entry.nodes[0] !== 'node_modules/' + name ||
        !Array.isArray(entry.via)) {
      return false
    }

    let hasAllowedHigh = false
    for (const cause of entry.via) {
      const inherited = typeof cause === 'string'
      const severity = inherited ? vulnerabilities[cause]?.severity : cause?.severity
      if (lowerSeverities.includes(severity)) {
        continue
      }
      if (severity !== 'high') {
        return false
      }
      if (inherited) {
        if (!Object.hasOwn(parents, cause) || !parents[cause].includes(name) || !tracesOnlyToException(cause)) {
          return false
        }
      } else if (name !== 'domutils' || cause.dependency !== name || !advisories.has(cause.url)) {
        return false
      }
      hasAllowedHigh = true
    }
    return hasAllowedHigh
  }

  const active = now < expires && isSmokeTree(packages)
  const blocked = []
  const excepted = []
  for (const [name, entry] of entries) {
    if (entry.severity === 'high' || entry.severity === 'critical') {
      const target = active && tracesOnlyToException(name) ? excepted : blocked
      target.push(name)
    }
  }
  return {
    blocked,
    excepted,
  }
}

// Older Node releases would silently skip the entire CI audit.
if (typeof import.meta.main !== 'boolean') {
  throw new Error('The npm audit requires Node with import.meta.main support (Node 22.18+ on CI)')
}

if (import.meta.main) {
  try {
    const result = spawnSync('npm', ['audit', '--audit-level=high', '--json'], {
      encoding: 'utf8',
      maxBuffer: 16 * 1024 * 1024,
      timeout: 120_000,
    })
    if (result.error || ![0, 1].includes(result.status)) {
      throw result.error ?? new Error(`npm audit exited with ${result.signal ?? result.status}`)
    }
    process.stdout.write(result.stdout)
    process.stderr.write(result.stderr)
    const report = JSON.parse(result.stdout)
    const { packages } = JSON.parse(readFileSync('package-lock.json', 'utf8'))
    const { blocked, excepted } = checkAudit(report, packages)
    if (result.status === 1 && !blocked.length && !excepted.length) {
      throw new Error('npm audit failed without a high or critical finding')
    }
    if (excepted.length) {
      console.warn(`::warning::Temporary domutils 3.2.2 exception until ${new Date(expires).toISOString()} for ${[...advisories].join(', ')}: ${excepted.join(', ')}`)
    }
    if (blocked.length) {
      throw new Error(`Blocking npm audit findings: ${blocked.join(', ')}`)
    }
  } catch (error) {
    console.error(error.message)
    process.exitCode = 1
  }
}
