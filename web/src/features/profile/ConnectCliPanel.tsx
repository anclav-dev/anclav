/* In-machine CLI launch panel and reusable copyable command row for `ConnectEditorDialog`. */
import { CopyIcon, DownloadIcon, SquareTerminalIcon } from 'lucide-react'

import { buildSshCliCommand, type DualModeAgent } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

export function CopyRow({ label, value, copyLabel, toast, onCopy }: {
  label: string
  value: string
  copyLabel: string
  toast: string
  onCopy: (value: string, toast: string) => void
}) {
  return (
    <div className="flex items-center justify-between gap-2 rounded-md stage-panel px-2.5 py-1.5">
      <span className="shrink-0 text-xs text-muted-foreground">{label}</span>
      <span className="min-w-0 flex-1 truncate text-right font-mono text-xs text-foreground select-text">
        <VisibleText text={value} />
      </span>
      <Button size="xs" variant="outline" aria-label={copyLabel} onClick={() => onCopy(value, toast)}>
        <CopyIcon aria-hidden />
        {t('Copy')}
      </Button>
    </div>
  )
}

function HarnessesErrorNotice({ agentName, onRetry, onOpenProviders }: {
  agentName: string
  onRetry?: () => void
  onOpenProviders?: () => void
}) {
  return (
    <div className="flex flex-col gap-2 rounded-md stage-panel px-3 py-2.5">
      <span className="text-xs text-muted-foreground">
        {t('Could not check whether {name} CLI is installed in this profile.', { name: agentName })}
      </span>
      <div className="flex flex-wrap items-center gap-2">
        {onRetry ? (
          <Button size="xs" variant="outline" onClick={onRetry}>
            {t('Retry')}
          </Button>
        ) : null}
        {onOpenProviders ? (
          <Button size="xs" variant="ghost" onClick={onOpenProviders}>
            {t('Configure → AI Agents')}
          </Button>
        ) : null}
      </div>
    </div>
  )
}

function InstallCliPrompt({ agentName, installingCli, onInstallAndLaunchCli, onOpenProviders }: {
  agentName: string
  installingCli: boolean
  onInstallAndLaunchCli?: () => void
  onOpenProviders?: () => void
}) {
  return (
    <div className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2">
        <Button size="sm" disabled={installingCli} onClick={onInstallAndLaunchCli}>
          {installingCli ? <Spinner size="xs" aria-hidden /> : <DownloadIcon aria-hidden />}
          {installingCli
            ? t('Installing {name}…', { name: agentName })
            : t('Install & Launch {name}', { name: agentName })}
        </Button>
        {onOpenProviders ? (
          <Button size="sm" variant="outline" disabled={installingCli} onClick={onOpenProviders}>
            {t('Configure → AI Agents')}
          </Button>
        ) : null}
      </div>
      <span className="text-xs text-muted-foreground">
        {t('{name} CLI is not installed in this profile yet. Install it to launch directly in the terminal.', {
          name: agentName,
        })}
      </span>
    </div>
  )
}

export function ConnectCliPanel({
  agent,
  sshAlias,
  guestPath,
  directHost = false,
  agentsEnabled = true,
  cliInstalled,
  harnessesError = false,
  launchingCli,
  installingCli = false,
  onLaunchCli,
  onInstallAndLaunchCli,
  onRetryHarnesses,
  onCopy,
  onOpenProviders,
}: {
  agent: DualModeAgent
  sshAlias: string
  guestPath: string
  directHost?: boolean
  agentsEnabled?: boolean
  cliInstalled: boolean | null
  harnessesError?: boolean
  launchingCli: boolean
  installingCli?: boolean
  onLaunchCli: () => void
  onInstallAndLaunchCli?: () => void
  onRetryHarnesses?: () => void
  onCopy: (value: string, toast: string) => void
  onOpenProviders?: () => void
}) {
  if (!agentsEnabled) {
    return (
      <div className="rounded-md stage-panel px-3 py-2.5 text-xs text-muted-foreground">
        {t('AI Agents module is turned off for this profile. Turn it on in Modules to use {name} CLI.', {
          name: agent.displayTitle,
        })}
      </div>
    )
  }

  if (harnessesError) {
    return (
      <HarnessesErrorNotice
        agentName={agent.displayTitle}
        onRetry={onRetryHarnesses}
        onOpenProviders={onOpenProviders}
      />
    )
  }

  if (cliInstalled === null) {
    return (
      <div className="flex flex-col items-start gap-2">
        <Button size="sm" disabled>
          <Spinner size="xs" aria-hidden />
          {t('Checking…')}
        </Button>
      </div>
    )
  }

  if (cliInstalled === false) {
    return (
      <InstallCliPrompt
        agentName={agent.displayTitle}
        installingCli={installingCli}
        onInstallAndLaunchCli={onInstallAndLaunchCli}
        onOpenProviders={onOpenProviders}
      />
    )
  }

  const sshCommand = buildSshCliCommand(sshAlias, guestPath, agent.cliCommand, directHost)
  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex flex-col items-start gap-1.5">
        <Button size="sm" disabled={launchingCli} onClick={onLaunchCli}>
          {launchingCli ? <Spinner size="xs" aria-hidden /> : <SquareTerminalIcon aria-hidden />}
          {t('Launch in Terminal')}
        </Button>
        <span className="text-xs text-muted-foreground">
          <VisibleText
            text={t('Starts the built-in terminal in {path} and runs {command}.', {
              path: guestPath,
              command: agent.cliCommand,
            })}
          />
        </span>
      </div>
      <CopyRow
        label={t('External terminal')}
        value={sshCommand}
        copyLabel={t('Copy {command}', { command: sshCommand })}
        toast={t('Copied {command}', { command: sshCommand })}
        onCopy={onCopy}
      />
    </div>
  )
}
