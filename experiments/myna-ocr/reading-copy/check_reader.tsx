import React from 'react'
import { createRoot } from 'react-dom/client'
import '../../../src/i18n'
import '../../../src/index.css'
import '../../../src/App.css'
import { DocumentViewer } from '../../../src/components/DocumentViewer/DocumentViewer'

const cases = new Set(['hybrid-cargo', 'english-operations-scan', 'french-notice-scan', 'arabic-mixed', 'partial'])
const sample = new URLSearchParams(location.search).get('case') ?? ''
if (!cases.has(sample)) throw new Error('Select a generated review case')

const path = '/examples/' + sample
const [source, receipt] = await Promise.all([
  fetch(path + '/papercut.html').then(response => response.text()),
  fetch(path + '/import-check.json').then(response => response.json()),
])
const root = document.getElementById('root')!
root.dataset.browseCount = '0'
createRoot(root).render(
  <DocumentViewer
    url={receipt.url}
    format="html"
    content={source}
    onClose={() => {}}
    onReaderBrowse={() => {
      root.dataset.browseCount = String(Number(root.dataset.browseCount) + 1)
    }}
  />,
)
