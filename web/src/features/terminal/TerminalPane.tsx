/* A terminal tab of a profile's work area: a shell in its machine filling
   the tab, with «Open in Terminal» (the system's) in its group's toolbar and,
   for the profile's first terminal, «Open in a separate window». While that
   shell is in its own window the tab says so in one quiet line, with «Show»
   and «Bring back». Closing the tab ends the shell (asked first while it
   runs, a setting); a tab not shown keeps its shell running. */
import { useEffect, useState, useSyncExternalStore, type ReactNode } from 'react'
import { AppWindowIcon, ExternalLinkIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { PaneFrame, type PaneControls } from '~/shared/ui/pane-frame'
import { TerminalLinesSkeleton } from '~/shared/ui/surface-skeletons'
import { Spinner } from '~/shared/ui/spinner'
import { isWindowsDesktop } from '~/shared/win-bridge'

import {
  bringBack, knownTerminal, reopen, showInWindow, subscribeTerminals, terminalFor, terminalsVersion, watchShells,
  type TerminalSession,
} from './sessions'
import { TerminalSurface } from './TerminalSurface'
import { FullText, Hint } from '~/shared/ui/hint'
import { StartButton } from '~/shared/ui/start-button'

export function TerminalPane({ profileId, slot, title, running, starting = false, controls, onStart, onOpenOutside }: {
  profileId: string
  /** Which of the profile's terminals: 1 is its first. */
  slot: number
  title: string
  /** The machine runs: a shell can open. */
  running: boolean
  /** The machine is starting: wait cleanly and attach once running. */
  starting?: boolean
  controls: PaneControls
  onStart: () => void
  onOpenOutside: () => void
}) {
  const { session, closed } = useSession(profileId, slot, running)
  const state = session?.state
  const alive = state === 'opening' || state === 'live' || state === 'away'
  const canPopOut = slot === 1 && !isWindowsDesktop()
  return (
    <PaneFrame title={title} controls={controls}
      actions={running ? (
        <>
          {canPopOut ? (
            <IconButton label={t('Open in a separate window')} hint={t('Move this shell into its own window; closing it brings it back')}
              onClick={() => showInWindow(profileId)}>
              <AppWindowIcon aria-hidden />
            </IconButton>
          ) : null}
          <IconButton label={t('Open in Terminal')} hint={t('Open this machine in your computer\'s own Terminal app')} onClick={onOpenOutside}><ExternalLinkIcon aria-hidden /></IconButton>
        </>
      ) : null}>
      {!running ? (
        starting ? (
          <Quiet>
            <Spinner className="size-3.5" />
            <span>{t('Starting…')}</span>
          </Quiet>
        ) : (
          <Quiet>
            <span>{t('The machine is off: start it to open a shell.')}</span>
            <StartButton size="xs" variant="outline" onClick={onStart} />
          </Quiet>
        )
      ) : closed ? (
        <Quiet>
          <span>{t('The shell is closed')}</span>
          <Button size="xs" variant="outline" onClick={() => reopen(profileId, slot)}>{t('Open a shell')}</Button>
        </Quiet>
      ) : !session ? (
        <TerminalLinesSkeleton lines={4} className="min-h-0 flex-1" />
      ) : state === 'away' ? (
        <Quiet>
          <span className="min-w-0 truncate">{t('The terminal is open in a separate window')}</span>
          <Button size="xs" variant="outline" onClick={() => showInWindow(profileId)}>{t('Show')}</Button>
          <Hint text={t('Close the separate window and go on with the shell here')}>
            <Button size="xs" variant="ghost" onClick={() => bringBack(profileId)}>{t('Bring back here')}</Button>
          </Hint>
        </Quiet>
      ) : (
        <TerminalSurface flush className="min-h-0 flex-1" view={session.view} writable={state === 'live'} bells={session.bells} autoFocus={controls.focused}
          items={[
            ...(canPopOut ? [{
              label: t('Open in a separate window'), run: () => showInWindow(profileId),
              hint: t('Move this shell into its own window; closing it brings it back'),
            }] : []),
            { label: t('Open in Terminal'), run: onOpenOutside, hint: t('Open this machine in your computer\'s own Terminal app') },
            ...(alive ? [] : [{ label: t('Reopen'), run: () => reopen(profileId, slot), hint: t('Start a new shell in this tab') }]),
          ]}>
          <Status session={session} />
        </TerminalSurface>
      )}
    </PaneFrame>
  )
}

/** What the surface says over the screen: connecting, why it failed, that the
 *  shell ended (with a way to a new one). */
function Status({ session }: { session: TerminalSession }) {
  if (session.state === 'live') return null
  const again = <Button size="xs" variant="outline" onClick={() => reopen(session.profileId, session.slot)}>{t('Reopen')}</Button>
  return (
    <div role="status" className="absolute right-3 bottom-3 z-raised flex max-w-full items-center gap-2 text-xs text-muted-foreground">
      {session.state === 'opening' ? <><Spinner className="size-3.5" />{t('Connecting…')}</> : null}
      {session.state === 'failed' ? <FullText text={t('The terminal did not open: {error}', { error: session.error })} /> : null}
      {session.state === 'ended' ? <span>{t('The shell ended')}</span> : null}
      {session.state === 'opening' ? null : again}
    </div>
  )
}

function Quiet({ children }: { children: ReactNode }) {
  return (
    <div className="flex min-h-9 flex-wrap items-center gap-2 px-3 py-1 text-xs text-muted-foreground">{children}</div>
  )
}

/** The terminal's session, opened when its pane is first shown on a running
 *  machine. One ended from elsewhere stays closed while the pane is shown (`closed`). */
function useSession(profileId: string, slot: number, running: boolean): { session: TerminalSession | null; closed: boolean } {
  useSyncExternalStore(subscribeTerminals, terminalsVersion)
  const key = `${profileId}:${slot}`
  const [asked, setAsked] = useState('')
  useEffect(() => {
    if (!running) return
    watchShells()
    let gone = false
    const existing = knownTerminal(profileId, slot)
    if (existing && (existing.state === 'ended' || existing.state === 'failed')) {
      reopen(profileId, slot)
      void Promise.resolve().then(() => { if (!gone) setAsked(`${profileId}:${slot}`) })
      return () => { gone = true }
    }
    void terminalFor(profileId, slot).then(() => { if (!gone) setAsked(`${profileId}:${slot}`) })
    return () => { gone = true }
  }, [profileId, slot, running])
  const session = knownTerminal(profileId, slot) ?? null
  return { session, closed: !session && asked === key }
}
