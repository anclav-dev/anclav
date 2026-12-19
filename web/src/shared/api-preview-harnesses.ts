/* The browser preview's harnesses, keys, own endpoints and variables: the
   catalog's shape, kept per profile in memory. */
import type {
  CoreApi, CoreErrorData, DiscoveredHostConfig, EndpointRow, HarnessAccount, HarnessAction, HarnessesView, HarnessUpdate,
  ProviderSecretTarget,
} from './api-types'
import { ACCOUNTS_APART, changeAccounts } from './api-preview-accounts'
import { CoreError } from './core-errors'

const PROVIDERS: [string, string][] = [
  ['anthropic', 'Anthropic'], ['openai', 'OpenAI'], ['google', 'Google Gemini'], ['xai', 'xAI'],
  ['moonshot', 'Moonshot (Kimi)'], ['openrouter', 'OpenRouter'], ['github', 'GitHub Copilot'],
]
/** id, title, the version the catalog installs, the providers whose keys it
 *  reads, its login command, optional headless login command, and whether the machine tells its sign-in. */
const CATALOG: [string, string, string, string[], string, string | null, boolean][] = [
  ['claude-code', 'Claude Code', '2.1.337', ['anthropic'], 'claude auth login', null, true],
  ['codex', 'Codex CLI', '0.174.0', ['openai'], 'codex login', 'codex login --device-auth', true],
  ['antigravity', 'Antigravity CLI', '1.5.26', [], 'agy', null, true],
  ['copilot', 'GitHub Copilot CLI', '1.0.122', ['github'], 'copilot login', null, true],
  ['cursor', 'Cursor agent', '2026.12.04-3564be9', [], 'cursor-agent login', null, true],
  ['kimi', 'Kimi Code', '2.9.1', ['moonshot'], 'kimi login', null, true],
  ['opencode', 'OpenCode', '2.2.5', PROVIDERS.map(([id]) => id), 'opencode auth login', 'opencode auth login --standalone', true],
]
/** Sample discovered host provider configs for browser preview. */
const SAMPLE_DISCOVERED: DiscoveredHostConfig[] = [
  {
    id: 'opencode:deepseek', source: 'opencode', harness: 'opencode', label: 'DeepSeek',
    destination: 'own-model',
    kind: 'openai-compatible', baseUrl: 'https://api.deepseek.com/v1',
    models: ['deepseek-chat', 'deepseek-reasoner'], hasApiKey: true, hints: [],
  },
  {
    id: 'claude:settings', source: 'claude', harness: 'claude-code', label: 'Claude Code custom endpoint',
    destination: 'own-model',
    kind: 'anthropic-compatible', baseUrl: 'https://gateway.example.com/anthropic',
    models: ['claude-sonnet-4-6'], hasApiKey: true, hints: ['Custom headers'],
  },
]
/** Installed in a new profile: one current, one behind the catalog. */
const INSTALLED: Record<string, string> = { 'claude-code': '2.1.337', codex: '0.170.2' }
/** Every profile starts with one endpoint, so the rows can be reviewed. */
const SAMPLE_ENDPOINT: EndpointRow = {
  name: 'deepseek', kind: 'openai-compatible', url: 'https://api.deepseek.com/v1',
  models: ['deepseek-chat', 'deepseek-reasoner'], hasKey: true, opens: null, blocked: null,
}
const SAMPLE_MODELS = ['deepseek-chat', 'deepseek-reasoner', 'qwen3-coder', 'kimi-k2', 'glm-4.6']

/** The one behind the catalog could not update itself after the last start. */
const SAMPLE_UPDATE_FAILURE: CoreErrorData = { kind: 'offline', code: 'noExit', params: {} }

const kept = new Map<string, HarnessesView>()

/** The preview's versions are plain numbers, the catalog's never behind them. */
function updateOf(installed: string | null, version: string): HarnessUpdate | null {
  if (installed === null) return null
  return installed === version ? 'latest' : 'available'
}

function of(id: string): HarnessesView {
  let v = kept.get(id)
  if (!v) {
    v = {
      harnesses: CATALOG.map(([hid, title, version, providers, login, headlessLogin, tellsSignIn]) => ({
        id: hid, title, version, installed: INSTALLED[hid] ?? null, outdated: hid in INSTALLED && INSTALLED[hid] !== version,
        update: updateOf(INSTALLED[hid] ?? null, version),
        cached: hid === 'claude-code' || hid === 'codex',
        providers, signsIn: providers.length === 0 || hid === 'codex', login, headlessLogin, tellsSignIn,
        permissionMode: 'ask',
        updateFailed: hid === 'codex' ? SAMPLE_UPDATE_FAILURE : null,
        accountsApart: ACCOUNTS_APART.has(hid),
        accounts: hid === 'codex' ? { slots: [{ id: 1, name: 'Personal' }, { id: 2, name: 'Work' }], active: 1 } : null,
      })),
      providers: PROVIDERS.map(([pid, title]) => ({ id: pid, title, hasKey: pid === 'anthropic' })),
      endpoints: [{ ...SAMPLE_ENDPOINT }],
      claudeCode: null,
      variables: ['HF_TOKEN'],
    }
    kept.set(id, v)
  }
  return v
}

function change(id: string, harness: string, action: HarnessAction): HarnessesView {
  const v = of(id)
  for (const h of v.harnesses) {
    if (h.id !== harness) continue
    if (action === 'install') { h.installed = h.version; h.cached = true; h.updateFailed = null }
    if (action === 'remove') h.installed = null
    h.outdated = h.installed !== null && h.installed !== h.version
    h.update = updateOf(h.installed, h.version)
    if (action === 'key') h.signsIn = false
    if (action === 'sign-in') h.signsIn = true
  }
  return { ...v }
}

function endpoints(id: string, edit: (list: EndpointRow[]) => EndpointRow[]): HarnessesView {
  const v = of(id)
  v.endpoints = edit(v.endpoints)
  return { ...v }
}

/** Who the preview's machine is signed in to. */
let signedIn: HarnessAccount[] = [{ id: 'codex', who: 'chris@example.com', plan: 'Plus' }]

async function copyPreviewSecret(text: string): Promise<void> {
  try {
    await navigator.clipboard?.writeText(text)
  } catch {
    // Preview environments without clipboard permission still succeed.
  }
}

function previewSecretFor(v: HarnessesView, target: ProviderSecretTarget): string | null {
  if (target.kind === 'provider') {
    return v.providers.find(p => p.id === target.provider)?.hasKey ? `sk-preview-${target.provider}` : null
  }
  if (target.kind === 'variable') {
    return v.variables.includes(target.name) ? `preview-secret-${target.name.toLowerCase()}` : null
  }
  return v.endpoints.find(e => e.name === target.name)?.hasKey ? `sk-preview-${target.name}` : null
}

type Preview = Pick<CoreApi, 'harnesses' | 'changeHarness' | 'setHarnessPermissionMode' | 'setProviderKey'
  | 'copyProviderSecret'
  | 'harnessAccounts' | 'harnessSignOut' | 'changeHarnessAccounts' | 'addEndpoint'
  | 'removeEndpoint' | 'setEndpointKey' | 'setEndpointModels' | 'fetchModels' | 'setClaudeCodeEndpoint'
  | 'setVariable' | 'discoverHostProviderConfigs' | 'importHostProviderConfigs'>

export function previewHarnessesApi(later: <T>(value: T) => Promise<T>): Preview {
  return {
    harnesses: id => later(of(id)),
    changeHarness: (id, harness, action) => later(change(id, harness, action)),
    setHarnessPermissionMode: (id, harness, mode) => {
      const v = of(id)
      for (const h of v.harnesses) if (h.id === harness) h.permissionMode = mode
      return later({ ...v })
    },
    setProviderKey: (id, provider, key) => {
      const v = of(id)
      for (const p of v.providers) if (p.id === provider) p.hasKey = key !== null
      return later({ ...v })
    },
    async copyProviderSecret(id, target) {
      const value = previewSecretFor(of(id), target)
      if (!value) throw new CoreError({ kind: 'failed', code: 'internal', params: { detail: 'no saved key found' } })
      await copyPreviewSecret(value)
      return later(undefined)
    },
    harnessAccounts: () => later({ stopped: false, accounts: signedIn, unreadable: [] }),
    harnessSignOut: (_, harness) => {
      signedIn = signedIn.filter(a => a.id !== harness)
      return later({ stopped: false, accounts: signedIn, unreadable: [] })
    },
    changeHarnessAccounts: (id, harness, change) => {
      const v = of(id)
      for (const h of v.harnesses) if (h.id === harness) changeAccounts(h, change)
      return later({ ...v })
    },
    addEndpoint: (id, e) => later(endpoints(id, list => [...list, {
      name: e.name, kind: e.kind, url: e.url, models: e.models, headers: e.headers ?? [], hasKey: e.key !== null, blocked: null,
      opens: e.kind === 'local' || e.kind === 'lan' ? e.url.replace(/^http:\/\//, '').split('/')[0] : null,
    }])),
    removeEndpoint: (id, name) => later(endpoints(id, list => list.filter(e => e.name !== name))),
    setEndpointKey: (id, name, key) =>
      later(endpoints(id, list => list.map(e => e.name === name ? { ...e, hasKey: key !== null } : e))),
    setEndpointModels: (id, name, models) =>
      later(endpoints(id, list => list.map(e => e.name === name ? { ...e, models } : e))),
    fetchModels: () => later([...SAMPLE_MODELS]),
    setClaudeCodeEndpoint: (id, name) => {
      const v = of(id)
      v.claudeCode = name
      return later({ ...v })
    },
    setVariable: (id, name, value) => {
      const v = of(id)
      v.variables = value === null ? v.variables.filter(n => n !== name) : [...new Set([...v.variables, name])].sort()
      return later({ ...v })
    },
    discoverHostProviderConfigs: harness => later(
      harness ? SAMPLE_DISCOVERED.filter(item => item.harness === harness) : [...SAMPLE_DISCOVERED],
    ),
    importHostProviderConfigs: (id, selectedIds) => {
      const wanted = new Set(selectedIds)
      let imported = 0
      const v = endpoints(id, list => {
        const next = [...list]
        for (const item of SAMPLE_DISCOVERED) {
          if (!wanted.has(item.id) || !item.kind || !item.baseUrl) continue
          if (next.some(e => e.url === item.baseUrl)) continue
          next.push({
            name: item.id.replace(':', '-'), kind: item.kind, url: item.baseUrl,
            models: item.models, headers: [], hasKey: item.hasApiKey, opens: null, blocked: null,
          })
          imported++
        }
        return next
      })
      return later({ view: v, imported, skipped: Math.max(0, selectedIds.length - imported) })
    },
  }
}
