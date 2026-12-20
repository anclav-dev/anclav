/* Settings → MCP: opt-in host-side Model Context Protocol server over stdio
   (`anclav mcp`), 1-click client installer for Claude Desktop / Cursor /
   OpenCode / Claude Code, and collapsible Manual config snippets. Never
   exposed inside guest VMs and never exposes Vault secrets, browser passwords,
   or cookies. */
import { useEffect, useState } from 'react'
import { CheckIcon, ChevronRightIcon, CopyIcon, FileCodeIcon, PlugIcon, WrenchIcon } from 'lucide-react'

import { api, type AppSettings, type McpClientView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { showError } from '~/shared/ui/error-toast'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { showToast } from '~/shared/ui/toast'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { MCP_CLIENTS, buildMcpSnippet, type McpClient } from './mcp-snippets'
import { TemporaryPlaceNote } from './TemporaryPlaceNote'
import { Hint } from '~/shared/ui/hint'

const MCP_TOOLS = ['profiles', 'network', 'modules', 'folders', 'servers', 'system', 'browser'] as const
const COPIED_RESET_MS = 1800

function clientHint(client: McpClient): string {
  const platform = desktopPlatform()
  const isWin = platform === 'windows'
  switch (client) {
    case 'claude-code':
      return isWin
        ? t('Run in your terminal on this computer to add anclav to Claude Code ({path}).', {
            path: '%USERPROFILE%\\.claude.json',
          })
        : t('Run in your terminal on this computer to add anclav to Claude Code.')
    case 'opencode':
      return isWin
        ? t('Merge into {path} on this computer and restart OpenCode.', {
            path: '%USERPROFILE%\\.config\\opencode\\opencode.json',
          })
        : t('Merge into ~/.config/opencode/opencode.json on this computer and restart OpenCode.')
    case 'claude-desktop':
      return t('Paste into {path} and restart Claude Desktop.', {
        path: isWin
          ? '%APPDATA%\\Claude\\claude_desktop_config.json'
          : platform === 'linux'
            ? '~/.config/Claude/claude_desktop_config.json'
            : '~/Library/Application Support/Claude/claude_desktop_config.json',
      })
    case 'json':
      return isWin
        ? t('Paste into Cursor ({cursor}), Windsurf ({windsurf}), or another local MCP client on this computer.', {
            cursor: '%USERPROFILE%\\.cursor\\mcp.json',
            windsurf: '%USERPROFILE%\\.codeium\\windsurf\\mcp_config.json',
          })
        : t('Paste into Cursor or another local MCP client on this computer.')
  }
}

function McpClientStatusBadge({ client }: { client: McpClientView }) {
  if (client.installed) {
    return <Hint text={t('anclav is added to this app')}><Badge size="sm" variant="success">{t('Installed')}</Badge></Hint>
  }
  if (client.detected) {
    return <Hint text={t('The app is on this computer; anclav is not added to it yet')}><Badge size="sm" variant="secondary">{t('Detected')}</Badge></Hint>
  }
  return <Hint text={t('The app was not found on this computer')}><Badge size="sm" variant="outline">{t('Not detected')}</Badge></Hint>
}

function McpClientRow({ client, busy, onInstall, onUninstall }: {
  client: McpClientView
  busy: boolean
  onInstall: () => void
  onUninstall: () => void
}) {
  return (
    <SettingsRow
      icon={<FileCodeIcon />}
      title={(
        <span className="inline-flex flex-wrap items-center gap-1.5">
          <VisibleText text={client.title} />
          <McpClientStatusBadge client={client} />
        </span>
      )}
      description={<span className="font-mono text-2xs"><VisibleText text={client.configPath} /></span>}
      control={client.installed ? (
        <Button size="xs" variant="outline" disabled={busy} onClick={onUninstall}>
          {busy ? <Spinner size="xs" /> : null}
          {t('Remove')}
        </Button>
      ) : (
        <Button size="xs" variant="outline" disabled={busy} onClick={onInstall}>
          {busy ? <Spinner size="xs" /> : null}
          {t('Install')}
        </Button>
      )}
    />
  )
}

function ManualConfigBlock({ cliPath }: { cliPath: string }) {
  const [open, setOpen] = useState(false)
  const [copied, setCopied] = useState(false)
  const [client, setClient] = useState<McpClient>('claude-code')
  const activeClient = MCP_CLIENTS.find(c => c.id === client) ?? MCP_CLIENTS[0]
  const snippet = buildMcpSnippet(client, cliPath)

  useEffect(() => {
    if (!copied) return
    const timer = window.setTimeout(() => setCopied(false), COPIED_RESET_MS)
    return () => window.clearTimeout(timer)
  }, [copied])

  const copySnippet = () => {
    void navigator.clipboard.writeText(snippet).then(() => {
      setCopied(true)
      showToast(activeClient.isCommand ? t('MCP command copied') : t('MCP config copied'), 'success')
    }, e => showError(e))
  }

  return (
    <SettingsNote>
      <Collapsible open={open} onOpenChange={setOpen}>
        <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md text-xs font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
          <ChevronRightIcon aria-hidden
            className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
          <span>{t('Manual config')}</span>
        </CollapsibleTrigger>
        <CollapsiblePanel>
          <div className="space-y-2.5 pt-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <ToggleGroup
                aria-label={t('MCP client')}
                value={[client]}
                onValueChange={next => {
                  const picked = MCP_CLIENTS.find(c => next.includes(c.id) && c.id !== client)
                  if (picked) {
                    setClient(picked.id)
                    setCopied(false)
                  }
                }}
              >
                {MCP_CLIENTS.map(item => (
                  <Toggle key={item.id} value={item.id}>{item.label}</Toggle>
                ))}
              </ToggleGroup>
              <Button size="xs" variant="outline" onClick={copySnippet}>
                {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
                {copied ? t('Copied') : activeClient.isCommand ? t('Copy command') : t('Copy config')}
              </Button>
            </div>
            <pre className="overflow-x-auto rounded-md border border-border/60 bg-field p-3 font-mono text-xs text-foreground">
              <VisibleText text={snippet} />
            </pre>
            <p className="text-xs text-muted-foreground">{clientHint(client)}</p>
          </div>
        </CollapsiblePanel>
      </Collapsible>
    </SettingsNote>
  )
}

export function McpSection({ enabled, cliPath, ssh, onChange }: {
  enabled: boolean
  cliPath: string
  /** While the app runs from a temporary place, the path is not offered to copy. */
  ssh?: AppSettings['ssh']
  onChange: (next: AppSettings) => void
}) {
  const [busy, setBusy] = useState(false)
  const [clients, setClients] = useState<McpClientView[] | null>(null)
  const [busyClientId, setBusyClientId] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    api.listMcpClients().then(
      list => { if (active) setClients(list) },
      () => { if (active) setClients([]) },
    )
    return () => { active = false }
  }, [])

  const toggle = (on: boolean) => {
    setBusy(true)
    api.setMcpEnabled(on).then(onChange, e => showError(e)).finally(() => setBusy(false))
  }

  const installClient = (client: McpClientView) => {
    setBusyClientId(client.id)
    api.installMcpClient(client.id)
      .then(updated => {
        setClients(updated)
        showToast(t('Added anclav to {client}', { client: client.title }), 'success')
        if (!enabled) {
          void api.appSettings().then(onChange, () => {})
        }
      }, e => showError(e))
      .finally(() => setBusyClientId(null))
  }

  const uninstallClient = (client: McpClientView) => {
    setBusyClientId(client.id)
    api.uninstallMcpClient(client.id)
      .then(updated => {
        setClients(updated)
        showToast(t('Removed anclav from {client}', { client: client.title }), 'success')
      }, e => showError(e))
      .finally(() => setBusyClientId(null))
  }

  return (
    <SettingsSection title={t('MCP')} icon={<PlugIcon aria-hidden />}>
      <SettingsRow
        title={t('MCP server on this computer')}
        icon={<PlugIcon />}
        description={t('Runs only on this computer over stdio, never inside VMs, and never exposes Vault secrets, browser passwords, or cookies.')}
        control={(
          <Switch
            aria-label={t('MCP server on this computer')}
            checked={enabled}
            disabled={busy}
            onCheckedChange={v => toggle(Boolean(v))}
          />
        )}
      />
      {clients?.map(client => (
        <McpClientRow
          key={client.id}
          client={client}
          busy={busyClientId === client.id}
          onInstall={() => installClient(client)}
          onUninstall={() => uninstallClient(client)}
        />
      ))}
      <TemporaryPlaceNote ssh={ssh} />
      {ssh?.temporaryPlace ? null : <ManualConfigBlock cliPath={cliPath} />}
      <SettingsRow
        title={t('Exposed tools')}
        icon={<WrenchIcon />}
        description={t('Seven compact tools with no destructive delete actions and no secret access (browser is opt-in per profile).')}
      >
        <div className="flex flex-wrap gap-1.5 ps-6 pt-1 pb-2">
          {MCP_TOOLS.map(name => (
            <Badge key={name} variant="outline" size="sm" className="font-mono">
              {name}
            </Badge>
          ))}
        </div>
      </SettingsRow>
    </SettingsSection>
  )
}
