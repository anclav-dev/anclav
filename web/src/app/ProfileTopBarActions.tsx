/* The parts of `ProfileTopBar` that act: the `⋯` ProfileMenu (right after the
   profile's name), the center workspace group ⚙ | Explorer | Terminal ⌃~ |
   Browser (uniform across macOS, Linux, and Windows, well clear of Windows
   window controls), and the brand-orange primary action (Start | Browser |
   Connect app) on the right. Active workspace modes show a clear `aria-pressed`
   + `bg-accent text-foreground` state. */
import { CompassIcon, FolderOpenIcon, SettingsIcon, SquareTerminalIcon } from 'lucide-react'

import { ProfileMenu, type useMachine } from '~/features/profile'
import type { ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { isMacPlatform } from '~/shared/lib/keybindings'
import { STATE_WORD } from '~/shared/profile-words'
import { Button, IconButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ShortcutHint } from '~/shared/ui/shortcut-hint'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'

import { EditorPrimaryButton } from './ProfileTopBarEditor'
import type { WorkspaceSurface } from './workspace-mode-model'
import { ActionKeys, Hint } from '~/shared/ui/hint'

export type TopBarProfile = ProfileSummary & { encrypted?: boolean }

export function TopBarPrimary({
  view, browserOnly, browserActive, pageWaits, onStart, onBrowser, onOpenConnectDialog,
}: {
  view: ReturnType<typeof useMachine>['view']
  browserOnly: boolean
  browserActive: boolean
  pageWaits: boolean
  onStart: () => void
  onBrowser: () => void
  onOpenConnectDialog: () => void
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
      <Hint wrap side="bottom" action="machine.toggle" text={view.busy ? '' : t('Turn on this profile\'s machine')}>
        <StartButton size="xs" variant="default" busy={view.busy} disabled={view.busy} onClick={onStart}>
          {view.busy ? STATE_WORD[view.shown] : t('Start')}
          {!view.busy ? <ShortcutHint action="machine.toggle" placement="overlay-bottom-end" /> : null}
        </StartButton>
      </Hint>
    )
  }
  if (browserOnly) {
    const disabled = (!view.canConnect || view.restarting) && !browserActive
    return (
      <Hint wrap side="bottom" action="browser.show"
        text={disabled ? t('Start the machine first') : t('This profile\'s own browser, apart from yours')}>
      <Button
        size="xs"
        variant={browserActive ? 'ghost' : 'default'}
        disabled={disabled}
        aria-pressed={browserActive}
        data-pressed={browserActive ? '' : undefined}
        onClick={onBrowser}
        aria-label={pageWaits ? t('Browser: a page waits in it') : undefined}
      >
        <CompassIcon aria-hidden />
        {t('Browser')}
        {pageWaits ? <Dot tone="attention" aria-hidden /> : null}
      </Button>
      </Hint>
    )
  }
  return <EditorPrimaryButton onOpenConnectDialog={onOpenConnectDialog} />
}

export function TopBarModes({
  view, hasBrowser, browserOnly, browserPrimary, pageWaits, surface, terminalOpen,
  configuring = false, onConfigure, onFiles, onBrowser, onTerminal,
}: {
  view: ReturnType<typeof useMachine>['view']
  hasBrowser: boolean
  browserOnly: boolean
  browserPrimary: boolean
  pageWaits: boolean
  surface: WorkspaceSurface
  terminalOpen: boolean
  configuring?: boolean
  onConfigure?: () => void
  onFiles?: () => void
  onBrowser: () => void
  onTerminal?: () => void
}) {
  const terminalHint = isMacPlatform() ? '⌃~' : 'Ctrl+~'
  const filesActive = surface === 'files'
  const browserActive = surface === 'browser'
  const machineReady = view.canConnect && !view.restarting
  const browserDisabled = !machineReady && !browserActive
  const terminalDisabled = !machineReady && !terminalOpen
  const startFirstHint = t('Start the machine first')
  const hasModeButtons = Boolean(onFiles || (!browserOnly && onTerminal) || (hasBrowser && !browserPrimary))
  return (
    <div data-topbar-modes className="flex shrink-0 items-center gap-1.5">
      {onConfigure ? (
        <>
          <TopBarSettingsButton configuring={configuring} onConfigure={onConfigure} />
          {hasModeButtons ? <span aria-hidden className="mx-0.5 h-3.5 w-px bg-border/60" /> : null}
        </>
      ) : null}
      {onFiles ? (
        <Tooltip>
          <TooltipTrigger
            render={(
              <Button
                size="xs"
                variant="ghost"
                aria-label={t('Explorer')}
                aria-pressed={filesActive}
                data-pressed={filesActive ? '' : undefined}
                onClick={onFiles}
              />
            )}
          >
            <FolderOpenIcon aria-hidden />
            <span className="@max-[960px]/topbar:hidden">{t('Explorer')}</span>
          </TooltipTrigger>
          <TooltipPopup side="bottom" hint={t('Browse and edit the files inside this machine')} shortcut={<ActionKeys action="files.show" />}>{t('Explorer')}</TooltipPopup>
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
              <span className="@max-[960px]/topbar:hidden">{t('Terminal')}</span>
              <span aria-hidden className="font-mono text-2xs text-muted-foreground @max-[1080px]/topbar:hidden">{terminalHint}</span>
            </Button>
          </TooltipTrigger>
          <TooltipPopup side="bottom" hint={terminalDisabled ? startFirstHint : t('The machine\'s command line, at the bottom')}
            shortcut={terminalDisabled ? undefined : <ActionKeys action="terminal.show" />}>
            {t('Terminal')}
          </TooltipPopup>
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
              <CompassIcon aria-hidden />
              <span className="@max-[960px]/topbar:hidden">{t('Browser')}</span>
              {pageWaits ? <Dot tone="attention" aria-hidden /> : null}
            </Button>
          </TooltipTrigger>
          <TooltipPopup side="bottom" hint={browserDisabled ? startFirstHint : t('This profile\'s own browser, apart from yours')}
            shortcut={browserDisabled ? undefined : <ActionKeys action="browser.show" />}>
            {pageWaits ? t('Browser: a page waits in it') : t('Browser')}
          </TooltipPopup>
        </Tooltip>
      ) : null}
    </div>
  )
}

/** ⚙, at the leading edge of the workspace mode group: the profile's full settings (again: back to its page). */
export function TopBarSettingsButton({ configuring, onConfigure }: { configuring: boolean; onConfigure: () => void }) {
  return (
    <IconButton
      data-topbar-settings
      hintSide="bottom"
      action="profile.settings"
      label={t('Profile settings')}
      hint={t('Network, apps, hardware and other settings of this profile')}
      aria-pressed={configuring}
      data-pressed={configuring ? '' : undefined}
      onClick={onConfigure}
    >
      <SettingsIcon aria-hidden />
    </IconButton>
  )
}

/** The `⋯` menu, right after the profile's name: the same items as before. */
export function TopBarMenu({
  liveProfile, view, browserOnly, terminalOpen, onRestart, onStop, onTerminal, onRename, onEditAppearance,
  onModules, onCustomizeHub, onDeleted, onCloned,
}: {
  liveProfile: TopBarProfile
  view: ReturnType<typeof useMachine>['view']
  browserOnly: boolean
  terminalOpen: boolean
  onRestart: () => void
  onStop: () => void
  onTerminal?: () => void
  onRename: () => void
  onEditAppearance: () => void
  onModules?: () => void
  onCustomizeHub?: () => void
  onDeleted?: () => void
  onCloned?: (id: string) => void
}) {
  return (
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
  )
}
