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
import { TerminalLinesSkeleton } from '~/shared/ui/surface-skeletons'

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
        <TerminalLinesSkeleton lines={3} style={{ height: previewHeight(settings) }} label={t('Loading the preview')} className="p-0" />
      }>
        <PreviewScreen settings={settings} />
      </Suspense>
    </TerminalFrame>
  )
}
