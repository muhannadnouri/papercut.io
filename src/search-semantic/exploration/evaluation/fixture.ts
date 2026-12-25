import type { ConceptualResponse } from '../../useConceptualSearch'

export const fixtureQuery = 'What changes coastal habitats?'
export const fixtureArabicQuery = 'ما العوامل التي تغيّر الموائل الساحلية؟'

// Authored examples for exercising the UI. Each condition reads this same response.
const topics = [
  {
    sources: [
      ['Reef field notes', 'Warmer water makes some shallow reefs more likely to bleach.'],
      ['Coastal survey', 'Bleached reefs can recover when heat stress falls soon enough.'],
    ],
  },
  {
    sources: [
      ['River sediment', 'High flow deposits sand at the mouth of the estuary.'],
      ['Marsh channels', 'Storm runoff carries sediment from exposed riverbanks.'],
    ],
  },
  {
    sources: [
      ['Coastal plant guide', 'Some seeds float until tides carry them into a sheltered inlet.'],
      ['Seeds and shorelines', 'Birds disperse seeds between isolated shore habitats.'],
    ],
  },
  {
    sources: [
      ['Tides in the marsh', 'Spring tides flood parts of the marsh that stay dry during weaker tides.'],
      ['Salt marsh diaries', 'Repeated flooding favors plants that tolerate saltwater.'],
    ],
  },
  {
    sources: [
      ['Restoration notebook', 'Transplanted seagrass establishes faster in clear, sheltered water.'],
      ['Seagrass transects', 'Sheltered sites can retain transplanted shoots during strong tides.'],
    ],
  },
  {
    sources: [
      ['Shorebird atlas', 'Exposed mudflats give birds access to buried invertebrates at low tide.'],
      ['Feeding on tidal flats', 'Changing tidal windows alter when birds can feed.'],
    ],
  },
]

export function fixtureResponse(): ConceptualResponse {
  const entries = [0, 1].flatMap(source => topics.map(topic => topic.sources[source]))
  entries.splice(topics.length, 0, ['Shore temperatures', 'Air and water temperatures were recorded at the monitoring station.'])
  return {
    availability: 'ready',
    indexedDocuments: 550,
    eligibleDocuments: 550,
    scannedPassages: 2200,
    // Hand-authored relationships for visual and navigation checks only.
    passageNeighborhoods: [[7, 6], [8], [9], [10], [11], [12], [0, 12], [0, 6], [1], [2], [3], [4], [5, 6]],
    results: entries.map(([title, text], index) => ({
      documentId: `fixture-${index}`,
      url: `/uploads/fixture-${index}.pdf`,
      title,
      text,
      format: 'pdf',
      score: 0.9 - index / 100,
      provenance: 'conceptual',
      sectionIndex: 2,
      pageIndex: 3,
      byteStart: 0,
      byteEnd: text.length,
      sectionTitle: 'Field observations',
      context: [{
        text: 'The survey recorded the same sites in two seasons.',
        sectionIndex: 1,
        pageIndex: 2,
        byteStart: 0,
        byteEnd: 50,
        sectionTitle: 'Survey methods',
      }],
    })),
  }
}
