import {
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from 'react'
import {
  listenOpenDocumentRequests,
  takeOpenDocumentSources,
} from '../uploads/DocumentUploads'
import { partitionOpenDocumentSources } from '../tts/api/nativeTts'

type OpenDocumentBatch = { sources: string[] } | Awaited<ReturnType<typeof partitionOpenDocumentSources>>

/** Retain unfinished Open With requests and run one consumer at a time. */
export function useOpenDocumentRequests({ busy, isLibraryBusy, onDocuments, onBundle }: {
  busy: boolean
  isLibraryBusy: () => boolean
  onDocuments: (sources: string[]) => Promise<'deferred' | void>
  onBundle: (source: string) => Promise<void>
}) {
  const [request, setRequest] = useState(0)
  const pending = useRef<OpenDocumentBatch | null>(null)
  const processing = useRef(false)
  const mounted = useRef(false)
  // A write can take the guard before React publishes the new availability.
  const dispatchBlocked = useEffectEvent(() => busy || isLibraryBusy())
  const importDocuments = useEffectEvent(onDocuments)
  const importBundle = useEffectEvent(onBundle)

  useEffect(() => {
    if (!('__TAURI_INTERNALS__' in window)) {
      return
    }
    mounted.current = true
    let disposed = false
    let unlisten: (() => void) | undefined
    void listenOpenDocumentRequests(() => setRequest(value => value + 1)).then(stop => {
      if (disposed) {
        stop()
      } else {
        unlisten = stop
        setRequest(value => value + 1)
      }
    }).catch(error => console.warn('Unable to listen for document open requests:', error))
    return () => {
      disposed = true
      mounted.current = false
      unlisten?.()
    }
  }, [])

  useEffect(() => {
    if (request === 0 || busy || processing.current) {
      return
    }
    processing.current = true
    let disposed = false
    let hasSources = false
    void (async () => {
      let batch = pending.current
      if (!batch) {
        const sources = await takeOpenDocumentSources()
        if (sources.length === 0) {
          return
        }
        batch = { sources }
        pending.current = batch
      }
      hasSources = true
      if (disposed || dispatchBlocked()) {
        return
      }
      if ('sources' in batch) {
        pending.current = null
        batch = await partitionOpenDocumentSources(batch.sources)
        pending.current = batch
      }
      if (disposed || dispatchBlocked()) {
        return
      }

      // A declined admission preserves routing as well as order for opaque provider URLs.
      const documents = batch.documents
      batch.documents = []
      if (documents.length > 0 && await importDocuments(documents) === 'deferred') {
        batch.documents = documents
        return
      }
      while (!disposed && batch.bundles.length > 0 && !dispatchBlocked()) {
        await importBundle(batch.bundles.shift()!)
      }
    })().catch(error => console.warn('Unable to import document open request:', error)).finally(() => {
      const batch = pending.current
      if (batch && 'documents' in batch && batch.documents.length === 0 && batch.bundles.length === 0) {
        pending.current = null
      }
      processing.current = false
      if (mounted.current && (hasSources || disposed || pending.current)) {
        setRequest(value => value + 1)
      }
    })
    return () => {
      disposed = true
    }
  }, [busy, request])
}
