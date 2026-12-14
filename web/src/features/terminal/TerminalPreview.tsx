/* Settings → Terminal's preview: a frame of the terminal's own, with the
   sample on a real xterm screen (`PreviewScreen`, loaded when the page opens)
   under the settings as they are chosen. The frame is as high as the screen's
   rows at any size and line height (it never shrinks in the page), and a
   screen wider than the page scrolls sideways in it: nothing is cut. Until it
   loads, placeholder lines keep the height the screen is expected to have. */
import { lazy, Suspense, type ComponentType } from 'react'

import type { TerminalSettings } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Skeleton } from '~/shared/ui/skeleton'

import { previewHeight } from './preview-sample'
import { TerminalFrame } from './TerminalFrame'

const PreviewScreen = lazy<ComponentType<{ settings: TerminalSettings }>>(() =>
  import('./PreviewScreen')
    .then(m => ({ default: m.PreviewScreen as ComponentType<{ settings: TerminalSettings }> }))
    .catch(() => ({ default: () => null })),
)

export function TerminalPreview({ settings, className }: { settings: TerminalSettings; className?: string }) {
  return (
    <TerminalFrame theme={settings.theme} className={cn('shrink-0 overflow-x-auto', className)}>
      <Suspense fallback={
        <div className="flex flex-col gap-2" style={{ height: previewHeight(settings) }} aria-busy="true"
          aria-label={t('Loading the preview')}>
          <Skeleton className="h-3 w-2/5" />
          <Skeleton className="h-3 w-3/5" />
          <Skeleton className="h-3 w-1/2" />
        </div>}>
        <PreviewScreen settings={settings} />
      </Suspense>
    </TerminalFrame>
  )
}
