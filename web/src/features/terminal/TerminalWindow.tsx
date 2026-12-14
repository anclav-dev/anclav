/* A profile's terminal in a window of its own (`terminal.html`,
   apps/desktop/src/terminal_window.rs): it takes the profile's shell over, with
   what was on its screen, and fills the window. Closing the window gives the
   shell back to the profile's page; it never ends it. A shell that ends here
   can be opened anew. Every call acts on this window's own profile. */
import { useEffect, useState } from 'react'

import { api, errorMessage, type TerminalHandle } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ContextMenuHost } from '~/shared/ui/context-menu'
import { Spinner } from '~/shared/ui/spinner'

import { loadTerminalSettings, terminalSettings } from './settings'
import { TerminalSurface } from './TerminalSurface'
import { createView, endedLine, shellOutput, type TerminalView } from './view'

type Phase = { kind: 'opening' } | { kind: 'live' } | { kind: 'ended'; code: number | null } | { kind: 'failed'; reason: string }

type Shown = { view: TerminalView; close: () => void }

/** A new screen with the profile's shell taken over (or started) into it:
 *  its keys go in order, its phases to `onPhase`. */
function openScreen(profileId: string, onPhase: (p: Phase) => void, onBell: () => void): Shown {
  let handle: TerminalHandle | null = null
  let gone = false
  let queue = ''
  let sending = false
  const flush = async () => {
    if (sending || !queue || !handle) return
    sending = true
    const chunk = queue
    queue = ''
    try { await handle.write(chunk) } catch { /* the shell ended: its end says so */ } finally {
      sending = false
      if (queue) void flush()
    }
  }
  const view = createView({
    onData: data => { queue += data; void flush() },
    onResize: (cols, rows) => { void handle?.resize(cols, rows).catch(() => { /* the next size catches up */ }) },
    onLink: uri => { void api.browserShow(profileId, uri).catch(() => { /* the browser window says why */ }) },
    onBell: () => { if (terminalSettings().bell === 'visual') onBell() },
  })
  const output = shellOutput(view.term)
  onPhase({ kind: 'opening' })
  void loadTerminalSettings().then(() => {
    if (gone) return
    return api.openTerminal(profileId, view.term.cols, view.term.rows, e => {
      if (gone) return
      if (e.kind === 'output') output.write(e.data)
      else if (e.kind === 'exit') {
        view.term.write(endedLine(e.code))
        onPhase({ kind: 'ended', code: e.code })
      }
    }).then(opened => {
      if (gone) return
      const shell = opened.handle
      handle = shell
      output.tellTo(bytes => { void shell.drawn(bytes).catch(() => { /* the shell ended */ }) })
      onPhase({ kind: 'live' })
      void handle.resize(view.term.cols, view.term.rows).catch(() => { /* the next size catches up */ })
      void flush()
    })
  }).catch((e: unknown) => { if (!gone) onPhase({ kind: 'failed', reason: errorMessage(e) }) })
  return { view, close: () => { gone = true; view.dispose() } }
}

export function TerminalWindow() {
  const [profileId, setProfileId] = useState('')
  const [shown, setShown] = useState<Shown | null>(null)
  const [phase, setPhase] = useState<Phase>({ kind: 'opening' })
  const [bells, setBells] = useState(0)
  const ring = () => setBells(n => n + 1)

  useEffect(() => {
    let gone = false
    void api.terminalProfile().then(p => {
      if (gone) return
      setProfileId(p.id)
      document.title = t('{name} — terminal', { name: p.name })
      setShown(openScreen(p.id, setPhase, ring))
    }, (e: unknown) => setPhase({ kind: 'failed', reason: errorMessage(e) }))
    return () => { gone = true }
  }, [])
  // A screen replaced, or the window gone: the screen goes, the shell stays.
  useEffect(() => () => shown?.close(), [shown])
  const again = () => { if (profileId) setShown(openScreen(profileId, setPhase, ring)) }

  const live = phase.kind === 'live'
  return (
    <div className="flex h-dvh min-h-0 flex-col bg-background p-2">
      <ContextMenuHost />
      <TerminalSurface className="flex-1" view={shown?.view ?? null} writable={live} bells={bells}
        items={live ? [] : [{ label: t('Reopen'), run: again }]}>
        {live ? null : (
          <div role="status" className="absolute right-3 bottom-3 z-raised flex items-center gap-2 text-xs text-muted-foreground">
            {phase.kind === 'opening' ? <><Spinner className="size-3.5" />{t('Connecting…')}</> : null}
            {phase.kind === 'failed' ? <span className="min-w-0 truncate">{t('The terminal did not open: {error}', { error: phase.reason })}</span> : null}
            {phase.kind === 'ended' ? <span>{t('The shell ended')}</span> : null}
            {phase.kind === 'opening' ? null : <Button size="xs" variant="outline" onClick={again}>{t('Reopen')}</Button>}
          </div>
        )}
      </TerminalSurface>
    </div>
  )
}
