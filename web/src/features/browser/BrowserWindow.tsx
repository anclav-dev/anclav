/* A profile's browser in a window of its own (ADR 0009, 0010, 0013): thin
   standalone wrapper around `BrowserSurface` with a compact bar offering guest
   window switching (normal / Private), then the window controls
   (`HeaderControls`, hints right under them) in the window's own title bar —
   on macOS the system's buttons sit over its left end (`browser_shape.rs`;
   in full screen, where they hide, the bar takes their room back,
   `styles/desktop.css`), so there is no second header. On Linux the system's
   frame is the header (its name, –, ✕), and the page keeps only the tools: «–» puts the window away with the browser still
   running; «✕» returns the browser to the app — into the profile's work
   area, still running, the same tabs — as the system's own close button and
   ⌘W do (`browser_window.rs`). Only the work area's «✕» stops the browser
   (docs/DESIGN.md §17). */
import { useRef, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { CompassIcon, LayersIcon } from 'lucide-react'

import { api, type BrowserWindowState } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { IconButton } from '~/shared/ui/button'
import { HeaderControls } from '~/shared/ui/header-controls'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserAgentBar } from './BrowserAgentBar'
import { BrowserSurface, SCREEN_WITHIN_MS, type BrowserSurfaceHandle } from './BrowserSurface'
import { BrowserVaultPopover } from './BrowserVaultPopover'

export { SCREEN_WITHIN_MS }

export function BrowserWindow({ screenWithin = SCREEN_WITHIN_MS }: { screenWithin?: number } = {}) {
  const [name, setName] = useState('')
  const [profileId, setProfileId] = useState<string | null>(null)
  const surfaceRef = useRef<BrowserSurfaceHandle | null>(null)
  const onState = (s: BrowserWindowState) => {
    setName(s.name)
    if (s.id) setProfileId(s.id)
    document.title = t('{name} — Browser', { name: s.name })
  }
  const hideWindow = () => { void api.browserHide().catch(() => {}) }
  const returnToApp = () => { void api.browserDock().catch(() => {}) }
  const tools = (
    <>
      <BrowserAgentBar />
      {profileId ? (
        <BrowserVaultPopover
          profileId={profileId}
          onFocusBrowser={() => surfaceRef.current?.focus()}
          onSuppressClipboard={on => surfaceRef.current?.suppressClipboard(on)}
        />
      ) : null}
      <IconButton label={t('Switch browser window')} hint={t('Flip between the browser\'s windows, such as a private one')}
        hintSide="bottom" onClick={() => surfaceRef.current?.switchWindow()}>
        <LayersIcon aria-hidden />
      </IconButton>
    </>
  )
  return (
    <div className="flex h-dvh w-full flex-col overflow-hidden bg-background">
      {isTauri() && desktopPlatform() === 'linux' ? (
        // The system's frame is the header there (its name, –, ✕): only the tools.
        <div data-browser-window-tools className="flex h-9 shrink-0 items-center justify-end gap-1 border-b border-border/60 px-2.5">
          {tools}
        </div>
      ) : (
        <div data-tauri-drag-region data-browser-window-titlebar
          className="flex h-(--detached-topbar-height) shrink-0 items-center justify-between gap-2 border-b border-border/60 pe-3">
          <div data-tauri-drag-region className="flex min-w-0 items-center gap-1.5 text-xs leading-none text-muted-foreground">
            <CompassIcon aria-hidden className="pointer-events-none size-3.5 shrink-0" />
            <span className="pointer-events-none truncate leading-none font-medium text-foreground">
              {name ? <VisibleText text={t('{name} — Browser', { name })} /> : t('Browser')}
            </span>
          </div>
          <HeaderControls
            hintSide="bottom"
            divided
            minimize={{ onMinimize: hideWindow, label: t('Hide browser (keeps running)') }}
            closeLabel={t('Return the browser to the app')}
            closeHint={t('It keeps running, with the same tabs')}
            onClose={returnToApp}
          >
            {tools}
          </HeaderControls>
        </div>
      )}
      <BrowserSurface screenWithin={screenWithin} onState={onState} surfaceRef={surfaceRef} />
    </div>
  )
}
