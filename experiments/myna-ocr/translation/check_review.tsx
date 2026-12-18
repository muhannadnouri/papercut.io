import React, { useState } from 'react'
import { createRoot } from 'react-dom/client'
import i18n from '../../../src/i18n'
import '../../../src/index.css'
import '../../../src/App.css'
import { DocumentViewer } from '../../../src/components/DocumentViewer/DocumentViewer'
import { PdfRecognitionPrompt } from '../../../src/pdf/ocr/PdfRecognitionPrompt'
import type { SearchOpenTarget } from '../../../src/types/search'

const query = new URLSearchParams(location.search)
const root = createRoot(document.getElementById('root')!)
const noop = () => {}

if (query.has('ocr')) {
  const language = query.get('ocr') === 'ar' ? 'ar' : 'fr'
  await i18n.changeLanguage(language)
  document.documentElement.dir = i18n.dir(language)
  document.documentElement.style.fontSize = '32px'
  root.render(<header className="header doc-header" style={{ justifyContent: 'end', display: 'flex' }}>
    <PdfRecognitionPrompt documentUrl="fixture.pdf" textStatus="recognition-available"
      status={{ status: 'idle' }} onCancel={noop} onRecognize={noop} onAccept={noop} />
  </header>)
} else {
  await i18n.changeLanguage('en')
  const language = query.get('language') === 'fr' ? 'fr' : 'es'
  const path = '/review/' + language + '/myna/'
  const [draft, source, receipt] = await Promise.all([
    fetch(path + 'reopened.html').then(response => response.text()),
    fetch(path + 'source.html').then(response => response.text()),
    fetch(path + 'receipt.json').then(response => response.json()),
  ])
  root.render(<Review />)

  function Review() {
    const [showSource, setShowSource] = useState(false)
    const [draftScroll, setDraftScroll] = useState(0)
    const [target, setTarget] = useState<SearchOpenTarget>()
    return <DocumentViewer
      url={showSource ? receipt.info.sourceDocumentUrl : receipt.info.documentUrl}
      format="html"
      content={showSource ? source : draft}
      isTranslationDraft={!showSource}
      searchTarget={target}
      onViewOriginal={showSource ? undefined : readerPassagePath => {
        setDraftScroll(window.scrollY)
        setTarget({ readerPassagePath })
        setShowSource(true)
      }}
      onReturnToDraft={showSource ? () => {
        setTarget({ readerScrollY: draftScroll })
        setShowSource(false)
      } : undefined}
      onClose={noop}
    />
  }
}
