/* Pure helpers for the guided «Connect external app» dialog. */
import { api, type ExternalAppView, type ProfileDetail, type ProjectView, type ServerView } from '~/shared/api'
import { appDisplayTitle, dualModeAgent, isAiIde } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'

export { isAiIde }

/** Default home directory inside the profile's Linux machine. */
export function guestHomePath(user: string): string {
  return user === 'root' ? '/root' : `/home/${user}`
}

/** Derives the remote SSH user's home directory from configured servers when a Direct VPS profile is stopped. */
export function serverHomePath(
  servers: readonly ServerView[],
  profile: Pick<ProfileDetail, 'name' | 'serverName'> & { serverId?: string },
): string | null {
  const match = servers.find(s =>
    (profile.serverId && s.id === profile.serverId)
    || (profile.serverName && s.name === profile.serverName)
    || s.profiles.includes(profile.name),
  )
  return match?.user ? guestHomePath(match.user) : null
}

/** Resolves the real remote home directory for a Direct VPS profile without using the microVM persona user. */
export async function resolveDirectHostHome(
  profile: Pick<ProfileDetail, 'id' | 'name' | 'state' | 'serverName'> & { serverId?: string },
): Promise<string | null> {
  if (profile.state === 'running') {
    try {
      const liveHome = await api.filesHome(profile.id)
      if (liveHome.trim()) return liveHome.trim()
    } catch {
      // Fall back to configured server user when the VPS is transiently unreachable.
    }
  }
  try {
    const servers = await api.listServers()
    return serverHomePath(servers, profile)
  } catch {
    return null
  }
}

/** Short role description shown under each installed or dual-mode app in the picker list. */
export function appRoleDescription(app: Pick<ExternalAppView, 'id' | 'kind' | 'installed'>): string {
  if (dualModeAgent(app.id)) {
    return app.installed
      ? t('CLI in machine · Desktop app over SSH')
      : t('CLI in machine · runs in Terminal or SSH')
  }
  if (app.id === 'antigravity' && app.kind === 'manager') return t('AI app · connect via MCP or SSH')
  if (app.kind === 'manager') return t('AI manager · SSH workspace and agents')
  if (isAiIde(app.id)) return t('AI IDE · built-in agent chat over SSH')
  return t('Code editor · run agents in the SSH terminal')
}

/** Splits the catalog into clickable apps (installed on this computer or dual-mode CLI agents) and the rest. */
export function splitExternalApps(apps: readonly ExternalAppView[]): {
  installed: ExternalAppView[]
  notInstalled: ExternalAppView[]
} {
  const installed: ExternalAppView[] = []
  const notInstalled: ExternalAppView[] = []
  for (const app of apps) {
    if (app.installed || dualModeAgent(app.id) !== null) installed.push(app)
    else notInstalled.push(app)
  }
  return { installed, notInstalled }
}

export type AppCompatibility = { compatible: true } | { compatible: false; reason: string }

const MULTI_AGENT_MANAGERS = new Set(['orca', 'herdr', 'superset'])
const DUAL_AGENT_HARNESS: Record<string, string> = {
  claude: 'claude-code',
  codex: 'codex',
  opencode: 'opencode',
}

/** Whether an external app can run against the profile's currently installed AI agents. */
export function appHarnessCompatibility(
  app: Pick<ExternalAppView, 'id' | 'kind' | 'title'>,
  installedIds: ReadonlySet<string> | null,
  agentsEnabled: boolean,
): AppCompatibility {
  if (app.kind === 'editor' || app.id === 'antigravity' || app.id === 'cmux') {
    return { compatible: true }
  }
  if (!agentsEnabled) {
    return { compatible: false, reason: t('AI Agents module is turned off for this profile.') }
  }
  if (installedIds === null) return { compatible: true }

  if (app.id === 't3code') {
    if (
      installedIds.has('claude-code')
      || installedIds.has('codex')
      || installedIds.has('cursor')
      || installedIds.has('antigravity')
    ) {
      return { compatible: true }
    }
    return {
      compatible: false,
      reason: installedIds.has('opencode')
        ? t('Needs Claude Code or Codex (T3 Code does not support OpenCode v2)')
        : t('Needs Claude Code or Codex in AI Agents'),
    }
  }
  if (MULTI_AGENT_MANAGERS.has(app.id)) {
    return installedIds.size > 0
      ? { compatible: true }
      : { compatible: false, reason: t('Install at least one agent in AI Agents first') }
  }
  const requiredHarness = DUAL_AGENT_HARNESS[app.id]
  if (requiredHarness) {
    return installedIds.has(requiredHarness)
      ? { compatible: true }
      : { compatible: false, reason: t('Install {name} in AI Agents first', { name: appDisplayTitle(app) }) }
  }
  return { compatible: true }
}

/** Finds the project newly added when `AddProjectDialog` returns the updated list. */
export function findAddedProject(prev: readonly ProjectView[], next: readonly ProjectView[]): ProjectView | null {
  const known = new Set(prev.map(p => p.name))
  return next.find(p => !known.has(p.name)) ?? null
}

/** Structured guided launch steps for any supported external app. */
export type AppGuide = {
  command?: { label: string; value: string }
  steps: string[]
}

/** App-specific numbered steps (and optional 1-click CLI command) for any external app. */
export function appGuide(
  app: Pick<ExternalAppView, 'id' | 'kind' | 'title'>,
  host: string,
  path: string,
): AppGuide {
  if (app.kind === 'manager') return managerGuide(app, host, path)
  if (isAiIde(app.id)) {
    return {
      steps: [
        t('Pick your project folder above, or click Add folder… to attach one from this computer.'),
        t('Click Open above. It connects over SSH to {host} and opens {path} inside this machine.', {
          host, path,
        }),
        t('Use the built-in agent chat in {app}, or open its terminal (Ctrl+`) and run claude, opencode, or codex. Files, commands, and sign-in links stay inside this machine.', {
          app: app.title,
        }),
      ],
    }
  }
  return {
    steps: [
      t('Pick your project folder above, and install an agent CLI under anclav → AI Agents.'),
      t('Click Open above. It connects over SSH to {host} and opens {path} inside this machine.', {
        host, path,
      }),
      t('Open the integrated terminal in {app} (Ctrl+`) and run claude, opencode, or codex, or install an AI agent extension into the {host} SSH environment.', {
        app: app.title, host,
      }),
    ],
  }
}

function managerGuide(app: Pick<ExternalAppView, 'id'>, host: string, path: string): AppGuide {
  const platform = desktopPlatform()
  const sshConfig = platform === 'windows' ? '%USERPROFILE%\\.ssh\\config' : '~/.ssh/config'
  const shortcut = platform === 'mac' ? '⌘⇧P' : 'Ctrl+Shift+P'
  switch (app.id) {
    case 't3code':
      return {
        steps: [
          t('Install Claude Code, Codex, or Antigravity and add API keys or sign in under anclav → AI Agents. Do not reinstall CLIs inside T3 Code.'),
          t('Click Open above, open Settings → Environments → Add environment → SSH, enter {host}, and save. First connect installs T3 Code\'s remote runtime inside this machine.', { host }),
          t('Click Add project, choose SSH environment {host}, and open folder {path}.', { host, path }),
          t('Open Settings → Providers with {host} selected. Claude Code and Codex pick up /usr/local/bin and your anclav credentials automatically.', { host }),
          t('Using Antigravity in T3 Code? Install Node.js in the machine once (sudo apt-get update && sudo apt-get install -y nodejs), then sign in under {host} → Providers. T3 Code keeps its own antigravity-acp session inside the machine, and the sign-in link opens in this profile\'s browser.', { host }),
        ],
      }
    case 'orca':
      return {
        steps: [
          t('Install your agent CLIs and add API keys or sign in under anclav → AI Agents. Orca runs them inside this machine.'),
          t('Click Open above, open Settings → SSH, click Add Target, enter {host} (user, key, and proxy come from {sshConfig}), click Test, then Save.', { host, sshConfig }),
          t('Create or open a remote workspace on {host} and select folder {path}. Orca installs its remote daemon on first connect.', { host, path }),
          t('Pick your agent in Orca. Claude Code, Codex, and OpenCode reuse /usr/local/bin and credentials from anclav. Antigravity (agy) uses Orca\'s own antigravity-acp session inside the machine and signs in once through this profile\'s browser.'),
        ],
      }
    case 'herdr':
      return {
        command: { label: t('CLI command'), value: `hc machine add ${host}` },
        steps: [
          t('Install your agent CLIs and add API keys or sign in under anclav → AI Agents. API keys stay on this computer and never touch the machine disk.'),
          t('Click Open above, open Settings → Machines (or Add machine in the sidebar), and pick {host} from {sshConfig}, or run the CLI command above.', { host, sshConfig }),
          t('In herdr, choose SSH host {host} and open folder {path}. Agent sessions stay running in the background over SSH.', { host, path }),
          t('Run claude, codex, or opencode in the workspace. They use /usr/local/bin and your anclav credentials, and sign-in links open in this profile\'s browser.'),
        ],
      }
    case 'opencode':
      return {
        command: { label: t('SSH command'), value: `ssh ${host}` },
        steps: [
          t('Install OpenCode and add API keys or custom endpoints (or import them from this computer) under anclav → AI Agents.'),
          t('Click Open above, press {shortcut} (or open Server Settings) → Add SSH Server, and select {host} from {sshConfig}.', { shortcut, host, sshConfig }),
          t('In OpenCode, choose SSH host {host} and open folder {path}.', { host, path }),
          t('OpenCode uses the models and config inside this machine while provider keys stay on this computer. Any sign-in link opens in this profile\'s browser.'),
        ],
      }
    case 'claude':
      return {
        steps: [
          t('Install Claude Code and sign in, or add an API key or custom endpoint, under anclav → AI Agents.'),
          t('Click Open above, switch to the Code tab, and click the Environment selector below the prompt (Local) → Add SSH Connection.'),
          t('Enter host {host}, connect, and open folder {path} on {host}.', { host, path }),
          t('Claude Desktop drives Claude Code inside this machine with your anclav credentials. API keys stay off the machine disk, and sign-in links open in this profile\'s browser.'),
        ],
      }
    case 'codex':
      return {
        steps: [
          t('Install Codex and sign in or add your OpenAI API key under anclav → AI Agents.'),
          t('Click Open above, open Settings → Connections, click Add under SSH, and enter host {host}.', { host }),
          t('Choose SSH host {host} as the workspace environment and open folder {path}.', { host, path }),
          t('Codex runs inside this machine from /usr/local/bin using your anclav credentials. API keys stay off the machine disk, and sign-in links open in this profile\'s browser.'),
        ],
      }
    case 'cmux':
      return {
        command: { label: t('CLI command'), value: `cmux ssh ${host}` },
        steps: [
          t('Install your agent CLIs and add API keys or sign in under anclav → AI Agents. API keys stay on this computer and never touch the machine disk.'),
          t('Click Open above, then run cmux ssh {host} to open a remote workspace on {host}.', { host }),
          t('Run cd {path} inside the workspace and start claude, codex, or opencode from /usr/local/bin.', { path }),
          t('Credentials, forwarded ports, file drag-and-drop, and notifications work over SSH, and sign-in links open in this profile\'s browser.'),
        ],
      }
    case 'antigravity':
      return {
        command: { label: t('SSH command'), value: `ssh ${host}` },
        steps: [
          t('Install and sign in to your agent CLIs (Antigravity CLI agy, Claude Code, or OpenCode) under anclav → AI Agents.'),
          t('Connect Antigravity 2.0 via MCP (Settings → MCP in anclav) so it runs commands and browses inside this machine, or click Open above and run ssh {host} in a terminal.', { host }),
          t('Inside {host}, open {path} and run agy, claude, opencode, or codex. Sign-in links open in this profile\'s browser.', { host, path }),
        ],
      }
    case 'superset':
      return {
        steps: [
          t('Install your agent CLIs and add API keys or sign in under anclav → AI Agents. API keys stay on this computer and never touch the machine disk.'),
          t('Click Open above, open Settings → Remote Hosts, and add {host} from {sshConfig}.', { host, sshConfig }),
          t('Create a remote task or workspace on {host} and open folder {path}.', { host, path }),
          t('Superset runs agents inside this machine using /usr/local/bin and your anclav credentials. Sign-in links open in this profile\'s browser.'),
        ],
      }
    default:
      return {
        steps: [
          t('Install your agent CLIs and add API keys or sign in under anclav → AI Agents. API keys stay on this computer and never touch the machine disk.'),
          t('Click Open above, choose SSH host {host}, and open folder {path}.', { host, path }),
        ],
      }
  }
}
