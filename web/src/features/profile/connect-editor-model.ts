/* Pure helpers for the guided «Connect external app» dialog. */
import { api, type ExternalAppView, type ProfileDetail, type ProjectView, type ServerView } from '~/shared/api'
import { dualModeAgent, isAiIde } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'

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
        t('Pick your project folder above (or click Add folder… to attach one from this computer).'),
        t('Click Open above — it connects over SSH to {host} and opens {path} inside the machine.', {
          host, path,
        }),
        t('Use the built-in agent chat in {app}, or open its terminal (Ctrl+`) and run claude, opencode, or codex — all files and commands stay inside the machine.', {
          app: app.title,
        }),
      ],
    }
  }
  return {
    steps: [
      t('Pick your project folder above and make sure an agent CLI is installed and signed in under anclav → AI Agents.'),
      t('Click Open above — it connects over SSH to {host} and opens {path} inside the machine.', {
        host, path,
      }),
      t('Inside {app}, open the integrated terminal (Ctrl+`) and run claude, opencode, or codex to code with an agent (or install an AI agent extension into the {host} SSH environment).', {
        app: app.title, host,
      }),
    ],
  }
}

function managerGuide(app: Pick<ExternalAppView, 'id'>, host: string, path: string): AppGuide {
  switch (app.id) {
    case 't3code':
      return {
        steps: [
          t('First, install the agent CLI (Claude Code, Codex, OpenCode) and sign in or add your API key in anclav → AI Agents — do not re-install CLIs inside T3 Code.'),
          t('Click Open above, then open Settings → Environments → Add environment → SSH, enter {host}, and save (first connect installs T3 Code\'s remote runtime automatically).', { host }),
          t('Click Add project, pick the {host} SSH environment (not Local), and open {path}.', { host, path }),
          t('Open Settings → Providers in T3 Code with the {host} environment selected: it automatically detects CLIs from /usr/local/bin and uses the accounts/keys already configured in anclav.', { host }),
        ],
      }
    case 'orca':
      return {
        steps: [
          t('Install the coding CLIs you need and sign in or add API keys once in anclav → AI Agents (Orca runs them inside this machine).'),
          t('Click Open above, then open Settings → SSH (SSH Hosts), click Add Target, enter {host} (user, key, and proxy come from ~/.ssh/config), click Test, then Save.', { host }),
          t('Create or open a workspace, pick {host} instead of Local, and choose {path}.', { host, path }),
          t('Select your agent in Orca — it picks up the CLIs in /usr/local/bin and credentials already configured in anclav → AI Agents automatically.'),
        ],
      }
    case 'herdr':
      return {
        command: { label: t('CLI command'), value: `hc machine add ${host}` },
        steps: [
          t('Install the coding CLIs you need and sign in or add API keys once in anclav → AI Agents.'),
          t('Click Open above, then open Settings → Machines (or Add machine in the sidebar) and pick {host} from ~/.ssh/config — or run the CLI command above.', { host }),
          t('Open {path} in the machine\'s workspace — herdr keeps your agent sessions running in the background over SSH.', { path }),
          t('Launch claude, codex, or opencode in the workspace: they are already in /usr/local/bin with the credentials set in anclav.'),
        ],
      }
    case 'opencode':
      return {
        command: { label: t('SSH command'), value: `ssh ${host}` },
        steps: [
          t('Install OpenCode and add your provider API keys or custom endpoints (or import them from this computer) once in anclav → AI Agents.'),
          t('Click Open above, then press ⌘⇧P (or open Server Settings) → Add SSH Server and select {host} from ~/.ssh/config.', { host }),
          t('Open {path} on the connected server (or run ssh {host} and launch opencode inside {path}).', { host, path }),
          t('OpenCode automatically uses the provider keys, models, and config stored inside this machine — no second setup on this computer needed.'),
        ],
      }
    case 'claude':
      return {
        steps: [
          t('Install Claude Code and sign in (or set an API key / custom endpoint) in anclav → AI Agents.'),
          t('Click Open above, switch to the Code tab, and click the Environment selector below the prompt (Local) → Add SSH Connection.'),
          t('Enter host {host}, connect, and select project folder {path}.', { host, path }),
          t('Claude Desktop drives Claude Code inside this machine using the remote CLI and authentication from anclav (not your local environment).'),
        ],
      }
    case 'codex':
      return {
        steps: [
          t('Install Codex and sign in or add your OpenAI API key in anclav → AI Agents.'),
          t('Click Open above, then open Settings → Connections, click Add under SSH, and enter host {host}.', { host }),
          t('Select {host} as the workspace environment (not Local) and open {path}.', { host, path }),
          t('Codex runs directly inside this machine using the CLI in /usr/local/bin and credentials configured in anclav.'),
        ],
      }
    case 'cmux':
      return {
        command: { label: t('CLI command'), value: `cmux ssh ${host}` },
        steps: [
          t('Install your coding CLIs and sign in or add API keys once in anclav → AI Agents.'),
          t('Click Open above, then run cmux ssh {host} to open a dedicated remote workspace for this machine.', { host }),
          t('Run cd {path} inside the workspace and start claude, codex, or opencode directly from /usr/local/bin.', { path }),
          t('Your credentials, remote ports, file drag-and-drop, and agent notifications work automatically over SSH.'),
        ],
      }
    case 'antigravity':
      return {
        command: { label: t('SSH command'), value: `ssh ${host}` },
        steps: [
          t('Install and sign in to your agent CLIs (including Antigravity CLI agy, Claude Code, or OpenCode) under anclav → AI Agents.'),
          t('Connect Antigravity 2.0 to anclav via MCP (Settings → MCP in anclav) so Antigravity can run commands and browse directly inside this machine, or click Open above and run ssh {host} in a terminal.', { host }),
          t('Inside the machine, open {path} and run agy, claude, opencode, or codex.', { path }),
        ],
      }
    case 'superset':
      return {
        steps: [
          t('Install the coding CLIs you need and sign in or add API keys once in anclav → AI Agents.'),
          t('Click Open above, then open Settings → Remote Hosts and add {host} from ~/.ssh/config.', { host }),
          t('Create a new task or workspace targeting {host} and point it to {path}.', { host, path }),
          t('Superset runs agents inside this machine using the CLIs in /usr/local/bin and accounts/keys already configured in anclav.'),
        ],
      }
    default:
      return {
        steps: [
          t('Install your coding CLIs and sign in or add API keys once in anclav → AI Agents.'),
          t('Click Open above, add an SSH host or environment with alias {host}, and open {path}.', {
            host, path,
          }),
        ],
      }
  }
}
