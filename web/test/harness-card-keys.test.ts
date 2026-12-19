/* Expanded harness (`HarnessCard` + `ProviderKeysPanel`):
   - Real brand icons (`ProviderIcon`) on saved keys, custom credential vars
     (`NEARAI_API_KEY` -> NEAR AI), and provider dropdown options.
   - Secure Copy button calling `api.copyProviderSecret` for provider keys,
     secret variables, and custom endpoints.
   - Clean on-demand `+ Add key` composer (zero lingering input bar below saved
     keys) supporting built-in providers and custom environment variables.
   - Sleek 1-click inline suggestions for unimported host configs (hidden when
     empty). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import {
  api, type DiscoveredHostConfig, type EndpointRow, type HarnessRow, type HarnessesView, type ProviderRow,
  type ProviderSecretTarget,
} from '../src/shared/api.ts'
import type { AccountsCheck } from '../src/features/profile/account-words.ts'
import { HarnessCard } from '../src/features/profile/HarnessCard.tsx'
import type { Work } from '../src/features/profile/providers-work.ts'
import {
  extraCredentialVars, extraEndpoints, toolRows, toolStatusBadge, toolSubtitle, toolTone,
} from '../src/features/profile/tool-rows.ts'

const NO_KEYS: ProviderRow[] = [
  { id: 'anthropic', title: 'Anthropic', hasKey: false },
  { id: 'openai', title: 'OpenAI', hasKey: false },
  { id: 'google', title: 'Google Gemini', hasKey: false },
  { id: 'xai', title: 'xAI', hasKey: false },
  { id: 'moonshot', title: 'Moonshot (Kimi)', hasKey: false },
  { id: 'openrouter', title: 'OpenRouter', hasKey: false },
  { id: 'github', title: 'GitHub Copilot', hasKey: false },
]

const OPENCODE: HarnessRow = {
  id: 'opencode', title: 'OpenCode', version: '2.2.5', installed: '2.2.5', outdated: false, update: 'latest',
  providers: NO_KEYS.map(p => p.id), signsIn: false, login: 'opencode auth login', headlessLogin: null,
  tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
}

const CLAUDE: HarnessRow = {
  id: 'claude-code', title: 'Claude Code', version: '2.1.337', installed: '2.1.337', outdated: false, update: 'latest',
  providers: ['anthropic'], signsIn: false, login: 'claude auth login', headlessLogin: null,
  tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
}

const CODEX: HarnessRow = {
  id: 'codex', title: 'Codex', version: '0.1.0', installed: '0.1.0', outdated: false, update: 'latest',
  providers: ['openai'], signsIn: false, login: 'codex login', headlessLogin: null,
  tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
}

const KIMI: HarnessRow = {
  id: 'kimi', title: 'Kimi', version: '1.0.0', installed: '1.0.0', outdated: false, update: 'latest',
  providers: ['moonshot'], signsIn: false, login: 'kimi login', headlessLogin: null,
  tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
}

const CURSOR: HarnessRow = {
  id: 'cursor', title: 'Cursor', version: '2026.12.04', installed: '2026.12.04', outdated: false, update: 'latest',
  providers: [], signsIn: true, login: 'cursor-agent login', headlessLogin: null,
  tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
}

const ACCOUNTS: AccountsCheck = { status: 'ready', accounts: [], unreadable: [] }
const noop = () => {}

const origSetVariable = api.setVariable
const origCopyProviderSecret = api.copyProviderSecret
const origImportHostConfigs = api.importHostProviderConfigs

afterEach(() => {
  api.setVariable = origSetVariable
  api.copyProviderSecret = origCopyProviderSecret
  api.importHostProviderConfigs = origImportHostConfigs
})

function makeWork(changes: string[]): Work {
  return {
    busy: null,
    failed: () => undefined,
    harness: noop,
    key: noop,
    preset: noop,
    change: async (part, ask) => {
      changes.push(part)
      await ask()
      return true
    },
  }
}

function renderCard(
  view: HarnessesView,
  work: Work,
  detectedHostConfigs: readonly DiscoveredHostConfig[] = [],
) {
  const [row] = toolRows(view.harnesses, [], view)
  return renderUi(h(HarnessCard, {
    row,
    view,
    work,
    profileId: 'p1',
    browserCap: 'ready',
    accounts: ACCOUNTS,
    onAccounts: noop,
    onRetryAccounts: noop,
    onSignIn: noop,
    detectedHostConfigs,
  }))
}

describe('HarnessCard API keys UX, real brand icons, copy, and auto-detected host configs', () => {
  it('extracts matching credential vars and custom endpoints per harness', () => {
    const openaiEp: EndpointRow = {
      name: 'near-cloud', kind: 'openai-compatible', url: 'https://cloud-api.near.ai/v1',
      models: ['deepseek-v3'], hasKey: true, opens: null, blocked: null,
    }
    const anthEp: EndpointRow = {
      name: 'claude-gw', kind: 'anthropic-compatible', url: 'https://gw.example.com',
      models: ['claude-sonnet'], hasKey: true, opens: null, blocked: null,
    }
    const geminiEp: EndpointRow = {
      name: 'gem-gw', kind: 'gemini-compatible', url: 'https://gem.example.com',
      models: ['gemini-2.5'], hasKey: true, opens: null, blocked: null,
    }
    const extras = {
      endpoints: [openaiEp, anthEp, geminiEp],
      variables: [
        'NEARAI_API_KEY', 'LOG_LEVEL', 'HF_TOKEN',
        'CLAUDE_CODE_USE_BEDROCK', 'CLAUDE_CODE_USE_VERTEX', 'AWS_BEARER_TOKEN_BEDROCK', 'CURSOR_API_KEY',
      ],
      claudeCode: 'claude-gw',
    }
    assert.deepEqual(extraCredentialVars(OPENCODE, extras), ['NEARAI_API_KEY', 'HF_TOKEN', 'CURSOR_API_KEY'])
    assert.deepEqual(extraEndpoints(OPENCODE, extras), [openaiEp, anthEp, geminiEp])
    assert.deepEqual(extraCredentialVars(CODEX, extras), ['AWS_BEARER_TOKEN_BEDROCK'])
    assert.deepEqual(extraEndpoints(CODEX, extras), [openaiEp])
    assert.deepEqual(extraCredentialVars(KIMI, extras), [])
    assert.deepEqual(extraEndpoints(KIMI, extras), [openaiEp, anthEp])
    assert.deepEqual(
      extraCredentialVars(CLAUDE, extras),
      ['CLAUDE_CODE_USE_BEDROCK', 'CLAUDE_CODE_USE_VERTEX', 'AWS_BEARER_TOKEN_BEDROCK'],
    )
    assert.deepEqual(extraEndpoints(CLAUDE, extras), [anthEp])
    assert.deepEqual(extraCredentialVars(CURSOR, extras), ['CURSOR_API_KEY'])
    assert.deepEqual(extraEndpoints(CURSOR, extras), [])
  })

  it('renders imported CURSOR_API_KEY on Cursor card even when signsIn is true, with working Copy and Forget', async () => {
    const view: HarnessesView = {
      harnesses: [CURSOR],
      providers: NO_KEYS,
      endpoints: [],
      claudeCode: null,
      variables: ['CURSOR_API_KEY'],
    }
    const [row] = toolRows(view.harnesses, [], view)
    assert.equal(toolTone(row, NO_KEYS, ACCOUNTS, view), 'ok')
    assert.deepEqual(toolStatusBadge(CURSOR, NO_KEYS, ACCOUNTS, view), { label: 'API key set', variant: 'success' })
    assert.equal(toolSubtitle(row, NO_KEYS, ACCOUNTS, view), 'CURSOR_API_KEY')

    const setVarCalls: Array<[string, string, string | null]> = []
    const copied: Array<[string, ProviderSecretTarget]> = []
    api.setVariable = (id, name, value) => {
      setVarCalls.push([id, name, value])
      return Promise.resolve({ ...view, variables: view.variables.filter(v => v !== name) })
    }
    api.copyProviderSecret = async (id, target) => { copied.push([id, target]) }
    const changes: string[] = []
    renderCard(view, makeWork(changes))

    await userClick(screen.getByRole('button', { name: 'Cursor' }))
    const keysRow = screen.getByRole('heading', { name: 'API keys' }).closest('[data-slot="settings-row"]') as HTMLElement
    assert.ok(keysRow)
    assert.ok(keysRow.querySelector('[data-provider-icon="cursor"]'))
    assert.ok(within(keysRow).getByText('CURSOR_API_KEY'))

    await userClick(within(keysRow).getByRole('button', { name: 'Copy API key of Cursor' }))
    await waitFor(() => assert.deepEqual(copied, [['p1', { kind: 'variable', name: 'CURSOR_API_KEY' }]]))

    await userClick(within(keysRow).getByRole('button', { name: 'Forget' }))
    await waitFor(() => assert.deepEqual(setVarCalls, [['p1', 'CURSOR_API_KEY', null]]))
    assert.deepEqual(changes, ['var:CURSOR_API_KEY'])
  })

  it('shows NEARAI_API_KEY with NEAR AI brand icon, Copy, Forget, and ZERO orphaned Anthropic bar', async () => {
    const view: HarnessesView = {
      harnesses: [OPENCODE],
      providers: NO_KEYS,
      endpoints: [],
      claudeCode: null,
      variables: ['NEARAI_API_KEY', 'LOG_LEVEL'],
    }
    const setVarCalls: Array<[string, string, string | null]> = []
    const copied: Array<[string, ProviderSecretTarget]> = []
    api.setVariable = (id, name, value) => {
      setVarCalls.push([id, name, value])
      return Promise.resolve({ ...view, variables: view.variables.filter(v => v !== name) })
    }
    api.copyProviderSecret = async (id, target) => { copied.push([id, target]) }
    const changes: string[] = []
    renderCard(view, makeWork(changes))

    assert.ok(screen.getByText('API key set'))
    assert.ok(screen.getByText('NEARAI_API_KEY'))

    await userClick(screen.getByRole('button', { name: 'OpenCode' }))

    const keysRow = screen.getByRole('heading', { name: 'API keys' }).closest('[data-slot="settings-row"]') as HTMLElement
    assert.ok(keysRow)
    assert.ok(within(keysRow).getByText('1 key'))
    assert.ok(keysRow.querySelector('[data-provider-icon="nearai"]'))
    assert.ok(within(keysRow).getByText('NEAR AI'))
    assert.ok(within(keysRow).getByText('NEARAI_API_KEY'))
    assert.equal(within(keysRow).queryByText('LOG_LEVEL'), null)
    assert.equal(within(keysRow).queryByText('Anthropic'), null, 'no orphaned Anthropic picker below saved keys')
    assert.equal(keysRow.querySelectorAll('input[type="password"]').length, 0)
    assert.equal(screen.queryByText('Local config'), null, 'clunky Local config row removed')

    await userClick(within(keysRow).getByRole('button', { name: 'Copy API key of NEAR AI' }))
    await waitFor(() => assert.deepEqual(copied, [['p1', { kind: 'variable', name: 'NEARAI_API_KEY' }]]))

    await userClick(within(keysRow).getByRole('button', { name: 'Forget' }))
    await waitFor(() => assert.deepEqual(setVarCalls, [['p1', 'NEARAI_API_KEY', null]]))
    assert.deepEqual(changes, ['var:NEARAI_API_KEY'])
  })

  it('opens on-demand + Add key composer with real provider icons and supports saving a custom variable', async () => {
    const allBuiltinsConfigured = NO_KEYS.map(p => ({ ...p, hasKey: true }))
    const view: HarnessesView = {
      harnesses: [OPENCODE],
      providers: allBuiltinsConfigured,
      endpoints: [],
      claudeCode: null,
      variables: [],
    }
    const setVarCalls: Array<[string, string, string | null]> = []
    api.setVariable = (id, name, value) => {
      setVarCalls.push([id, name, value])
      return Promise.resolve({ ...view, variables: value ? [...view.variables, name] : view.variables })
    }
    const changes: string[] = []
    renderCard(view, makeWork(changes))

    await userClick(screen.getByRole('button', { name: 'OpenCode' }))
    const keysRow = screen.getByRole('heading', { name: 'API keys' }).closest('[data-slot="settings-row"]') as HTMLElement
    // Every built-in configured provider displays its real ProviderIcon.
    for (const id of ['anthropic', 'openai', 'google', 'xai', 'moonshot', 'openrouter', 'github']) {
      assert.ok(keysRow.querySelector(`[data-provider-icon="${id}"]`), `missing ProviderIcon for ${id}`)
    }
    assert.equal(keysRow.querySelectorAll('input[type="password"]').length, 0)

    // Clicking Add key opens the custom-variable composer when all built-in providers are already set.
    await userClick(within(keysRow).getByRole('button', { name: 'Add key' }))
    const varInput = within(keysRow).getByLabelText('Variable name') as HTMLInputElement
    const keyInput = within(keysRow).getByLabelText('API key') as HTMLInputElement
    fireEvent.change(varInput, { target: { value: 'deepseek_api_key' } })
    fireEvent.change(keyInput, { target: { value: 'sk-deepseek-123' } })
    await userClick(within(keysRow).getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.deepEqual(setVarCalls, [['p1', 'DEEPSEEK_API_KEY', 'sk-deepseek-123']]))
    assert.equal(keysRow.querySelectorAll('input[type="password"]').length, 0, 'composer closes after save')
  })

  it('shows custom endpoints with brand icon and Copy, plus 1-click inline Add for auto-detected host configs', async () => {
    const ep: EndpointRow = {
      name: 'near-cloud', kind: 'openai-compatible', url: 'https://cloud-api.near.ai/v1',
      models: ['deepseek-v3', 'qwen-72b'], hasKey: true, opens: null, blocked: null,
    }
    const view: HarnessesView = {
      harnesses: [OPENCODE],
      providers: NO_KEYS,
      endpoints: [ep],
      claudeCode: null,
      variables: ['NEARAI_API_KEY'],
    }
    const detected: DiscoveredHostConfig[] = [
      {
        id: 'opencode-cred:deepseek', source: 'OpenCode (opencode.db)', harness: 'opencode',
        label: 'DeepSeek', destination: 'secret-variable', kind: null,
        baseUrl: 'https://api.deepseek.com/v1', models: [], hasApiKey: true, hints: ['DEEPSEEK_API_KEY'],
      },
    ]
    const copied: Array<[string, ProviderSecretTarget]> = []
    const imported: Array<[string, string[]]> = []
    api.copyProviderSecret = async (id, target) => { copied.push([id, target]) }
    api.importHostProviderConfigs = async (id, selectedIds) => {
      imported.push([id, selectedIds])
      return { view: { ...view, variables: [...view.variables, 'DEEPSEEK_API_KEY'] }, imported: 1, skipped: 0 }
    }
    renderCard(view, makeWork([]), detected)

    await userClick(screen.getByRole('button', { name: 'OpenCode' }))

    const keysRow = screen.getByRole('heading', { name: 'API keys' }).closest('[data-slot="settings-row"]') as HTMLElement
    assert.ok(keysRow)
    assert.ok(within(keysRow).getByText('2 keys'))
    assert.ok(within(keysRow).getByText('NEARAI_API_KEY'))
    assert.ok(within(keysRow).getByText('near-cloud'))
    assert.ok(within(keysRow).getByText('2 models'))
    assert.ok(within(keysRow).getByText('Found on this computer:'))
    assert.ok(within(keysRow).getByText('DeepSeek'))
    assert.ok(keysRow.querySelector('[data-provider-icon="deepseek"]'))

    await userClick(within(keysRow).getByRole('button', { name: 'Copy API key of near-cloud' }))
    await waitFor(() => assert.deepEqual(copied, [['p1', { kind: 'endpoint', name: 'near-cloud' }]]))

    await userClick(within(keysRow).getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.deepEqual(imported, [['p1', ['opencode-cred:deepseek']]]))
  })
})
