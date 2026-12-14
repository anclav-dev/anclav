/* Hook for downloading and installing an upstream Camoufox browser update,
   hydrating any in-progress download on mount and subscribing to live
   `browser-update-progress` events. */
import { useEffect, useRef, useState } from 'react'

import { api, CoreError, errorMessage, type BrowserUpdateProgress } from '~/shared/api'
import { t } from '~/shared/i18n'
import { bytesWord } from '~/shared/profile-words'

export type BrowserUpdateDownloadApi = {
  downloadUpdate?: (expectedTag?: string) => Promise<void>
  cancelDownload?: () => Promise<void>
  getDownloadStatus?: () => Promise<BrowserUpdateProgress | null>
  onProgress?: (listener: (progress: BrowserUpdateProgress) => void) => () => void
  /** Tag from the latest release check, passed to the core so initial Running progress shows it at once. */
  expectedTag?: string
}

export type BrowserUpdateDownloadState = {
  progress: BrowserUpdateProgress | null
  starting: boolean
  startError: unknown
  start: () => void
  cancel: () => void
  clearNotice: () => void
}

export function useBrowserUpdateDownload(
  onCompleted: (tag: string) => void,
  overrides: BrowserUpdateDownloadApi = {},
): BrowserUpdateDownloadState {
  const downloadUpdate = overrides.downloadUpdate ?? api.downloadBrowserUpdate
  const cancelDownload = overrides.cancelDownload ?? api.cancelBrowserUpdate
  const getDownloadStatus = overrides.getDownloadStatus ?? api.browserUpdateStatus
  const onProgress = overrides.onProgress ?? api.onBrowserUpdateProgress

  const [progress, setProgress] = useState<BrowserUpdateProgress | null>(null)
  const [starting, setStarting] = useState(false)
  const [startError, setStartError] = useState<unknown>(null)
  const onCompletedRef = useRef(onCompleted)
  const expectedTagRef = useRef(overrides.expectedTag)
  const activeRef = useRef(true)
  const eventSeqRef = useRef(0)

  useEffect(() => {
    onCompletedRef.current = onCompleted
  }, [onCompleted])

  useEffect(() => {
    expectedTagRef.current = overrides.expectedTag
  }, [overrides.expectedTag])

  useEffect(() => {
    activeRef.current = true
    const seqAtMount = eventSeqRef.current
    const stop = onProgress(ev => {
      if (!activeRef.current) return
      eventSeqRef.current += 1
      setProgress(ev)
      setStartError(null)
      if (ev.state === 'done') onCompletedRef.current(ev.tag)
    })
    void getDownloadStatus().then(status => {
      if (activeRef.current && eventSeqRef.current === seqAtMount && status?.state === 'running') {
        setProgress(status)
      }
    }, () => {})
    return () => {
      activeRef.current = false
      stop()
    }
  }, [getDownloadStatus, onProgress])

  const start = () => {
    setStarting(true)
    setStartError(null)
    const seqBeforeStart = eventSeqRef.current
    void downloadUpdate(expectedTagRef.current)
      .then(() => getDownloadStatus().then(status => {
        if (activeRef.current && eventSeqRef.current === seqBeforeStart && status?.state === 'running') {
          setProgress(status)
        }
      }, () => {}))
      .catch(err => { if (activeRef.current) setStartError(err) })
      .finally(() => { if (activeRef.current) setStarting(false) })
  }

  const cancel = () => {
    void cancelDownload().catch(() => {})
  }

  const clearNotice = () => {
    setStartError(null)
    setProgress(cur => (cur?.state === 'running' ? cur : null))
  }

  return { progress, starting, startError, start, cancel, clearNotice }
}

/** Human-readable line for an active Camoufox browser download. */
export function browserDownloadLine(progress: Extract<BrowserUpdateProgress, { state: 'running' }>): string {
  const version = progress.tag.trim()
  if (!version) return t('Downloading…')
  if (progress.total > 0 && progress.done >= progress.total) {
    return t('Installing Isolated Browser {version}…', { version })
  }
  if (progress.total > 0) {
    return t('Downloading Isolated Browser {version}… {done} of {total}', {
      version,
      done: bytesWord(progress.done),
      total: bytesWord(progress.total),
    })
  }
  return t('Downloading Isolated Browser {version}…', { version })
}

/** Human-readable error message from a browser download failure. */
export function browserDownloadError(progress: BrowserUpdateProgress | null, startError: unknown): string | null {
  if (startError) return errorMessage(startError)
  if (progress?.state === 'failed') return new CoreError(progress.error).message
  return null
}
