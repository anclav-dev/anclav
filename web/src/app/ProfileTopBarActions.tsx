/* Right-side action cluster for `ProfileTopBar`: Files, Browser, Terminal ⌃~,
   Configure, brand-orange Primary CTA (Start | Browser | Open in <Editor> ▾),
   and the single unified `⋯` ProfileMenu. Active workspace modes show a clear
   `aria-pressed` + `bg-accent text-foreground` state. */
import { FolderOpenIcon, GlobeIcon, SlidersHorizontalIcon, SquareTerminalIcon } from 'lucide-react'

import { ProfileMenu, type useMachine } from '~/features/profile'
import type { ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { isMacPlatform } from '~/shared/lib/keybindings'
import { STATE_WORD } from '~/shared/profile-words'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { Spinner } from '~/shared/ui/spinner'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'

import { EditorPrimaryButton } from './ProfileTopBarEditor'
import type { WorkspaceSurface } from './workspace-mode-model'

export type TopBarProfile = ProfileSummary & { encrypted?: boolean }

function PrimaryAction({
  profileId, view, browserOnly, browserActive, pageWaits, onStart, onBrowser, onOpenConnectDialog,
}: {
  profileId: string
  view: ReturnType<typeof useMachine>['view']
  browserOnly: boolean
  browserActive: boolean
  pageWaits: boolean
  onStart: () => void
  onBrowser: () => void
  onOpenConnectDialog: (initialAppId?: string) => void
}) {
  if (view.shown === 'stopping' || view.restarting) {
    return (
      <Button size="xs" variant="outline" disabled>
        <Spinner size="xs" />
        {view.restarting ? t('Restarting') : STATE_WORD.stopping}
      </Button>
    )
  }
  if (view.action !== 'stop') {
    return (
      <Button size="xs" variant="default" disabled={view.busy} onClick={onStart}>
        {view.busy ? <Spinner size="xs" /> : null}
        {view.busy ? STATE_WORD[view.shown] : t('Start')}
        {!view.busy ? <ShortcutHint action="machine.toggle" placement="overlay-bottom-end" /> : null}
      </Button>
    )
  }
  if (browserOnly) {
    const disabled = (!view.canConnect || view.restarting) && !browserActive
    return (
      <Button
        size="xs"
        variant={browserActive ? 'ghost' : 'default'}
        disabled={disabled}
        aria-pressed={browserActive}
        data-pressed={browserActive ? '' : undefined}
        onClick={onBrowser}
        aria-label={pageWaits ? t('Browser: a page waits in it') : undefined}
      >
        <GlobeIcon aria-hidden />
        {t('Browser')}
        {pageWaits ? <Dot tone="attention" aria-hidden /> : null}
      </Button>
    )
  }
  return <EditorPrimaryButton profileId={profileId} onOpenConnectDialog={onOpenConnectDialog} />
}

function WorkspaceModeButtons({
  view, hasBrowser, browserOnly, browserPrimary, pageWaits, surface, terminalOpen, configuring,
  onFiles, onBrowser, onTerminal, onConfigure,
}: {
  view: ReturnType<typeof useMachine>['view']
  hasBrowser: boolean
  browserOnly: boolean
  browserPrimary: boolean
  pageWaits: boolean
  surface: WorkspaceSurface
  terminalOpen: boolean
  configuring: boolean
  onFiles?: () => void
  onBrowser: () => void
  onTerminal?: () => void
  onConfigure?: () => void
}) {
  const terminalHint = isMacPlatform() ? '⌃~' : 'Ctrl+~'
  const filesActive = surface === 'files'
  const browserActive = surface === 'browser'
  const machineReady = view.canConnect && !view.restarting
  const browserDisabled = !machineReady && !browserActive
  const terminalDisabled = !machineReady && !terminalOpen
  const startFirstHint = t('Start the machine first')
  return (
    <>
      {onFiles ? (
        <Tooltip>
          <TooltipTrigger
            render={(
              <Button
                size="xs"
                variant="ghost"
                aria-label={t('Files')}
                aria-pressed={filesActive}
                data-pressed={filesActive ? '' : undefined}
                onClick={onFiles}
              />
            )}
          >
            <FolderOpenIcon aria-hidden />
            <span className="@max-[720px]/topbar:hidden">{t('Files')}</span>
          </TooltipTrigger>
          <TooltipPopup side="bottom">{t('Files')}</TooltipPopup>
        </Tooltip>
      ) : null}
      {hasBrowser && !browserPrimary ? (
        <Tooltip>
          <TooltipTrigger render={<span className="inline-flex" />}>
            <Button
              size="xs"
              variant="ghost"
              className="disabled:text-muted-foreground"
              disabled={browserDisabled}
              aria-pressed={browserActive}
              data-pressed={browserActive ? '' : undefined}
              onClick={onBrowser}
              aria-label={pageWaits ? t('Browser: a page waits in it') : t('Browser')}
            >
              <GlobeIcon aria-hidden />
              <span className="@max-[720px]/topbar:hidden">{t('Browser')}</span>
              {pageWaits ? <Dot tone="attention" aria-hidden /> : null}
            </Button>
          </TooltipTrigger>
          <TooltipPopup side="bottom" hint={browserDisabled ? startFirstHint : undefined}>
            {pageWaits ? t('Browser: a page waits in it') : t('Browser')}
          </TooltipPopup>
        </Tooltip>
      ) : null}
      {!browserOnly && onTerminal ? (
        <Tooltip>
          <TooltipTrigger render={<span className="inline-flex" />}>
            <Button
              size="xs"
              variant="ghost"
              className="disabled:text-muted-foreground"
              aria-label={t('Terminal')}
              aria-pressed={terminalOpen}
              data-pressed={terminalOpen ? '' : undefined}
              disabled={terminalDisabled}
              onClick={onTerminal}
            >
              <SquareTerminalIcon aria-hidden />
              <span className="@max-[720px]/topbar:hidden">{t('Terminal')}</span>
              <span aria-hidden className="font-mono text-2xs text-muted-foreground @max-[820px]/topbar:hidden">{terminalHint}</span>
            </Button>
          </TooltipTrigger>
          <TooltipPopup side="bottom" hint={terminalDisabled ? startFirstHint : undefined}>
            {t('Terminal')}
          </TooltipPopup>
        </Tooltip>
      ) : null}
      {onConfigure ? (
        <Tooltip>
          <TooltipTrigger
            render={(
              <Button
                size="xs"
                variant="ghost"
                aria-label={t('Configure')}
                aria-pressed={configuring}
                data-pressed={configuring ? '' : undefined}
                onClick={onConfigure}
              />
            )}
          >
            <SlidersHorizontalIcon aria-hidden />
            <span className="@max-[720px]/topbar:hidden">{t('Configure')}</span>
          </TooltipTrigger>
          <TooltipPopup side="bottom">{t('Configure')}</TooltipPopup>
        </Tooltip>
      ) : null}
    </>
  )
}

export function TopBarActions({
  profileId, liveProfile, view, hasBrowser, browserOnly, browserPrimary, pageWaits,
  surface, terminalOpen, configuring = false, onFiles, onBrowser, onTerminal, onConfigure,
  onStart, onRestart, onStop, onRename, onEditAppearance, onOpenConnectDialog,
  onModules, onCustomizeHub, onDeleted, onCloned,
}: {
  profileId: string
  liveProfile: TopBarProfile
  view: ReturnType<typeof useMachine>['view']
  hasBrowser: boolean
  browserOnly: boolean
  browserPrimary: boolean
  pageWaits: boolean
  surface: WorkspaceSurface
  terminalOpen: boolean
  configuring?: boolean
  onFiles?: () => void
  onBrowser: () => void
  onTerminal?: () => void
  onConfigure?: () => void
  onStart: () => void
  onRestart: () => void
  onStop: () => void
  onRename: () => void
  onEditAppearance: () => void
  onOpenConnectDialog: (initialAppId?: string) => void
  onModules?: () => void
  onCustomizeHub?: () => void
  onDeleted?: () => void
  onCloned?: (id: string) => void
}) {
  return (
    <div className="flex shrink-0 items-center gap-1.5">
      <WorkspaceModeButtons
        view={view}
        hasBrowser={hasBrowser}
        browserOnly={browserOnly}
        browserPrimary={browserPrimary}
        pageWaits={pageWaits}
        surface={surface}
        terminalOpen={terminalOpen}
        configuring={configuring}
        onFiles={onFiles}
        onBrowser={onBrowser}
        onTerminal={onTerminal}
        onConfigure={onConfigure}
      />
      <PrimaryAction
        profileId={profileId}
        view={view}
        browserOnly={browserOnly}
        browserActive={surface === 'browser'}
        pageWaits={pageWaits}
        onStart={onStart}
        onBrowser={onBrowser}
        onOpenConnectDialog={onOpenConnectDialog}
      />
      <ProfileMenu
        profile={liveProfile}
        canConnect={view.canConnect}
        canTerminal={(view.canConnect && !view.restarting) || terminalOpen}
        canStop={view.action === 'stop'}
        canRestart={view.shown === 'running' || view.restarting}
        busy={view.busy}
        restarting={view.restarting}
        browserOnly={browserOnly}
        onRestart={onRestart}
        onStop={onStop}
        onTerminal={onTerminal}
        onRename={onRename}
        onEditAppearance={onEditAppearance}
        onModules={onModules}
        onCustomizeHub={onCustomizeHub}
        onDeleted={onDeleted ?? (() => {})}
        onCloned={onCloned}
      />
    </div>
  )
}
