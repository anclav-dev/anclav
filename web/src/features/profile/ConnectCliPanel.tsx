/* In-machine CLI launch panel and reusable copyable command row for `ConnectEditorDialog`. */
import { CopyIcon, SquareTerminalIcon } from 'lucide-react'

import { buildSshCliCommand, type DualModeAgent } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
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

export function ConnectCliPanel({
  agent,
  sshAlias,
  guestPath,
  directHost = false,
  cliInstalled,
  launchingCli,
  onLaunchCli,
  onCopy,
  onOpenProviders,
}: {
  agent: DualModeAgent
  sshAlias: string
  guestPath: string
  directHost?: boolean
  cliInstalled: boolean | null
  launchingCli: boolean
  onLaunchCli: () => void
  onCopy: (value: string, toast: string) => void
  onOpenProviders?: () => void
}) {
  const sshCommand = buildSshCliCommand(sshAlias, guestPath, agent.cliCommand, directHost)
  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex flex-col items-start gap-1.5">
        <Button size="sm" disabled={launchingCli} onClick={onLaunchCli}>
          {launchingCli ? <Spinner size="xs" /> : <SquareTerminalIcon aria-hidden />}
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
      {cliInstalled === false ? (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded-md stage-panel px-2.5 py-2 text-xs text-muted-foreground">
          <span>{t('{name} CLI is not installed in this profile yet.', { name: agent.displayTitle })}</span>
          {onOpenProviders ? (
            <InlineButton tone="accent" className="gap-1 text-xs" onClick={onOpenProviders}>
              {t('Configure → AI Agents')}
            </InlineButton>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
