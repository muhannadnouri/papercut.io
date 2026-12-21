/** iOS 15.0–15.3 has AbortSignal.aborted but lacks reason and throwIfAborted. */
export function pdfAbortError(): DOMException {
  return new DOMException('PDF operation cancelled', 'AbortError')
}

export function throwIfPdfAborted(signal?: AbortSignal): void {
  if (signal?.aborted) {
    throw pdfAbortError()
  }
}
