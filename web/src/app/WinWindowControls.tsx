/* Windows 11 Fluent frameless window caption controls (Minimize / Maximize or
   Restore / Close) pinned top-right inside the unified 44 px header row.
   Renders exclusively inside the Windows Tauri shell (`data-desktop="windows"`);
   returns `null` on macOS, Linux, and browser previews. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'

import { t } from '~/shared/i18n'
import { isTyping } from '~/shared/lib/keybindings'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button } from '~/shared/ui/button'

const BASE_BTN =
  'h-full rounded-none border-0 p-0 text-muted-foreground shadow-none transition-colors [&:active:not([aria-haspopup])]:scale-100'
const CAPTION_BTN = `${BASE_BTN} [:hover,[data-pressed]]:bg-foreground/8 [:hover,[data-pressed]]:text-foreground`
const CLOSE_BTN = `${BASE_BTN} [:hover,[data-pressed]]:bg-destructive [:hover,[data-pressed]]:text-foreground`

function isWindowsCaptionHost(): boolean {
  if (typeof document === 'undefined' || !isTauri()) return false
  const marked = document.documentElement.dataset.desktop
  return marked ? marked === 'windows' : desktopPlatform() === 'windows'
}

export function WinWindowControls() {
  const active = isWindowsCaptionHost()
  const [maximized, setMaximized] = useState(false)
  const [fullscreen, setFullscreen] = useState(false)
  const fullscreenRef = useRef(false)
  const aliveRef = useRef(true)

  const sync = useCallback(() => {
    const win = getCurrentWindow()
    void Promise.all([win.isMaximized(), win.isFullscreen()])
      .then(([max, fs]) => {
        if (!aliveRef.current) return
        fullscreenRef.current = fs
        setMaximized(max)
        setFullscreen(fs)
        document.documentElement.toggleAttribute('data-fullscreen', fs)
      })
      .catch(() => {})
  }, [])

  useEffect(() => {
    if (!active) return
    aliveRef.current = true
    let unlisten: (() => void) | undefined
    const win = getCurrentWindow()
    sync()
    void win.onResized(sync)
      .then(stop => {
        if (aliveRef.current) unlisten = stop
        else stop()
      })
      .catch(() => {})

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing || e.key !== 'F11') return
      if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
      if (e.target instanceof HTMLElement && (isTyping(e.target) || e.target.closest('[data-keybinding-capture]'))) {
        return
      }
      e.preventDefault()
      void win.setFullscreen(!fullscreenRef.current).then(sync, () => {})
    }
    window.addEventListener('keydown', onKeyDown)
    return () => {
      aliveRef.current = false
      unlisten?.()
      window.removeEventListener('keydown', onKeyDown)
    }
  }, [active, sync])

  if (!active) return null

  const onMinimize = () => { void getCurrentWindow().minimize().catch(() => {}) }
  const onClose = () => { void getCurrentWindow().close().catch(() => {}) }
  const onToggleMaximize = () => {
    const win = getCurrentWindow()
    const action = fullscreen ? win.setFullscreen(false) : win.toggleMaximize()
    void action.then(sync, () => {})
  }
  const expanded = maximized || fullscreen

  return (
    <div
      data-win-window-controls
      className="fixed top-0 right-0 z-gate flex h-(--workspace-topbar-height) items-stretch"
    >
      <Button variant="ghost-muted" aria-label={t('Minimize')} onClick={onMinimize} className={CAPTION_BTN}>
        <svg viewBox="0 0 10 10" aria-hidden className="mx-0 size-2.5" fill="none">
          <path d="M0.5 5H9.5" stroke="currentColor" strokeWidth="1" />
        </svg>
      </Button>
      <Button variant="ghost-muted" aria-label={expanded ? t('Restore') : t('Expand')} onClick={onToggleMaximize} className={CAPTION_BTN}>
        {expanded ? (
          <svg viewBox="0 0 10 10" aria-hidden className="mx-0 size-2.5" fill="none">
            <path d="M2.5 2.5V0.5H9.5V7.5H7.5" stroke="currentColor" strokeWidth="1" />
            <rect x="0.5" y="2.5" width="7" height="7" stroke="currentColor" strokeWidth="1" />
          </svg>
        ) : (
          <svg viewBox="0 0 10 10" aria-hidden className="mx-0 size-2.5" fill="none">
            <rect x="0.5" y="0.5" width="9" height="9" stroke="currentColor" strokeWidth="1" />
          </svg>
        )}
      </Button>
      <Button variant="ghost-muted" aria-label={t('Close')} onClick={onClose} className={CLOSE_BTN}>
        <svg viewBox="0 0 10 10" aria-hidden className="mx-0 size-2.5" fill="none">
          <path d="M0.5 0.5L9.5 9.5M9.5 0.5L0.5 9.5" stroke="currentColor" strokeWidth="1" />
        </svg>
      </Button>
    </div>
  )
}
