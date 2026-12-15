/* Cached installed external apps + last-used direct-remote editor preference
   for `ProfileTopBar`'s 1-click «Open in <Editor> ▾» primary CTA. Caches by
   `api.listExternalApps` function identity so production fetches once while
   tests that stub `api.listExternalApps` automatically see fresh results. */
import { useEffect, useState } from 'react'

import { api, type ExternalAppView } from './api'
import { t } from './i18n'
import { STORAGE_KEYS, readStored, removeStored, writeStored } from './storage'

const AI_IDE_IDS = new Set(['antigravity', 'cursor', 'windsurf', 'kiro'])

/** Dual-mode AI agent offering both an in-machine CLI and an optional host Desktop GUI. */
export type DualModeAgent = {
  appId: 'claude' | 'codex' | 'opencode'
  harnessId: 'claude-code' | 'codex' | 'opencode'
  cliCommand: 'claude' | 'codex' | 'opencode'
  displayTitle: string
  desktopTitle: string
}

const DUAL_MODE_AGENTS: Record<string, DualModeAgent> = {
  claude: {
    appId: 'claude',
    harnessId: 'claude-code',
    cliCommand: 'claude',
    displayTitle: 'Claude Code',
    desktopTitle: 'Claude Desktop',
  },
  codex: {
    appId: 'codex',
    harnessId: 'codex',
    cliCommand: 'codex',
    displayTitle: 'Codex',
    desktopTitle: 'Codex',
  },
  opencode: {
    appId: 'opencode',
    harnessId: 'opencode',
    cliCommand: 'opencode',
    displayTitle: 'OpenCode',
    desktopTitle: 'OpenCode',
  },
}

const SAFE_PATH_RE = /^[A-Za-z0-9_./-]+$/
const SAFE_HOST_RE = /^[A-Za-z0-9_.-]+$/

function stripControlChars(value: string): string {
  let out = ''
  for (let i = 0; i < value.length; i += 1) {
    const code = value.charCodeAt(i)
    if (code >= 0x20 && (code < 0x7f || code > 0x9f)) out += value[i]
  }
  return out
}

function posixSingleQuote(value: string): string {
  return `'${value.replaceAll("'", "'\\''")}'`
}

/** Returns the dual-mode CLI + Desktop descriptor when `appId` is a dual-mode AI agent. */
export function dualModeAgent(appId: string): DualModeAgent | null {
  return DUAL_MODE_AGENTS[appId] ?? null
}

/** Display title used in menus, lists, and headers (`claude` → `Claude Code`). */
export function appDisplayTitle(app: Pick<ExternalAppView, 'id' | 'title'>): string {
  return dualModeAgent(app.id)?.displayTitle ?? app.title
}

/** External host GUI title used for Desktop launch controls (`claude` → `Claude Desktop`). */
export function appDesktopTitle(app: Pick<ExternalAppView, 'id' | 'title'>): string {
  return dualModeAgent(app.id)?.desktopTitle ?? app.title
}

/** Builds a POSIX-safe command to run `cliCommand` inside `guestPath` in the built-in terminal. */
export function buildCliTerminalCommand(cliCommand: DualModeAgent['cliCommand'], guestPath: string): string {
  const clean = stripControlChars(guestPath)
  if (!clean || clean === '~') return `cd ~ && ${cliCommand}`
  const target = SAFE_PATH_RE.test(clean) ? clean : posixSingleQuote(clean)
  return clean.startsWith('-') ? `cd -- ${target} && ${cliCommand}` : `cd ${target} && ${cliCommand}`
}

/** Builds a POSIX-safe external `ssh -t` command that never expands shell metacharacters in `guestPath`.
 *  On Direct VPS (`loginShell = true`), wraps in `sh -lc` so `~/.profile` loads `$HOME/.local/bin`
 *  and the host Vault proxy environment before running the agent CLI. */
export function buildSshCliCommand(
  sshAlias: string,
  guestPath: string,
  cliCommand: DualModeAgent['cliCommand'],
  loginShell = false,
): string {
  const cleanHost = stripControlChars(sshAlias)
  const safeHost = SAFE_HOST_RE.test(cleanHost) ? cleanHost : posixSingleQuote(cleanHost)
  const hostArg = cleanHost.startsWith('-') ? `-- ${safeHost}` : safeHost
  const cleanPath = stripControlChars(guestPath)
  const isCleanSimple = !cleanPath || cleanPath === '~' || (SAFE_PATH_RE.test(cleanPath) && !cleanPath.startsWith('-'))
  if (!loginShell) {
    if (!cleanPath || cleanPath === '~') return `ssh -t ${hostArg} "cd ~ && ${cliCommand}"`
    if (isCleanSimple) return `ssh -t ${hostArg} "cd ${cleanPath} && ${cliCommand}"`
    const cdTarget = cleanPath.startsWith('-') ? `-- ${posixSingleQuote(cleanPath)}` : posixSingleQuote(cleanPath)
    return `ssh -t ${hostArg} ${posixSingleQuote(`cd ${cdTarget} && ${cliCommand}`)}`
  }
  const inner = buildCliTerminalCommand(cliCommand, guestPath)
  if (isCleanSimple) return `ssh -t ${hostArg} "sh -lc '${inner}'"`
  const loginCmd = `sh -lc ${posixSingleQuote(inner)}`
  return `ssh -t ${hostArg} ${posixSingleQuote(loginCmd)}`
}

/** Whether the editor has built-in AI agent chat over SSH. */
export function isAiIde(appId: string): boolean {
  return AI_IDE_IDS.has(appId)
}

/** Next-step confirmation toast shown after launching an external app. */
export function externalAppLaunchToast(
  app: Pick<ExternalAppView, 'id' | 'title'>,
  directRemote: boolean,
): string {
  if (!directRemote) return t('Opened {app}', { app: appDesktopTitle(app) })
  if (isAiIde(app.id)) {
    return t('Opened in {app} — use its agent chat or terminal (Ctrl+`) inside this machine', { app: app.title })
  }
  return t('Opened in {app} — open its terminal (Ctrl+`) and run claude, opencode, or codex', { app: app.title })
}

let cachedFn: typeof api.listExternalApps | null = null
let cachedApps: ExternalAppView[] | null = null
let inflight: Promise<ExternalAppView[]> | null = null

const lastEditorListeners = new Set<() => void>()

export function readLastEditor(): string | null {
  const id = readStored(STORAGE_KEYS.lastExternalEditor)?.trim()
  return id || null
}

export function rememberLastEditor(appId: string): void {
  if (!appId.trim()) return
  writeStored(STORAGE_KEYS.lastExternalEditor, appId.trim())
  for (const listener of lastEditorListeners) listener()
}

export function clearLastEditor(): void {
  removeStored(STORAGE_KEYS.lastExternalEditor)
  for (const listener of lastEditorListeners) listener()
}

/** Picks the preferred installed direct-remote editor (last-used if still
 *  installed and direct-remote, otherwise the first installed direct-remote
 *  editor, or `null`). */
export function pickPrimaryEditor(
  apps: readonly ExternalAppView[],
  lastUsedId: string | null = readLastEditor(),
): ExternalAppView | null {
  if (lastUsedId) {
    const preferred = apps.find(app => app.installed && app.directRemote && app.id === lastUsedId)
    if (preferred) return preferred
  }
  const editors = apps.filter(app => app.installed && app.directRemote)
  return editors[0] ?? null
}

/** Returns installed external apps (cached per `api.listExternalApps` reference)
 *  and the current remembered editor id. */
export function useExternalAppsCatalog(): {
  apps: readonly ExternalAppView[]
  loaded: boolean
  lastEditorId: string | null
} {
  const fetchFn = api.listExternalApps
  const [state, setState] = useState<{ fn: typeof fetchFn; apps: ExternalAppView[] } | null>(() => (
    cachedFn === fetchFn && cachedApps ? { fn: fetchFn, apps: cachedApps } : null
  ))
  const [lastEditorId, setLastEditorId] = useState<string | null>(readLastEditor)

  useEffect(() => {
    const sync = () => setLastEditorId(readLastEditor())
    lastEditorListeners.add(sync)
    return () => { lastEditorListeners.delete(sync) }
  }, [])

  useEffect(() => {
    if (cachedFn === fetchFn && cachedApps) return
    let active = true
    if (cachedFn !== fetchFn) {
      cachedFn = fetchFn
      cachedApps = null
      inflight = fetchFn()
        .then(list => {
          if (cachedFn === fetchFn) cachedApps = list
          return list
        })
        .catch(() => {
          if (cachedFn === fetchFn) {
            cachedFn = null
            cachedApps = null
            inflight = null
          }
          return []
        })
    }
    void inflight?.then(list => {
      if (active) setState({ fn: fetchFn, apps: list })
    })
    return () => { active = false }
  }, [fetchFn])

  const ready = state?.fn === fetchFn
    ? state.apps
    : cachedFn === fetchFn && cachedApps
      ? cachedApps
      : null

  return {
    apps: ready ?? [],
    loaded: ready !== null,
    lastEditorId,
  }
}

export function resetExternalAppsCacheForTests(): void {
  cachedFn = null
  cachedApps = null
  inflight = null
}
