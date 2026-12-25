import {
  useCallback,
  useState,
} from 'react'
import type { OutlineEntry } from '../../viewers/types'
import { buildHtmlOutline } from './htmlOutline'

/** The article DOM is ready after commit. During a switch the previous article's
 * result can still be in state, so expose it only for the source that produced it. */
export function useHtmlOutline(uploadUrl: string | undefined, content: string, importedAudio = false) {
  const [source, setSource] = useState<{
    url: string
    content: string
    destinations?: HTMLElement[]
    entries: OutlineEntry[]
  } | null>(null)

  const collect = useCallback((body: HTMLElement | null) => {
    const destinations: HTMLElement[] | undefined = importedAudio ? [] : undefined
    setSource(uploadUrl && body ? {
      url: uploadUrl,
      content,
      destinations,
      entries: buildHtmlOutline(body, destinations),
    } : null)
  }, [uploadUrl, content, importedAudio])

  const current = source?.url === uploadUrl && source?.content === content ? source : null
  return {
    bodyRef: uploadUrl ? collect : undefined,
    entries: current?.entries,
    destinations: current?.destinations,
  }
}
