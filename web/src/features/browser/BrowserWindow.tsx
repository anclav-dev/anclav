/* A profile's browser in a window of its own (ADR 0009, 0010, 0013): thin
   standalone wrapper around `BrowserSurface` with a compact bar offering guest
   window switching (normal / Private) and 1-click docking back into the main
   window's right panel. */
import { useRef, useState } from 'react'
import { GlobeIcon, LayersIcon, MinusIcon, PanelRightIcon, XIcon } from 'lucide-react'

import { api, type BrowserWindowState } from '~/shared/api'
import { readBrowserCloseBehavior } from '~/shared/browser-close-pref'
import { t } from '~/shared/i18n'
import { BrowserCloseDialog } from '~/shared/ui/browser-close-dialog'
import { IconButton } from '~/shared/ui/button'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserAgentBar } from './BrowserAgentBar'
import { BrowserSurface, SCREEN_WITHIN_MS, type BrowserSurfaceHandle } from './BrowserSurface'
import { BrowserVaultPopover } from './BrowserVaultPopover'

export { SCREEN_WITHIN_MS }

export function BrowserWindow({ screenWithin = SCREEN_WITHIN_MS }: { screenWithin?: number } = {}) {
  const [name, setName] = useState('')
  const [profileId, setProfileId] = useState<string | null>(null)
  const [closeOpen, setCloseOpen] = useState(false)
  const surfaceRef = useRef<BrowserSurfaceHandle | null>(null)
  const onState = (s: BrowserWindowState) => {
    setName(s.name)
    if (s.id) setProfileId(s.id)
    document.title = t('{name} — Browser', { name: s.name })
  }
  const hideWindow = () => { void api.browserHide().catch(() => {}) }
  const closeWindow = () => { void api.browserCloseWindow().catch(() => {}) }
  const onCloseClick = () => {
    const behavior = readBrowserCloseBehavior()
    if (behavior === 'close') closeWindow()
    else if (behavior === 'hide') hideWindow()
    else setCloseOpen(true)
  }
  return (
    <div className="flex h-dvh w-full flex-col overflow-hidden bg-background">
      <div data-tauri-drag-region className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-border/60 px-2.5">
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <GlobeIcon aria-hidden className="pointer-events-none size-3.5 shrink-0" />
          <span className="pointer-events-none truncate font-medium text-foreground">
            {name ? <VisibleText text={name} /> : t('Browser')}
          </span>
        </div>
        <div className="flex items-center gap-1">
          <BrowserAgentBar />
          {profileId ? (
            <BrowserVaultPopover
              profileId={profileId}
              onFocusBrowser={() => surfaceRef.current?.focus()}
              onSuppressClipboard={on => surfaceRef.current?.suppressClipboard(on)}
            />
          ) : null}
          <IconButton label={t('Switch browser window')} onClick={() => surfaceRef.current?.switchWindow()}>
            <LayersIcon aria-hidden />
          </IconButton>
          <IconButton label={t('Dock in right panel')} onClick={() => { void api.browserDock().catch(() => {}) }}>
            <PanelRightIcon aria-hidden />
          </IconButton>
          <div className="ml-1.5 flex items-center gap-1 border-l border-border/60 pl-2.5">
            <IconButton label={t('Hide browser (keeps running)')} onClick={hideWindow}>
              <MinusIcon aria-hidden />
            </IconButton>
            <IconButton label={t('Close browser')} onClick={onCloseClick}>
              <XIcon aria-hidden />
            </IconButton>
          </div>
        </div>
      </div>
      <BrowserSurface screenWithin={screenWithin} onState={onState} surfaceRef={surfaceRef} />
      <BrowserCloseDialog
        open={closeOpen}
        onOpenChange={setCloseOpen}
        onConfirmClose={closeWindow}
        onHideInstead={hideWindow}
      />
    </div>
  )
}
