/* A profile's browser in a window of its own (ADR 0009, 0010, 0013): thin
   standalone wrapper around `BrowserSurface` with a compact bar offering guest
   window switching (normal / Private) and 1-click docking back into the main
   window's right panel. */
import { useRef, useState } from 'react'
import { GlobeIcon, LayersIcon, PanelRightIcon } from 'lucide-react'

import { api, type BrowserWindowState } from '~/shared/api'
import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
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
        </div>
      </div>
      <BrowserSurface screenWithin={screenWithin} onState={onState} surfaceRef={surfaceRef} />
    </div>
  )
}
