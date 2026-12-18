import {
  useLayoutEffect,
  useRef,
  useState,
} from 'react'
import { createRoot } from 'react-dom/client'
import i18n from '../../../i18n'
import { LocaleProvider } from '../../../i18n/LocaleProvider'
import type { SearchOpenTarget } from '../../../types/search'
import { ConceptualResults } from '../../ConceptualResults'
import { ConceptualViewMenu } from '../ConceptualViewMenu'
import { useExplorationView } from '../useExplorationView'
import {
  fixtureArabicQuery,
  fixtureQuery,
  fixtureResponse,
} from './fixture'
import '../../../index.css'
import '../../../App.css'
import '../../../components/SearchTab/SearchTab.css'
import './evaluation.css'

const options = new URLSearchParams(location.search)
const arabic = options.get('locale') === 'ar'
const locale = arabic ? 'ar' : 'en'
const condition = options.get('view')
const response = fixtureResponse()
const state = {
  phase: 'ready',
  response,
} as const
const submitted = arabic ? fixtureArabicQuery : fixtureQuery
document.documentElement.lang = locale
document.documentElement.dir = arabic ? 'rtl' : 'ltr'
document.documentElement.dataset.theme = options.get('theme') === 'dark' ? 'dark' : 'light'
if (options.get('font') === 'large') {
  document.documentElement.style.fontSize = '24px'
}
void i18n.changeLanguage(locale)

export function Evaluation() {
  const exploration = useExplorationView(state)
  const [target, setTarget] = useState<{ title: string;
    target: SearchOpenTarget }>()
  const [limit, setLimit] = useState(10)
  const dialog = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    if (target) {
      dialog.current?.showModal()
    }
  }, [target])
  const open = (url: string, target: SearchOpenTarget) => {
    setTarget({
      title: response.results.find(result => result.url === url)!.title,
      target,
    })
  }

  return <main className="exploration-evaluation">
    <p className="exploration-fixture-note">{arabic ? 'مواد اصطناعية للتقييم' : 'Synthetic evaluation material'}</p>
    {condition !== 'results' && exploration.map && <div className="search-result-selector" data-menu="conceptual">
      <div className="search-result-tabs">
        <div className="search-result-tab search-conceptual-tab" data-selected>
          {i18n.t(exploration.showMap ? 'search.exploration.neighborhood.title' : 'search.exploration.list')}
        </div>
      </div>
      <div className="search-conceptual-menu"><ConceptualViewMenu exploration={exploration} /></div>
    </div>}
    <ConceptualResults state={state} exploration={exploration} submittedQuery={condition === 'results' ? '' : submitted}
      visibleLimit={limit} onShowMore={() => setLimit(previous => previous + 10)} onViewDocument={open} />
    <dialog ref={dialog} className="exploration-fixture-source" onClose={() => setTarget(undefined)}
      aria-labelledby="fixture-source-title">
      <h2 id="fixture-source-title" dir="auto">{target?.title}</h2>
      <p dir="auto">{target?.target.text}</p>
      {target?.target.pageIndex != null && <p>
        {i18n.t('search.exploration.page', { page: target.target.pageIndex + 1 })}
      </p>}
      <form method="dialog"><button type="submit">{i18n.t('common.close')}</button></form>
    </dialog>
  </main>
}

createRoot(document.getElementById('root')!).render(<LocaleProvider><Evaluation /></LocaleProvider>)
