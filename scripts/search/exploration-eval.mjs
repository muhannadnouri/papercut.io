// Score the explicit native holdout export. Corpus judgments are never passed to retrieval.
import assert from 'node:assert/strict'
import {
  readFileSync,
  writeFileSync,
} from 'node:fs'

const [input, output] = process.argv.slice(2)
assert(input, 'Usage: node scripts/search/exploration-eval.mjs <native-report.json> [metrics-output.json]')
const fixture = JSON.parse(readFileSync(new URL('../fixtures/search-exploration/held-out.json', import.meta.url), 'utf8'))
const report = JSON.parse(readFileSync(input, 'utf8'))
const documents = new Map(fixture.documents.map(doc => [doc.id, doc]))
const annotated = new Map(fixture.queries.map(query => [query.id, query]))
const average = (values) => values.length ? values.reduce((sum, value) => sum + value, 0) / values.length : null
const ratio = (part, total) => total ? part / total : null
const pair = (a, b) => a < b ? `${a}/${b}` : `${b}/${a}`
const gain = (matches) => matches.reduce((sum, value, index) => sum + Number(value) / Math.log2(index + 2), 0)

function bcubed(rows) {
  if (!rows.length) {
    return null
  }
  const perDocument = rows.map(row => {
    const peers = rows.filter(other => other.group === row.group)
    const correct = peers.filter(other => other.topic === row.topic).length
    return [
      correct / peers.length,
      correct / rows.filter(other => other.topic === row.topic).length,
    ]
  })
  const precision = average(perDocument.map(([value]) => value))
  const recall = average(perDocument.map(([, value]) => value))
  return {
    precision,
    recall,
    f1: 2 * precision * recall / (precision + recall),
  }
}

function score({ id, response, diagnostics }) {
  const query = annotated.get(id)
  assert(query && response.availability === 'ready')
  const scoped = fixture.documents.filter(doc => (!query.domains || query.domains.includes(doc.domain)) &&
    (!query.topics || query.topics.includes(doc.topic)))
  const eligibleRelevant = scoped.filter(doc => query.relevant.includes(doc.topic))
  const scopeIds = new Set(scoped.map(doc => doc.id))
  assert.equal(response.indexedDocuments, scopeIds.size)
  assert.equal(response.eligibleDocuments, scopeIds.size)
  const original = response.results.map(result => {
    const doc = documents.get(result.documentId)
    assert(doc && scopeIds.has(doc.id))
    assert.equal(result.text, doc.text, 'evaluation passage must match its annotated source')
    return doc
  })
  assert.equal(new Set(original.map(doc => doc.id)).size, original.length)
  const map = response.exploration
  const assignments = original.map((doc, index) => ({
    ...doc,
    group: `single:${index}`,
  }))
  const groups = []
  const claimed = new Set()
  const check = (index) => {
    assert(Number.isInteger(index) && index >= 0 && index < original.length && !claimed.has(index))
    claimed.add(index)
  }
  for (const group of map?.groups ?? []) {
    assert.equal(group.id, group.resultIndices[0])
    const members = group.resultIndices.map(index => {
      check(index)
      assignments[index].group = group.id
      return assignments[index]
    })
    const support = {}
    const languages = {}
    for (const member of members) {
      const topic = query.relevant.includes(member.topic) ? member.topic : '(off-topic)'
      support[topic] = (support[topic] ?? 0) + 1
      languages[member.language] = (languages[member.language] ?? 0) + 1
    }
    groups.push({
      label: group.label,
      ids: members.map(member => member.id),
      support,
      languages,
      grounded: members.some(member => response.results.some(result =>
        result.documentId === member.id &&
        (result.text.includes(group.label) || result.sectionTitle?.includes(group.label)))),
    })
  }
  for (const index of map?.ungroupedResultIndices ?? []) {
    check(index)
  }
  if (map) {
    assert.equal(claimed.size, original.length)
  }
  const relevant = assignments.filter(doc => query.relevant.includes(doc.topic))
  const groupedRelevant = relevant.filter(doc => typeof doc.group === 'number')
  const crossLanguagePairs = relevant.flatMap((doc, index) => relevant.slice(index + 1)
    .filter(other => doc.topic === other.topic && doc.language !== other.language)
    .map(other => doc.group === other.group))
  const relevantAtTen = assignments.slice(0, 10).map(doc => query.relevant.includes(doc.topic))
  return {
    id,
    queryLanguage: query.language,
    kind: query.kind,
    returned: original.length,
    indexed: scoped.length,
    eligibleRelevant: eligibleRelevant.length,
    recallAt50: ratio(relevant.length, eligibleRelevant.length),
    ndcgAt10: ratio(gain(relevantAtTen), gain(Array(Math.min(10, eligibleRelevant.length)).fill(true))),
    map: !!map,
    diagnosticGate: map ? 'published' : response.explorationUnavailableReason ??
      (diagnostics && (diagnostics.preLabelGroups ? 'labels' : 'cluster-cut')),
    diagnostics,
    coverage: ratio(groups.reduce((sum, group) => sum + group.ids.length, 0), original.length),
    relevantCoverage: ratio(groupedRelevant.length, relevant.length),
    topicCoverage: ratio(new Set(groupedRelevant.map(doc => doc.topic)).size, query.relevant.length),
    crossLanguagePairRecall: ratio(crossLanguagePairs.filter(Boolean).length, crossLanguagePairs.length),
    bcubed: bcubed(relevant),
    groups,
    ungrouped: map ? map.ungroupedResultIndices.length : original.length,
    resultIds: original.map(doc => doc.id),
  }
}

function coassignmentJaccard(a, b) {
  const common = new Set(a.resultIds.filter(id => b.resultIds.includes(id)))
  const links = (row) => new Set(row.groups.flatMap(group => {
    const ids = group.ids.filter(id => common.has(id))
    return ids.flatMap((id, index) => ids.slice(index + 1).map(other => pair(id, other)))
  }))
  const left = links(a)
  const right = links(b)
  return ratio([...left].filter(link => right.has(link)).length, new Set([...left, ...right]).size)
}

const runs = report.runs.map(run => ({
  metadata: run.metadata,
  queries: run.queries.map(score),
}))
assert.deepEqual(runs.map(run => run.metadata), ['authored', 'neutral'])
const [authored, neutral] = runs
const metadataComparison = authored.queries.map((row, index) => {
  const alternate = neutral.queries[index]
  assert.equal(row.id, alternate.id)
  return {
    id: row.id,
    sameRanks: JSON.stringify(row.resultIds) === JSON.stringify(alternate.resultIds),
    commonReturned: row.resultIds.filter(id => alternate.resultIds.includes(id)).length,
    coassignmentJaccard: coassignmentJaccard(row, alternate),
  }
})

const metrics = JSON.stringify({
  model: report.model,
  runs,
  metadataComparison,
}, null, 2) + '\n'
if (output) {
  writeFileSync(output, metrics, { flag: 'wx' })
} else {
  process.stdout.write(metrics)
}
