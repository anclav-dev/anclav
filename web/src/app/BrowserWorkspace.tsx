/* Full 100% `Browser` workspace mode (`app/BrowserWorkspace.tsx`):
   - Fills 100% of the profile workspace below `ProfileTopBar` (and above
     `TerminalDrawer` when open).
   - Reuses `BrowserPane` (preserving `BrowserVaultPopover`, guest window
     switching, pop-out to standalone window, and `url`/`requestSeq` navigation).
   - Switching back to `Control Hub` or `Files` keeps the guest browser running
     so returning is instant; only explicit `Close browser` or VM stop ends it. */
import { Suspense, useState } from 'react'
import { GlobeIcon, MinusIcon, XIcon } from 'lucide-react'

import { BrowserPane } from '~/features/browser'
import { readBrowserCloseBehavior } from '~/shared/browser-close-pref'
import { showInBrowserWindow } from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { useProfileState, useProfileSummary } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { BrowserCloseDialog } from '~/shared/ui/browser-close-dialog'
import { Button, IconButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import type { BrowserNavState } from './workspace-mode-model'
import { closeBrowser, workspaces } from './workspace-mode-store'

const noop = () => {}

export function BrowserWorkspace({ profile, browser }: {
  profile: string
  browser: BrowserNavState
}) {
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const [closeOpen, setCloseOpen] = useState(false)
  const state = useProfileState(profile)
  const summary = useProfileSummary(profile)
  const title = summary?.name ? t('{name} — Browser', { name: summary.name }) : t('Browser')
  const stopped = state === 'stopped' || state === 'failed'
  const transitioning = state === 'stopping' || state === 'starting'
  const hide = () => workspaces.showHub(profile)
  const showTools = !stopped && !transitioning
  const onCloseClick = () => {
    if (stopped) {
      closeBrowser(profile)
      return
    }
    const behavior = readBrowserCloseBehavior()
    if (behavior === 'close') closeBrowser(profile)
    else if (behavior === 'hide') hide()
    else setCloseOpen(true)
  }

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
          <GlobeIcon aria-hidden className="size-3.5 shrink-0" />
          <span className="truncate font-medium text-foreground">
            <VisibleText text={title} />
          </span>
        </div>
        <div className="flex shrink-0 items-center gap-1">
          <div ref={setToolbar} className="flex items-center gap-1" />
          <div className={showTools ? 'ml-1.5 flex items-center gap-1 border-l border-border/60 pl-2.5' : 'flex items-center gap-1'}>
            <IconButton label={t('Hide browser (keeps running)')} onClick={hide}>
              <MinusIcon aria-hidden />
            </IconButton>
            <IconButton label={t('Close browser')} onClick={onCloseClick}>
              <XIcon aria-hidden />
            </IconButton>
          </div>
        </div>
      </div>
      {stopped ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center gap-2.5 px-6 text-center">
          <GlobeIcon aria-hidden className="size-5 text-muted-foreground" />
          <p className="text-xs text-muted-foreground">{t('Machine is stopped')}</p>
          <Button size="xs" variant="outline" onClick={() => { startMachineWithCheck(profile).catch(showError) }}>
            {t('Start')}
          </Button>
        </div>
      ) : transitioning ? (
        <div className="flex min-h-0 flex-1 flex-col gap-2 p-4" aria-busy="true" aria-label={t('Starting the browser')}>
          <Skeleton className="h-6 w-full" />
          <Skeleton className="w-full flex-1" />
        </div>
      ) : (
        <Suspense fallback={<Skeleton className="m-4 min-h-0 flex-1" />}>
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
      <BrowserCloseDialog
        open={closeOpen}
        onOpenChange={setCloseOpen}
        onConfirmClose={() => closeBrowser(profile)}
        onHideInstead={hide}
      />
    </section>
  )
}
