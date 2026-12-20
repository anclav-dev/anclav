/* App quit confirmation modal: shown when the person presses ⌘Q / Ctrl+Q,
   picks Quit in the menu bar, or closes the main window. On macOS/Linux
   leaving anclav keeps local machines running in the background; on Windows
   WSL2 stops idle distros after the last client exits, so the modal warns
   honestly and recommends stopping machines cleanly before exit. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, type ProfileSummary, type QuitRequestInfo } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { useProfiles } from '~/shared/profiles-store'
import {
  AlertDialog, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { isWindowsDesktop } from '~/shared/win-bridge'

import { quitBody, shouldIgnoreQuitShortcut } from './win-engine-diagnostics'

function infoFromProfiles(profiles: readonly ProfileSummary[]): QuitRequestInfo {
  let runningLocal = 0
  let runningRemote = 0
  let openBrowsers = 0
  for (const p of profiles) {
    const running = p.state === 'running' || p.state === 'starting'
    if (running) {
      if (p.location === 'server') runningRemote += 1
      else runningLocal += 1
    }
    if (p.browserOpen) openBrowsers += 1
  }
  return { runningLocal, runningRemote, openBrowsers }
}

function QuitActions({ runningLocal, winDesktop, quitting, onCancel, onConfirm }: {
  runningLocal: number
  winDesktop: boolean
  quitting: 'keep' | 'stop' | null
  onCancel: () => void
  onConfirm: (stopMachines: boolean) => void
}) {
  const busy = quitting !== null
  if (runningLocal > 0 && winDesktop) {
    return (
      <>
        <Button variant="outline" disabled={busy} onClick={onCancel}>{t('Cancel')}</Button>
        <Button variant="destructive-outline" disabled={busy} onClick={() => onConfirm(false)}>
          {quitting === 'keep' ? <Spinner size="xs" /> : null}
          {t('Quit anyway')}
        </Button>
        <Button variant="default" data-slot="dialog-action" disabled={busy} onClick={() => onConfirm(true)}>
          {quitting === 'stop' ? <Spinner size="xs" /> : null}
          {quitting === 'stop' ? t('Stopping machines…') : t('Stop machines & quit')}
        </Button>
      </>
    )
  }
  return (
    <>
      <Button variant="outline" disabled={busy} onClick={onCancel}>{t('Cancel')}</Button>
      {runningLocal > 0 ? (
        <Button variant="destructive-outline" disabled={busy} onClick={() => onConfirm(true)}>
          {quitting === 'stop' ? <Spinner size="xs" /> : null}
          {quitting === 'stop' ? t('Stopping machines…') : t('Quit & stop machines')}
        </Button>
      ) : null}
      <Button variant="default" data-slot="dialog-action" disabled={busy} onClick={() => onConfirm(false)}>
        {quitting === 'keep' ? <Spinner size="xs" /> : null}
        {t('Quit')}
      </Button>
    </>
  )
}

export function QuitGuard() {
  const { state: profilesState } = useProfiles()
  const profilesRef = useRef<readonly ProfileSummary[]>([])
  useEffect(() => {
    profilesRef.current = profilesState.status === 'ready' ? profilesState.profiles : []
  }, [profilesState])

  const [pending, setPending] = useState<QuitRequestInfo | null>(null)
  const [quitting, setQuitting] = useState<'keep' | 'stop' | null>(null)
  const quittingRef = useRef<'keep' | 'stop' | null>(null)

  useEffect(() => api.onQuitRequested(info => {
    if (quittingRef.current !== null) return
    setPending(info)
  }), [])

  const close = () => {
    if (quittingRef.current !== null) return
    setPending(null)
    void api.cancelAppQuit().catch(() => {})
  }

  const confirm = useCallback((stopMachines: boolean) => {
    if (quittingRef.current !== null) return
    const mode = stopMachines ? 'stop' : 'keep'
    quittingRef.current = mode
    setQuitting(mode)
    api.confirmAppQuit(stopMachines).catch((err: unknown) => {
      quittingRef.current = null
      setQuitting(null)
      showError(err)
    })
  }, [])

  useEffect(() => {
    if (desktopPlatform() === 'mac') return
    const onKeyDown = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.metaKey || event.altKey || event.shiftKey) return
      if (event.code !== 'KeyQ') return
      const focusTarget = event.target instanceof HTMLElement ? event.target : document.activeElement
      if (shouldIgnoreQuitShortcut(focusTarget)) return
      event.preventDefault()
      if (quittingRef.current !== null) return
      const info = infoFromProfiles(profilesRef.current)
      if (info.runningLocal === 0 && info.runningRemote === 0 && info.openBrowsers === 0) {
        confirm(false)
        return
      }
      setPending(cur => cur ?? info)
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [confirm])

  const runningLocal = pending?.runningLocal ?? 0
  const winDesktop = isWindowsDesktop()

  return (
    <AlertDialog open={pending !== null} onOpenChange={next => { if (!next) close() }}>
      <AlertDialogPopup className={runningLocal > 0 ? 'max-w-dialog-md' : undefined}>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('Quit anclav?')}</AlertDialogTitle>
          <AlertDialogDescription>{pending ? quitBody(pending, winDesktop) : null}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <QuitActions
            runningLocal={runningLocal}
            winDesktop={winDesktop}
            quitting={quitting}
            onCancel={close}
            onConfirm={confirm}
          />
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}
