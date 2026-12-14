/* The preview's screen: one xterm, made when the settings page opens and taken
   apart when it closes, that is written the sample (again when the settings
   change what it says: the greeting, its colours) and has no shell. The
   settings reach it as they reach a real terminal (`xtermOptions`), so a change
   shows at once. It takes no focus, no keys and no mouse, so its cursor stands
   in the chosen style (a real terminal's, out of focus, is an outline). */
import { Terminal } from '@xterm/xterm'
import '@xterm/xterm/css/xterm.css'
import { useEffect, useRef } from 'react'

import type { TerminalSettings } from '~/shared/api'
import { t } from '~/shared/i18n'

import { PREVIEW_COLS, previewRows, previewSample } from './preview-sample'
import { xtermOptions } from './settings'
import { drawWithWebgl } from './view'

const options = (s: TerminalSettings) => ({ ...xtermOptions(s), cursorInactiveStyle: s.cursorStyle })

export function PreviewScreen({ settings }: { settings: TerminalSettings }) {
  const host = useRef<HTMLDivElement>(null)
  const term = useRef<Terminal | null>(null)
  const latest = useRef(settings)
  useEffect(() => { latest.current = settings })

  useEffect(() => {
    const box = host.current
    if (!box) return
    const screen = new Terminal({
      ...options(latest.current), cols: PREVIEW_COLS, rows: previewRows(latest.current), scrollback: 0, disableStdin: true,
    })
    screen.open(box)
    drawWithWebgl(screen)
    term.current = screen
    return () => {
      term.current = null
      screen.dispose()
    }
  }, [])

  // What the screen says follows the settings too: the greeting, and the
  // colours it is drawn in.
  useEffect(() => {
    const screen = term.current
    if (!screen) return
    screen.options = options(settings)
    screen.resize(PREVIEW_COLS, previewRows(settings))
    screen.reset()
    screen.write(previewSample(settings))
  }, [settings])

  return <div ref={host} inert role="img" aria-label={t('Terminal preview')} className="pointer-events-none w-fit select-none [&_.xterm-viewport]:overflow-hidden!" />
}
