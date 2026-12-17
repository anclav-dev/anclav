/* Full 100% `Browser` workspace mode (`app/BrowserWorkspace.tsx`):
   - Fills 100% of the profile workspace below `ProfileTopBar` (and above
     `TerminalDrawer` when open).
   - Reuses `BrowserPane` (preserving `BrowserVaultPopover`, guest window
     switching, pop-out to standalone window, and `url`/`requestSeq` navigation).
   - Its bar ends with the window controls (`HeaderControls`): «–» goes back
     to `Control Hub` keeping the guest browser running, so returning is
     instant; «✕» closes it at once — its tabs come back at its next start
     (the profile's «Restore session», on by default) — and asks first only
     when that setting is off (`useBrowserClose`). Only «✕» or a machine stop
     ends it. */
import { Suspense, useState } from 'react'
import { CompassIcon } from 'lucide-react'

import { BrowserPane, useBrowserClose } from '~/features/browser'
import { showInBrowserWindow } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { effectiveStopReason, stateWord } from '~/shared/profile-words'
import { useProfileSummary } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { showError } from '~/shared/ui/error-toast'
import { HeaderControls } from '~/shared/ui/header-controls'
import { BrowserCanvasSkeleton } from '~/shared/ui/surface-skeletons'

import type { BrowserNavState } from './workspace-mode-model'
import { closeBrowser, workspaces } from './workspace-mode-store'
import { FullText } from '~/shared/ui/hint'
import { StartButton } from '~/shared/ui/start-button'

const noop = () => {}

export function BrowserWorkspace({ profile, browser }: {
  profile: string
  browser: BrowserNavState
}) {
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const summary = useProfileSummary(profile)
  const state = summary?.state
  // The profile's name is in the top bar right above: the bar says only what it is.
  const title = t('Browser')
  const stopped = state === 'stopped' || state === 'failed'
  const transitioning = state === 'stopping' || state === 'starting'
  const stoppedText = state === 'failed' || (state === 'stopped' && effectiveStopReason(summary))
    ? stateWord(state, summary)
    : t('Machine is stopped')
  const hide = () => workspaces.showHub(profile)
  const closing = useBrowserClose({ profileId: profile, close: () => closeBrowser(profile) })
  const showTools = !stopped && !transitioning
  return (
    <section
      aria-label={title}
      data-browser-workspace
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden bg-background animate-enter motion-reduce:animate-none"
    >
      <div
        data-browser-workspace-bar
        className="flex h-8.5 shrink-0 items-center justify-between gap-2 border-b border-border/60 bg-sidebar px-3"
      >
        <div className="flex min-w-0 items-center gap-1.5 text-xs text-muted-foreground">
          <CompassIcon aria-hidden className="size-3.5 shrink-0" />
          <FullText text={title} className="font-medium text-foreground" />
        </div>
        <HeaderControls
          hintSide="bottom"
          divided={showTools}
          minimize={{ onMinimize: hide, label: t('Hide browser (keeps running)'), action: 'browser.show' }}
          closeLabel={t('Close browser')}
          closeHint={t('Quit this browser')}
          onClose={closing.request}
        >
          <div ref={setToolbar} className="flex items-center gap-1" />
        </HeaderControls>
      </div>
      {stopped ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2.5 px-6 text-center">
          <CompassIcon aria-hidden className="size-5 text-muted-foreground" />
          <p className="text-xs text-muted-foreground">{stoppedText}</p>
          <StartButton size="xs" variant="outline" onClick={() => { startMachineWithCheck(profile).catch(showError) }} />
        </div>
      ) : transitioning ? (
        <BrowserCanvasSkeleton label={t('Starting the browser')} />
      ) : (
        <Suspense fallback={<BrowserCanvasSkeleton label={t('Starting the browser')} />}>
          <BrowserPane
            key={profile}
            profileId={profile}
            title={title}
            url={browser.url}
            requestSeq={browser.requestSeq}
            controls={{ focused: true, onFocus: noop, toolbar }}
            onPopOut={() => showInBrowserWindow(profile)}
          />
        </Suspense>
      )}
      {closing.dialog}
    </section>
  )
}
