/* App icon renderer and guided launch screen for ConnectEditorDialog. */
import { useEffect, useRef, useState } from 'react'
import { ArrowLeftIcon, BotIcon, ExternalLinkIcon } from 'lucide-react'

import type { ExternalAppView } from '~/shared/api'
import { appDesktopTitle, appDisplayTitle, dualModeAgent, type DualModeAgent } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import { ConnectCliPanel, CopyRow } from './ConnectCliPanel'
import { appGuide } from './connect-editor-model'
import { ExternalAppGlyph } from './ExternalAppGlyph'
import { GuideStepText } from './GuideStepText'
import { Hint } from '~/shared/ui/hint'

const PNG_DATA_URL_PREFIX = 'data:image/png;base64,'

type ConnectionMode = 'cli' | 'desktop'

/** Renders the real extracted app bundle PNG when available, else a brand SVG glyph or neutral icon. */
export function AppIcon({ app, size = 'md' }: {
  app: Pick<ExternalAppView, 'kind' | 'iconDataUrl'> & { id?: string }
  size?: 'sm' | 'md'
}) {
  const imgSize = size === 'sm' ? 'size-4' : 'size-5'
  const fallbackSize = size === 'sm' ? 'size-3.5' : 'size-4'
  if (app.iconDataUrl?.startsWith(PNG_DATA_URL_PREFIX)) {
    return (
      <img
        src={app.iconDataUrl}
        alt=""
        aria-hidden
        className={`${imgSize} shrink-0 rounded-sm object-contain`}
      />
    )
  }
  return <ExternalAppGlyph id={app.id} kind={app.kind} className={fallbackSize} />
}

export { AppIcon as ExternalAppIcon }

function DesktopGuideBody({ app, desktopTitle, sshAlias, guestPath, showNotInstalledNote, onCopy, onEnsureSshConfig }: {
  app: ExternalAppView
  desktopTitle: string
  sshAlias: string
  guestPath: string
  showNotInstalledNote: boolean
  onCopy: (value: string, toast: string) => void
  onEnsureSshConfig?: () => void
}) {
  const ensuredForRef = useRef<string | null>(null)
  useEffect(() => {
    if (ensuredForRef.current === app.id) return
    ensuredForRef.current = app.id
    onEnsureSshConfig?.()
  }, [app.id, onEnsureSshConfig])
  const guide = appGuide(app, sshAlias, guestPath)
  return (
    <>
      {showNotInstalledNote ? (
        <span className="text-xs text-muted-foreground">
          {t('{app} is not installed on this computer.', { app: desktopTitle })}
        </span>
      ) : null}
      <div className="flex flex-col gap-1.5">
        <CopyRow
          label={t('SSH host')}
          value={sshAlias}
          copyLabel={t('Copy host')}
          toast={t('Copied {host}', { host: sshAlias })}
          onCopy={onCopy}
        />
        <CopyRow
          label={t('Project folder')}
          value={guestPath}
          copyLabel={t('Copy path {path}', { path: guestPath })}
          toast={t('Copied {path}', { path: guestPath })}
          onCopy={onCopy}
        />
        {guide.command ? (
          <CopyRow
            label={guide.command.label}
            value={guide.command.value}
            copyLabel={t('Copy {command}', { command: guide.command.value })}
            toast={t('Copied {command}', { command: guide.command.value })}
            onCopy={onCopy}
          />
        ) : null}
      </div>
      <ol className="flex flex-col gap-2.5 font-sans text-sm text-muted-foreground select-text">
        {guide.steps.map((step, index) => (
          <li key={index} className="flex items-start gap-2.5 leading-relaxed">
            <span className="guide-step-badge mt-0.5 inline-flex size-5 shrink-0 items-center justify-center stage-panel text-2xs font-medium text-muted-foreground tabular-nums">
              {index + 1}
            </span>
            <span className="min-w-0 flex-1">
              <GuideStepText text={step} host={sshAlias} path={guestPath} onCopy={onCopy} />
            </span>
          </li>
        ))}
      </ol>
    </>
  )
}

export function ConnectHandoffBox({
  app, sshAlias, guestPath, directHost = false, agentsEnabled = true, launching, launchingCli = false,
  installingCli = false, cliInstalled = null, harnessesError = false,
  onBack, onLaunch, onLaunchCli, onInstallAndLaunchCli, onRetryHarnesses, onCopy, onEnsureSshConfig, onOpenProviders,
}: {
  app: ExternalAppView
  sshAlias: string
  guestPath: string
  directHost?: boolean
  agentsEnabled?: boolean
  launching: boolean
  launchingCli?: boolean
  installingCli?: boolean
  cliInstalled?: boolean | null
  harnessesError?: boolean
  onBack: () => void
  onLaunch: (app: ExternalAppView) => void
  onLaunchCli?: (agent: DualModeAgent) => void
  onInstallAndLaunchCli?: (agent: DualModeAgent) => void
  onRetryHarnesses?: () => void
  onCopy: (value: string, toast: string) => void
  onEnsureSshConfig?: () => void
  onOpenProviders?: () => void
}) {
  const agent = dualModeAgent(app.id)
  const title = appDisplayTitle(app)
  const desktopTitle = appDesktopTitle(app)
  const defaultMode: ConnectionMode = app.installed ? 'desktop' : 'cli'
  const [modeState, setModeState] = useState<{ appId: string; mode: ConnectionMode } | null>(null)
  const mode: ConnectionMode = modeState?.appId === app.id ? modeState.mode : defaultMode
  const showDesktop = !agent || mode === 'desktop'
  const showProvidersFooter = Boolean(onOpenProviders)
    && !(agent && mode === 'cli' && (cliInstalled === false || harnessesError))

  return (
    <div className="flex flex-col gap-3 rounded-md border border-border/60 bg-muted/40 p-3">
      <div className="flex items-center justify-between gap-2">
        <Button
          variant="ghost"
          aria-label={t('Back to apps')}
          onClick={onBack}
          className="group -ms-1.5 h-auto min-w-0 justify-start gap-2 rounded-sm px-1.5 py-0.5 text-left hover:bg-accent/60"
        >
          <ArrowLeftIcon aria-hidden className="size-4 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground" />
          <AppIcon app={app} />
          <span className="truncate text-sm font-medium text-foreground">{title}</span>
        </Button>
        {showDesktop ? (
          <Button
            size="xs"
            aria-label={t('Open {app}', { app: desktopTitle })}
            disabled={launching || !app.installed}
            onClick={() => onLaunch(app)}
          >
            {launching ? <Spinner size="xs" /> : <ExternalLinkIcon aria-hidden />}
            {agent ? t('Open {app}', { app: desktopTitle }) : t('Open')}
          </Button>
        ) : null}
      </div>
      {agent ? (
        <ToggleGroup
          variant="segmented"
          aria-label={t('Connection mode')}
          value={[mode]}
          onValueChange={next => {
            const picked = next[0]
            if (picked === 'cli' || picked === 'desktop') setModeState({ appId: app.id, mode: picked })
          }}
        >
          <Hint text={t('Run the agent in the machine\'s command line')}><Toggle value="cli">{t('CLI')}</Toggle></Hint>
          <Hint text={t('Use the app on this computer, connected to the machine')}><Toggle value="desktop">{t('Desktop')}</Toggle></Hint>
        </ToggleGroup>
      ) : null}
      {agent && mode === 'cli' ? (
        <ConnectCliPanel
          agent={agent}
          sshAlias={sshAlias}
          guestPath={guestPath}
          directHost={directHost}
          agentsEnabled={agentsEnabled}
          cliInstalled={cliInstalled}
          harnessesError={harnessesError}
          launchingCli={launchingCli}
          installingCli={installingCli}
          onLaunchCli={() => onLaunchCli?.(agent)}
          onInstallAndLaunchCli={() => onInstallAndLaunchCli?.(agent)}
          onRetryHarnesses={onRetryHarnesses}
          onCopy={onCopy}
          onOpenProviders={onOpenProviders}
        />
      ) : (
        <DesktopGuideBody
          app={app}
          desktopTitle={desktopTitle}
          sshAlias={sshAlias}
          guestPath={guestPath}
          showNotInstalledNote={Boolean(agent) && !app.installed}
          onCopy={onCopy}
          onEnsureSshConfig={onEnsureSshConfig}
        />
      )}
      {showProvidersFooter ? (
        <div className="flex items-center border-t border-border/60 pt-2">
          <InlineButton tone="muted" className="gap-1.5 text-xs" onClick={onOpenProviders}>
            <BotIcon aria-hidden className="size-3.5" />
            {t('Open AI Agents')}
          </InlineButton>
        </div>
      ) : null}
    </div>
  )
}
