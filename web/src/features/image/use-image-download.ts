/* The published guest image and its download (ADR 0027), as the first-run
   screen and Settings → Guest image show them: what the address offers, a
   download under way (one for the whole app, followed by its events) and how
   it ended. An end is heard once, as the event: the toast and `onInstalled`
   come then and never again, whatever is asked or rendered after. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, type ImageDownload, type ImageOffer } from '~/shared/api'
import { t } from '~/shared/i18n'
import { showToast } from '~/shared/ui/toast'

export type ImageDownloadState = {
  /** None while asking (or before being asked). */
  offer: ImageOffer | null
  /** Asking the address failed: why. */
  failure: unknown
  asking: boolean
  download: ImageDownload | null
  ask: () => void
  start: () => void
  cancel: () => void
}

/** `askNow`: ask the address on mount (the first run) instead of on «Check».
 *  `onInstalled`: an image was installed (after the toast). */
export function useImageDownload(askNow: boolean, onInstalled: () => void): ImageDownloadState {
  const [offer, setOffer] = useState<ImageOffer | null>(null)
  const [failure, setFailure] = useState<unknown>(null)
  const [asking, setAsking] = useState(askNow)
  const [download, setDownload] = useState<ImageDownload | null>(null)

  const fetchOffer = useCallback(() => {
    api.imageOffer()
      .then(o => { setOffer(o); if (o.download) setDownload(o.download) }, setFailure)
      .finally(() => setAsking(false))
  }, [])
  const ask = useCallback(() => {
    setAsking(true)
    setFailure(null)
    // An ended try's words (stopped, failed) are about that try, not this check.
    setDownload(d => (d?.state === 'running' ? d : null))
    fetchOffer()
  }, [fetchOffer])

  const installed = useRef(onInstalled)
  useEffect(() => { installed.current = onInstalled }, [onInstalled])
  useEffect(() => api.onImageDownload(d => {
    setDownload(d)
    if (d.state === 'done' || d.state === 'upToDate') fetchOffer()
    if (d.state === 'done') {
      showToast(t('VM runtime installed'), 'success')
      installed.current()
    }
  }), [fetchOffer])
  useEffect(() => { if (askNow) fetchOffer() }, [askNow, fetchOffer])

  const start = useCallback(() => {
    setDownload({ state: 'running', step: 'download', done: 0, total: offer?.bytes ?? 0 })
    api.imageDownload().catch((e: unknown) => setDownload({ state: 'failed', error: errorData(e) }))
  }, [offer])
  const cancel = useCallback(() => { void api.imageDownloadCancel() }, [])

  return { offer, failure, asking, download, ask, start, cancel }
}

function errorData(e: unknown): Extract<ImageDownload, { state: 'failed' }>['error'] {
  return e && typeof e === 'object' && 'code' in e && 'kind' in e
    ? e as Extract<ImageDownload, { state: 'failed' }>['error']
    : { kind: 'failed', code: 'internal', params: { detail: String(e) } }
}
