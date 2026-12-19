/* App quit confirmation modal: shown when the person presses ⌘Q / Ctrl+Q,
   picks Quit in the menu bar, or closes the main window. Leaving anclav keeps
   local machines running in the background unless the person chooses to stop
   them cleanly before exit. */
import { useEffect, useRef, useState } from 'react'

import { api, type ProfileSummary, type QuitRequestInfo } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { useProfiles } from '~/shared/profiles-store'
import {
  AlertDialog, AlertDialogDescription, AlertDialogFooter, AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'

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

function quitBody(info: QuitRequestInfo): string {
  if (info.runningLocal > 0) {
    return tn(info.runningLocal, {
      one: '{n} local machine is running. Leaving anclav keeps it running in the background, or you can stop it now. Open terminals and browser views will close.',
      other: '{n} local machines are running. Leaving anclav keeps them running in the background, or you can stop them now. Open terminals and browser views will close.',
    })
  }
  if (info.runningRemote > 0) {
    return t('Open terminals and browser views will close. Remote machines stay running on their servers.')
  }
  return t('Open terminals and browser views will close.')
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

  useEffect(() => {
    if (desktopPlatform() === 'mac') return
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return
      if (event.key.toLowerCase() !== 'q') return
      event.preventDefault()
      if (quittingRef.current !== null) return
      setPending(cur => cur ?? infoFromProfiles(profilesRef.current))
    }
    window.addEventListener('keydown', onKeyDown, true)
    return () => window.removeEventListener('keydown', onKeyDown, true)
  }, [])

  const close = () => {
    if (quittingRef.current !== null) return
    setPending(null)
  }

  const confirm = (stopMachines: boolean) => {
    if (quittingRef.current !== null) return
    const mode = stopMachines ? 'stop' : 'keep'
    quittingRef.current = mode
    setQuitting(mode)
    api.confirmAppQuit(stopMachines).catch((err: unknown) => {
      quittingRef.current = null
      setQuitting(null)
      showError(err)
    })
  }

  const runningLocal = pending?.runningLocal ?? 0
  const busy = quitting !== null

  return (
    <AlertDialog open={pending !== null} onOpenChange={next => { if (!next) close() }}>
      <AlertDialogPopup className={runningLocal > 0 ? 'max-w-dialog-md' : undefined}>
        <AlertDialogHeader>
          <AlertDialogTitle>{t('Quit anclav?')}</AlertDialogTitle>
          <AlertDialogDescription>{pending ? quitBody(pending) : null}</AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <Button variant="outline" disabled={busy} onClick={close}>{t('Cancel')}</Button>
          {runningLocal > 0 ? (
            <Button variant="destructive-outline" disabled={busy} onClick={() => confirm(true)}>
              {quitting === 'stop' ? <Spinner size="xs" /> : null}
              {quitting === 'stop' ? t('Stopping machines…') : t('Quit & stop machines')}
            </Button>
          ) : null}
          <Button variant="default" data-slot="dialog-action" disabled={busy} onClick={() => confirm(false)}>
            {quitting === 'keep' ? <Spinner size="xs" /> : null}
            {t('Quit')}
          </Button>
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}
