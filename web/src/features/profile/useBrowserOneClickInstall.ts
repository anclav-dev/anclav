/* One-click browser install for the profile Control Hub: enables the browser
   directly when the VM runtime already has it, or imports a matching local
   runtime / downloads the published runtime inline with live progress and then
   enables the browser automatically when done. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { runInTerminal } from '~/features/terminal'
import { api, CoreError, errorMessage, type BrowserCap, type ImageDownload, type ImageInfo, type ProfileDetail } from '~/shared/api'
import { queueDirectBrowserAutoInstall, startDirectBrowserInstall } from '~/shared/direct-browser-setup'
import { showFailure } from '~/shared/failure-toast'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { refreshProfiles } from '~/shared/profiles-store'
import { showToast } from '~/shared/ui/toast'

const IMAGE_SETTINGS_HASH = '#settings/machines'

export function openImageSettings() {
  requestSpotlight('settings:guest-image')
  window.location.hash = IMAGE_SETTINGS_HASH
}

export function runtimeMissingCopy(image: ImageInfo | null) {
  if (image === null) {
    return {
      title: t('Install a VM runtime first'),
      description: t('The browser comes with the VM runtime. Download or import one in Settings first.'),
    }
  }
  if (image.outdated) {
    return {
      title: t('Update the VM runtime first'),
      description: t('The installed VM runtime is for another version of anclav. Download or import a matching one in Settings.'),
    }
  }
  return {
    title: t('The VM runtime has no Browser component'),
    description: t('The installed VM runtime does not include the Browser component. Download or import a VM runtime with the Browser component in Settings.'),
  }
}

export type RunningRuntimeDownload = Extract<ImageDownload, { state: 'running' }>

export type BrowserOneClickState = {
  busy: boolean
  askRestart: boolean
  runningDownload: RunningRuntimeDownload | null
  downloadFailure: CoreError | null
  upToDateWithoutBrowser: boolean
  directHostNeedsSetup: boolean
  install: () => void
  cancelDownload: () => void
  closeRestart: () => void
}

type NoLayerResolution =
  | { kind: 'readyOnDisk' }
  | { kind: 'importedLocal' }
  | { kind: 'localFailed'; error: unknown }
  | { kind: 'download' }

type NoLayerActions = {
  id: string
  gen: number
  installed: boolean
  running: boolean
  isCurrent: (id: string, gen: number) => boolean
  setBusy: (v: boolean) => void
  setPendingFor: (id: string | null) => void
  enableBrowser: (id: string, gen: number) => void
  refreshDetail: (id: string, gen: number, promptIfRunning: boolean) => void
  finishAfterImageReady: (id: string, gen: number) => void
  promptRestart: () => void
  startDownload: () => void
}

function errorData(e: unknown): Extract<ImageDownload, { state: 'failed' }>['error'] {
  return e && typeof e === 'object' && 'code' in e && 'kind' in e
    ? e as Extract<ImageDownload, { state: 'failed' }>['error']
    : { kind: 'failed', code: 'internal', params: { detail: String(e) } }
}

async function resolveMissingLayer(): Promise<NoLayerResolution> {
  const image = await api.appSettings().then(s => s.image, () => null)
  if (image && !image.outdated && image.hasBrowser) return { kind: 'readyOnDisk' }
  const local = await api.findLocalImage().catch(() => null)
  if (local?.hasBrowser) {
    try {
      await api.importImageFrom(local.path)
      return { kind: 'importedLocal' }
    } catch (error: unknown) {
      return { kind: 'localFailed', error }
    }
  }
  return { kind: 'download' }
}

function applyNoLayerResolution(res: NoLayerResolution, a: NoLayerActions) {
  if (!a.isCurrent(a.id, a.gen)) return
  if (res.kind === 'readyOnDisk') {
    if (!a.installed) { a.enableBrowser(a.id, a.gen); return }
    a.setBusy(false)
    refreshProfiles()
    a.refreshDetail(a.id, a.gen, false)
    if (a.running) a.promptRestart()
    return
  }
  if (res.kind === 'importedLocal') {
    showToast(t('VM runtime imported'), 'success')
    a.setBusy(false)
    a.setPendingFor(a.installed ? null : a.id)
    a.finishAfterImageReady(a.id, a.gen)
    return
  }
  a.setBusy(false)
  if (res.kind === 'localFailed') { showFailure(errorMessage(res.error), res.error); return }
  a.setPendingFor(a.installed ? null : a.id)
  a.startDownload()
}

/** Lightweight image-download subscription that only fires the completion toast
 *  when initiated by this component (avoids duplicate toasts when Control Hub
 *  remains mounted behind Profile Settings). */
export function useInlineRuntimeDownload(onDone: () => void, onUpToDate?: () => void) {
  const [download, setDownload] = useState<ImageDownload | null>(null)
  const startedHereRef = useRef(false)
  const onDoneRef = useRef(onDone)
  const onUpToDateRef = useRef(onUpToDate)

  useEffect(() => {
    onDoneRef.current = onDone
    onUpToDateRef.current = onUpToDate
  })

  useEffect(() => api.onImageDownload(ev => {
    setDownload(ev)
    if (ev.state === 'done') {
      const owned = startedHereRef.current
      startedHereRef.current = false
      if (owned) showToast(t('VM runtime installed'), 'success')
      onDoneRef.current()
    } else if (ev.state === 'upToDate') {
      const owned = startedHereRef.current
      startedHereRef.current = false
      if (owned) onUpToDateRef.current?.()
    } else if (ev.state === 'failed' || ev.state === 'cancelled') {
      startedHereRef.current = false
    }
  }), [])

  const start = useCallback(() => {
    startedHereRef.current = true
    setDownload({ state: 'running', step: 'download', done: 0, total: 0 })
    api.imageDownload().catch((e: unknown) => {
      startedHereRef.current = false
      setDownload({ state: 'failed', error: errorData(e) })
    })
  }, [])

  const cancel = useCallback(() => {
    startedHereRef.current = false
    void api.imageDownloadCancel()
  }, [])

  const clearTerminal = useCallback(() => {
    setDownload(cur => (cur?.state === 'running' ? cur : null))
  }, [])

  return { download, start, cancel, clearTerminal }
}

type BrowserOneClickParams = {
  profileId: string
  installed: boolean
  browserCap: BrowserCap
  running: boolean
  canRestart: boolean
  isDirectHost?: boolean
  onChange?: (next: ProfileDetail) => void
  onInstalledRunning?: () => void
}

export function useBrowserOneClickInstall({
  profileId, installed, browserCap, running, canRestart, isDirectHost = false, onChange, onInstalledRunning,
}: BrowserOneClickParams): BrowserOneClickState {
  const [busy, setBusy] = useState(false)
  const [askRestart, setAskRestart] = useState(false)
  const [upToDateWithoutBrowser, setUpToDateWithoutBrowser] = useState(false)
  const activeRef = useRef(true)
  const genRef = useRef(0)
  const profileIdRef = useRef(profileId)
  const pendingEnableForRef = useRef<string | null>(null)
  const cbRef = useRef({ onChange, onInstalledRunning, running, canRestart })

  useEffect(() => { cbRef.current = { onChange, onInstalledRunning, running, canRestart } })
  useEffect(() => { activeRef.current = true; return () => { activeRef.current = false } }, [])

  const isCurrent = useCallback(
    (id: string, gen: number) => activeRef.current && profileIdRef.current === id && genRef.current === gen,
    [],
  )
  const promptRestart = useCallback(() => {
    if (cbRef.current.onInstalledRunning) cbRef.current.onInstalledRunning()
    else if (cbRef.current.canRestart) setAskRestart(true)
  }, [])
  const refreshDetail = useCallback((id: string, gen: number, promptIfRunning: boolean) => {
    api.getProfile(id).then(next => {
      if (!isCurrent(id, gen)) return
      cbRef.current.onChange?.(next)
      if (promptIfRunning && next.state === 'running' && next.browserCap === 'needsRestart') promptRestart()
    }, () => {})
  }, [isCurrent, promptRestart])
  const enableBrowser = useCallback((id: string, gen: number) => {
    setBusy(true)
    api.setBrowserInstalled(id, true, false).then(next => {
      if (!isCurrent(id, gen)) return
      setBusy(false)
      refreshProfiles()
      if (next.runtimeMode === 'direct_host' && next.state === 'running' && next.browserCap === 'noLayer') {
        startDirectBrowserInstall(next.id, runInTerminal, pid => refreshDetail(pid, gen, false))
      } else if (next.runtimeMode === 'direct_host' && next.state !== 'running') {
        queueDirectBrowserAutoInstall(next.id)
      } else {
        showToast(t('Browser installed'), 'success')
        if (next.state === 'running' && next.browserCap === 'needsRestart') promptRestart()
      }
      cbRef.current.onChange?.(next)
    }, (e: unknown) => {
      if (!isCurrent(id, gen)) return
      setBusy(false)
      showFailure(errorMessage(e), e)
    })
  }, [isCurrent, promptRestart, refreshDetail])
  const finishAfterImageReady = useCallback((id: string, gen: number) => {
    if (!isCurrent(id, gen)) return
    setUpToDateWithoutBrowser(false)
    refreshProfiles()
    if (pendingEnableForRef.current === id) { pendingEnableForRef.current = null; enableBrowser(id, gen); return }
    refreshDetail(id, gen, true)
  }, [enableBrowser, isCurrent, refreshDetail])
  const onUpToDate = useCallback(() => {
    const id = profileIdRef.current
    const gen = genRef.current
    api.appSettings().then(s => s.image, () => null).then(image => {
      if (!isCurrent(id, gen)) { pendingEnableForRef.current = null; return }
      if (image && !image.outdated && image.hasBrowser) finishAfterImageReady(id, gen)
      else { pendingEnableForRef.current = null; setUpToDateWithoutBrowser(true) }
    })
  }, [finishAfterImageReady, isCurrent])

  const runtimeDl = useInlineRuntimeDownload(() => finishAfterImageReady(profileIdRef.current, genRef.current), onUpToDate)
  const { clearTerminal, start: startDownload, cancel: cancelRuntimeDl } = runtimeDl
  const runningDownload = isDirectHost ? null : (runtimeDl.download?.state === 'running' ? runtimeDl.download : null)
  const downloadFailure = !isDirectHost && browserCap === 'noLayer' && runtimeDl.download?.state === 'failed'
    ? new CoreError(runtimeDl.download.error)
    : null
  const directHostNeedsSetup = isDirectHost && browserCap === 'noLayer'

  useEffect(() => {
    if (profileIdRef.current === profileId) return
    profileIdRef.current = profileId
    genRef.current += 1
    pendingEnableForRef.current = null
    setBusy(false)
    setAskRestart(false)
    setUpToDateWithoutBrowser(false)
    clearTerminal()
  }, [profileId, clearTerminal])

  useEffect(() => {
    if (runtimeDl.download?.state === 'failed' || runtimeDl.download?.state === 'cancelled') {
      pendingEnableForRef.current = null
    }
  }, [runtimeDl.download?.state])

  const install = useCallback(() => {
    if (busy || runningDownload) return
    const id = profileId
    const gen = ++genRef.current
    setUpToDateWithoutBrowser(false)
    if (browserCap !== 'noLayer') { enableBrowser(id, gen); return }
    if (isDirectHost) return
    setBusy(true)
    resolveMissingLayer().then(
      res => applyNoLayerResolution(res, {
        id, gen, installed, running: cbRef.current.running, isCurrent, setBusy,
        setPendingFor: v => { pendingEnableForRef.current = v },
        enableBrowser, refreshDetail, finishAfterImageReady, promptRestart, startDownload,
      }),
      (e: unknown) => { if (isCurrent(id, gen)) { setBusy(false); showFailure(errorMessage(e), e) } },
    )
  }, [browserCap, busy, enableBrowser, finishAfterImageReady, installed, isCurrent, isDirectHost, profileId, promptRestart, refreshDetail, runningDownload, startDownload])

  const cancelDownload = useCallback(() => { pendingEnableForRef.current = null; cancelRuntimeDl() }, [cancelRuntimeDl])
  return { busy, askRestart, runningDownload, downloadFailure, upToDateWithoutBrowser, directHostNeedsSetup, install, cancelDownload, closeRestart: () => setAskRestart(false) }
}
