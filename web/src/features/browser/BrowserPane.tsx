/* An embedded profile browser tab inside the main window's `WorkArea`: uses
   the shared `BrowserSurface` inside `PaneFrame` with 1-click guest window
   switching (normal / Private) and «Open in a separate window» pop-out. */
import { useRef } from 'react'
import { ExternalLinkIcon, LayersIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { PaneFrame, type PaneControls } from '~/shared/ui/pane-frame'

import { BrowserAgentBar } from './BrowserAgentBar'
import { BrowserSurface, type BrowserSurfaceHandle } from './BrowserSurface'
import { BrowserVaultPopover } from './BrowserVaultPopover'

export function BrowserPane({
  profileId,
  title,
  url,
  requestSeq,
  controls,
  onPopOut,
}: {
  profileId: string
  title: string
  url?: string
  requestSeq?: number
  controls: PaneControls
  onPopOut?: () => void
}) {
  const surfaceRef = useRef<BrowserSurfaceHandle | null>(null)
  return (
    <PaneFrame
      title={title}
      controls={controls}
      actions={(
        <>
          <BrowserAgentBar profileId={profileId} />
          <BrowserVaultPopover
            profileId={profileId}
            onFocusBrowser={() => surfaceRef.current?.focus()}
            onSuppressClipboard={on => surfaceRef.current?.suppressClipboard(on)}
          />
          <IconButton label={t('Switch browser window')} hint={t('Flip between the browser\'s windows, such as a private one')}
            onClick={() => surfaceRef.current?.switchWindow()}>
            <LayersIcon aria-hidden />
          </IconButton>
          {onPopOut ? (
            <IconButton label={t('Open in a separate window')} hint={t('Move this browser into its own window; it keeps running')} onClick={onPopOut}>
              <ExternalLinkIcon aria-hidden />
            </IconButton>
          ) : null}
        </>
      )}
    >
      <BrowserSurface
        profileId={profileId}
        url={url}
        requestSeq={requestSeq}
        embedded
        surfaceRef={surfaceRef}
      />
    </PaneFrame>
  )
}
