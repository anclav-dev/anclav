/* The framed surface a terminal's screen is shown in, in the profile's pane and
   in its own window: the screen fills it and follows its size, takes the keys
   when it is shown, flashes on a visual bell, and its right click does what
   the settings say (its own menu, paste, or copy-or-paste). */
import { useEffect, useEffectEvent, useLayoutEffect, useRef, useState, type ReactNode } from 'react'

import type { TerminalSettings } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import type { MenuEntry } from '~/shared/lib/context-menu'
import { observeResize } from '~/shared/lib/observe-resize'
import { clipboard, useContextItems } from '~/shared/ui/context-menu'

import { onTerminalSettings, terminalSettings } from './settings'
import { TerminalFrame } from './TerminalFrame'
import type { TerminalView } from './view'

const BELL_MS = 150

export function TerminalSurface({ view, writable, bells, autoFocus = true, items, flush, className, children }: {
  view: TerminalView | null
  /** Edge to edge in a pane (`TerminalFrame`). */
  flush?: boolean
  /** Its shell takes keys (pasting is offered). */
  writable: boolean
  /** Rings so far: each new one flashes the surface. */
  bells: number
  /** Focus xterm on mount (`false` for unfocused split panes). */
  autoFocus?: boolean
  /** The place's own menu items, after the terminal's. */
  items?: MenuEntry[]
  className?: string
  /** Over the screen (a state, an action). */
  children?: ReactNode
}) {
  const host = useRef<HTMLDivElement | null>(null)
  const settings = useTerminalSettings()
  const shouldFocus = useEffectEvent(() => autoFocus)

  // The screen moves into this surface, fitted, drawn and taking the keys.
  useLayoutEffect(() => {
    const box = host.current
    if (!box || !view) return
    view.mount(box)
    const frame = window.requestAnimationFrame(() => {
      view.fit()
      if (shouldFocus()) view.term.focus()
    })
    const stop = observeResize(box, () => view.fit())
    return () => {
      window.cancelAnimationFrame(frame)
      stop()
      view.unmount()
    }
  }, [view])

  // A ring flashes the surface for a moment.
  const flash = useRef<HTMLDivElement | null>(null)
  useEffect(() => {
    const el = flash.current
    if (!bells || !el) return
    el.dataset.ringing = ''
    const timer = window.setTimeout(() => { delete el.dataset.ringing }, BELL_MS)
    return () => window.clearTimeout(timer)
  }, [bells])

  useContextItems(host, () => {
    if (!view) return null
    const term = view.term
    const chosen = term.getSelection()
    const paste = () => {
      void clipboard.read().then(text => { if (text) term.paste(text); term.focus() })
    }
    const mode = settings.rightClick
    if (mode === 'paste' || (mode === 'copy-or-paste' && !chosen)) {
      if (writable) paste()
      return []
    }
    if (mode === 'copy-or-paste') {
      void clipboard.write(chosen)
      term.clearSelection()
      return []
    }
    const after = (run: () => void) => () => { run(); term.focus() }
    return [
      { label: t('Copy', undefined, 'ru2'), disabled: !chosen, run: after(() => { void clipboard.write(chosen) }) },
      { label: t('Paste'), disabled: !writable, run: paste },
      { label: t('Select all'), run: after(() => term.selectAll()) },
      'sep',
      { label: t('Clear the screen'), run: after(() => term.clear()), hint: t('Wipe what is shown; programs keep running') },
      ...(items?.length ? ['sep' as const, ...items] : []),
    ]
  })

  return (
    <TerminalFrame theme={settings.theme} flush={flush} className={className}>
      <div ref={host} data-terminal-host className={cn('min-h-0 flex-1', !writable && 'opacity-80')} />
      <div ref={flash} aria-hidden
        className="pointer-events-none absolute inset-0 bg-foreground/8 opacity-0 transition-opacity duration-press data-ringing:opacity-100" />
      {children}
    </TerminalFrame>
  )
}

/** The terminal's settings, current. */
function useTerminalSettings(): TerminalSettings {
  const [settings, setSettings] = useState(terminalSettings)
  useEffect(() => onTerminalSettings(setSettings), [])
  return settings
}
