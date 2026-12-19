/* Redesigned «Providers» UI (`ProvidersSection`, `HarnessCard`,
   `ProviderKeysPanel`, `toolStatusBadge`, `toolSubtitle`):
   - Multi-provider harnesses (OpenCode) render ONLY configured keys in a clean
     bordered list with ZERO always-visible input bar below them; clicking
     «+ Add key» opens an on-demand composer with real provider brand icons
     plus a «Custom variable» option.
   - Single-provider harnesses (Claude Code, Codex) show a clean saved state
     with real brand icon, secure Copy, in-place «Change» / «Forget», or one
     inline input when unset.
   - Local host configs are discovered silently in the background, filtered
     against already-imported items, and offered inline with 1-click «Add»
     (zero clunky «Local config» row or modal). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import {
  api, type HarnessAccount, type HarnessRow, type HarnessesView, type ProfileDetail, type ProviderRow,
  type ProviderSecretTarget,
} from '../src/shared/api.ts'
import type { AccountsCheck } from '../src/features/profile/account-words.ts'
import { ProvidersSection } from '../src/features/profile/ProvidersSection.tsx'
import { toolRows, toolStatusBadge, toolSubtitle, toolTone } from '../src/features/profile/tool-rows.ts'

const readyAccounts = (accounts: HarnessAccount[], unreadable: string[] = []): AccountsCheck => ({
  status: 'ready', accounts, unreadable,
})

const ALL_PROVIDERS: ProviderRow[] = [
  { id: 'anthropic', title: 'Anthropic', hasKey: true },
  { id: 'openai', title: 'OpenAI', hasKey: false },
  { id: 'google', title: 'Google Gemini', hasKey: false },
  { id: 'xai', title: 'xAI', hasKey: false },
  { id: 'moonshot', title: 'Moonshot (Kimi)', hasKey: false },
  { id: 'openrouter', title: 'OpenRouter', hasKey: false },
  { id: 'github', title: 'GitHub Copilot', hasKey: false },
]

const CLAUDE: HarnessRow = {
  id: 'claude-code', title: 'Claude Code', version: '2.1.337', installed: '2.1.337', outdated: false,
  providers: ['anthropic'], signsIn: false, login: 'claude auth login', tellsSignIn: true, updateFailed: null,
}

const CODEX: HarnessRow = {
  id: 'codex', title: 'Codex CLI', version: '0.174.0', installed: '0.174.0', outdated: false,
  providers: ['openai'], signsIn: true, login: 'codex login', tellsSignIn: true, updateFailed: null,
}

const OPENCODE: HarnessRow = {
  id: 'opencode', title: 'OpenCode', version: '2.2.5', installed: '2.2.5', outdated: false,
  providers: ALL_PROVIDERS.map(p => p.id), signsIn: false, login: 'opencode auth login', tellsSignIn: true,
  updateFailed: null,
}

const GEMINI_UNINSTALLED: HarnessRow = {
  id: 'kimi', title: 'Kimi Code', version: '2.9.1', installed: null, outdated: false,
  providers: ['moonshot'], signsIn: false, login: 'kimi login', tellsSignIn: true, updateFailed: null,
}

const noop = () => {}

const originals = {
  harnesses: api.harnesses,
  harnessAccounts: api.harnessAccounts,
  setProviderKey: api.setProviderKey,
  copyProviderSecret: api.copyProviderSecret,
  setEndpointKey: api.setEndpointKey,
  changeHarness: api.changeHarness,
  exitReach: api.exitReach,
  onHarnesses: api.onHarnesses,
  discoverHostProviderConfigs: api.discoverHostProviderConfigs,
  importHostProviderConfigs: api.importHostProviderConfigs,
}

afterEach(() => {
  api.harnesses = originals.harnesses
  api.harnessAccounts = originals.harnessAccounts
  api.setProviderKey = originals.setProviderKey
  api.copyProviderSecret = originals.copyProviderSecret
  api.setEndpointKey = originals.setEndpointKey
  api.changeHarness = originals.changeHarness
  api.exitReach = originals.exitReach
  api.onHarnesses = originals.onHarnesses
  api.discoverHostProviderConfigs = originals.discoverHostProviderConfigs
  api.importHostProviderConfigs = originals.importHostProviderConfigs
})

function stubView(initial: HarnessesView, accounts: HarnessAccount[] = [], unreadable: string[] = []) {
  let current: HarnessesView = {
    ...initial,
    harnesses: initial.harnesses.map(item => ({ ...item })),
    providers: initial.providers.map(item => ({ ...item })),
  }
  const savedKeys: Array<[string, string | null]> = []
  const harnessActions: Array<[string, string]> = []
  api.harnesses = () => Promise.resolve(current)
  api.harnessAccounts = () => Promise.resolve({ stopped: false, accounts, unreadable })
  api.exitReach = () => Promise.resolve({ state: 'none' })
  api.onHarnesses = () => noop
  api.discoverHostProviderConfigs = () => Promise.resolve([])
  api.setProviderKey = (_id, provider, key) => {
    savedKeys.push([provider, key])
    current = {
      ...current,
      providers: current.providers.map(p => (p.id === provider ? { ...p, hasKey: key !== null } : p)),
    }
    return Promise.resolve(current)
  }
  api.changeHarness = (_id, harness, action) => {
    harnessActions.push([harness, action])
    current = {
      ...current,
      harnesses: current.harnesses.map(item => {
        if (item.id !== harness) return item
        if (action === 'remove') return { ...item, installed: null, outdated: false }
        if (action === 'install') return { ...item, installed: item.version, outdated: false }
        if (action === 'key') return { ...item, signsIn: false }
        return { ...item, signsIn: true }
      }),
    }
    return Promise.resolve(current)
  }
  return { savedKeys, harnessActions }
}

async function sampleProfile(): Promise<ProfileDetail> {
  const base = await api.getProfile('personal')
  return {
    ...base,
    privacy: {
      ...base.privacy,
      presets: [
        { id: 'claude-code', title: 'Claude Code', on: true },
        { id: 'codex', title: 'Codex CLI', on: false },
        { id: 'opencode', title: 'OpenCode', on: true },
      ],
    },
  }
}

describe('ProvidersSection redesign', () => {
  it('computes crisp status badges and concise subtitles for every harness state', () => {
    const accounts = readyAccounts([{ id: 'codex', who: 'chris@example.com', plan: 'Plus' }])
    const [claudeRow, codexRow, openCodeRow, kimiRow] = toolRows(
      [CLAUDE, CODEX, OPENCODE, GEMINI_UNINSTALLED],
      [],
    )

    assert.deepEqual(toolStatusBadge(CLAUDE, ALL_PROVIDERS, accounts), { label: 'API key set', variant: 'success' })
    assert.equal(toolSubtitle(claudeRow, ALL_PROVIDERS, accounts), 'Anthropic')
    assert.equal(toolTone(claudeRow, ALL_PROVIDERS, accounts), 'ok')

    assert.deepEqual(toolStatusBadge(CODEX, ALL_PROVIDERS, accounts), { label: 'Signed in', variant: 'success' })
    assert.equal(toolSubtitle(codexRow, ALL_PROVIDERS, accounts), 'chris@example.com · Plus')
    assert.equal(toolTone(codexRow, ALL_PROVIDERS, accounts), 'ok')
    assert.equal(toolSubtitle(codexRow, ALL_PROVIDERS, readyAccounts([{ id: 'codex', who: null, plan: null }])), null)

    const twoKeys = ALL_PROVIDERS.map(p => (p.id === 'openai' ? { ...p, hasKey: true } : p))
    assert.deepEqual(toolStatusBadge(OPENCODE, twoKeys, accounts), { label: '2 keys', variant: 'success' })
    assert.equal(toolSubtitle(openCodeRow, twoKeys, accounts), 'Anthropic · OpenAI')

    const noKeys = ALL_PROVIDERS.map(p => ({ ...p, hasKey: false }))
    assert.deepEqual(toolStatusBadge(CLAUDE, noKeys, accounts), { label: 'No key', variant: 'warning' })
    assert.equal(toolSubtitle(claudeRow, noKeys, accounts), null)

    assert.deepEqual(toolStatusBadge(GEMINI_UNINSTALLED, ALL_PROVIDERS, accounts), { label: 'Not installed', variant: 'quiet' })
    assert.equal(toolSubtitle(kimiRow, ALL_PROVIDERS, accounts), 'Installs 2.9.1')

    const [outdatedClaude] = toolRows([{ ...CLAUDE, outdated: true, installed: '2.1.0' }], [])
    assert.deepEqual(toolStatusBadge(outdatedClaude.harness, ALL_PROVIDERS, accounts), { label: 'Update available', variant: 'warning' })
    assert.equal(toolSubtitle(outdatedClaude, ALL_PROVIDERS, accounts), '2.1.337 available')

    assert.deepEqual(toolStatusBadge(CODEX, ALL_PROVIDERS, readyAccounts([])), { label: 'Needs a sign-in', variant: 'warning' })
    assert.equal(toolTone(codexRow, ALL_PROVIDERS, readyAccounts([])), 'attention')

    assert.deepEqual(toolStatusBadge(CODEX, ALL_PROVIDERS, readyAccounts([], ['codex'])), { label: 'Could not check', variant: 'warning' })
    assert.equal(toolTone(codexRow, ALL_PROVIDERS, readyAccounts([], ['codex'])), 'attention')
    assert.equal(toolSubtitle(codexRow, ALL_PROVIDERS, readyAccounts([], ['codex'])), 'Could not check sign-in')

    assert.deepEqual(toolStatusBadge(CODEX, ALL_PROVIDERS, { status: 'stopped' }), { label: 'Installed', variant: 'quiet' })
    assert.deepEqual(toolStatusBadge(CODEX, ALL_PROVIDERS, { status: 'loading' }), { label: 'Installed', variant: 'quiet' })

    const [updateFailed] = toolRows([{ ...CLAUDE, updateFailed: { kind: 'offline', code: 'noExit', params: {} } }], [])
    assert.equal(toolTone(updateFailed, ALL_PROVIDERS, accounts), 'attention')
  })

  it('keeps OpenCode configured keys clean with zero lingering input bar and opens on-demand Add key composer', async () => {
    const { savedKeys } = stubView({
      harnesses: [OPENCODE],
      providers: ALL_PROVIDERS,
      endpoints: [],
      claudeCode: null,
      variables: [],
    })
    const profile = await sampleProfile()
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'OpenCode' })))
    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    await userClick(within(section).getByRole('button', { name: 'OpenCode' }))

    // ZERO lingering password fields below saved keys until the user clicks "+ Add key".
    assert.equal(section.querySelectorAll('input[type="password"]').length, 0)
    assert.ok(within(section).getByText('1 of 7 configured'))
    assert.ok(within(section).getByRole('button', { name: 'Forget' }))
    assert.ok(section.querySelector('[data-provider-icon="anthropic"]'))

    // Clicking "+ Add key" opens the compact composer for the first unconfigured provider (OpenAI).
    await userClick(within(section).getByRole('button', { name: 'Add key' }))
    assert.equal(section.querySelectorAll('input[type="password"]').length, 1)
    assert.ok(within(section).getByRole('group', { name: 'Add API key' }))
    assert.ok(section.querySelector('[data-provider-icon="openai"]'))

    const input = within(section).getByLabelText('API key of OpenAI') as HTMLInputElement
    fireEvent.change(input, { target: { value: 'sk-openai-test' } })
    await userClick(within(section).getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.ok(within(section).queryByText('2 of 7 configured')))
    assert.deepEqual(savedKeys, [['openai', 'sk-openai-test']])
    assert.equal(section.querySelectorAll('input[type="password"]').length, 0, 'composer closes after save')
    assert.equal(within(section).getAllByRole('button', { name: 'Forget' }).length, 2)

    // Reopening "+ Add key" automatically advances to Google Gemini.
    await userClick(within(section).getByRole('button', { name: 'Add key' }))
    assert.ok(within(section).getByLabelText('API key of Google Gemini'))
  })

  it('keeps Add key available for custom variables when all built-in providers are configured', async () => {
    const allConfigured = ALL_PROVIDERS.map(p => ({ ...p, hasKey: true }))
    stubView({
      harnesses: [OPENCODE],
      providers: allConfigured,
      endpoints: [],
      claudeCode: null,
      variables: [],
    })
    const profile = await sampleProfile()
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'OpenCode' })))
    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    await userClick(within(section).getByRole('button', { name: 'OpenCode' }))

    assert.ok(within(section).getByText('7 of 7 configured'))
    assert.equal(section.querySelectorAll('input[type="password"]').length, 0)
    assert.equal(within(section).queryByRole('button', { name: 'Save' }), null)
    assert.equal(within(section).getAllByRole('button', { name: 'Forget' }).length, 7)

    // Forgetting one key makes that provider the default again when opening Add key.
    await userClick(within(section).getAllByRole('button', { name: 'Forget' })[0])
    await waitFor(() => assert.ok(within(section).queryByText('6 of 7 configured')))
    await userClick(within(section).getByRole('button', { name: 'Add key' }))
    assert.equal(section.querySelectorAll('input[type="password"]').length, 1)
    assert.ok(within(section).getByLabelText('API key of Anthropic'))
  })

  it('renders single-provider harnesses with real brand icon, Copy, in-place Change, and unified compact footer', async () => {
    const { savedKeys, harnessActions } = stubView(
      {
        harnesses: [CLAUDE, CODEX],
        providers: ALL_PROVIDERS,
        endpoints: [],
        claudeCode: null,
        variables: [],
      },
      [{ id: 'codex', who: 'chris@example.com', plan: 'Plus' }],
    )
    const copied: Array<[string, ProviderSecretTarget]> = []
    api.copyProviderSecret = async (id, target) => { copied.push([id, target]) }
    const profile = { ...(await sampleProfile()), state: 'running' as const }
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'Claude Code' })))
    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    // Header shows installed count badge and signed-in identity on Codex row.
    assert.ok(within(section).getByText('2 installed'))
    await waitFor(() => assert.ok(within(section).queryByText('chris@example.com · Plus')))

    await userClick(within(section).getByRole('button', { name: 'Claude Code' }))
    assert.ok(section.querySelector('[data-provider-icon="anthropic"]'))
    assert.ok(within(section).getByRole('button', { name: 'Copy API key of Anthropic' }))
    assert.ok(within(section).getByRole('button', { name: 'Change' }))
    assert.ok(within(section).getByRole('button', { name: 'Forget' }))
    assert.ok(within(section).getByRole('switch', { name: 'Turn off telemetry of Claude Code' }))
    assert.ok(within(section).getByRole('button', { name: 'Remove' }))

    await userClick(within(section).getByRole('button', { name: 'Copy API key of Anthropic' }))
    await waitFor(() => assert.deepEqual(copied, [[profile.id, { kind: 'provider', provider: 'anthropic' }]]))

    // Clicking Change opens the inline input + Cancel, and saving updates the key cleanly.
    await userClick(within(section).getByRole('button', { name: 'Change' }))
    const keyInput = within(section).getByLabelText('API key of Anthropic') as HTMLInputElement
    fireEvent.change(keyInput, { target: { value: 'sk-ant-new' } })
    await userClick(within(section).getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.ok(within(section).queryByRole('button', { name: 'Change' })))
    assert.deepEqual(savedKeys, [['anthropic', 'sk-ant-new']])

    // Remove in the compact footer calls api.changeHarness('remove').
    await userClick(within(section).getByRole('button', { name: 'Remove' }))
    await waitFor(() => assert.deepEqual(harnessActions, [['claude-code', 'remove']]))
  })

  it('resets SingleProviderKey editing state when its shared key is forgotten elsewhere', async () => {
    stubView({
      harnesses: [CLAUDE, OPENCODE],
      providers: ALL_PROVIDERS,
      endpoints: [],
      claudeCode: null,
      variables: [],
    })
    const profile = await sampleProfile()
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'Claude Code' })))
    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    await userClick(within(section).getByRole('button', { name: 'Claude Code' }))
    await userClick(within(section).getByRole('button', { name: 'OpenCode' }))

    // Enter Change mode on Claude Code, then forget the shared Anthropic key from OpenCode.
    const claudeKeysRow = within(section).getByRole('heading', { name: 'Anthropic' }).closest('[data-slot="settings-row"]') as HTMLElement
    const openCodeKeysRow = within(section).getByRole('heading', { name: 'API keys' }).closest('[data-slot="settings-row"]') as HTMLElement
    await userClick(within(claudeKeysRow).getByRole('button', { name: 'Change' }))
    assert.ok(within(claudeKeysRow).getByRole('button', { name: 'Cancel' }))
    await userClick(within(openCodeKeysRow).getByRole('button', { name: 'Forget' }))

    await waitFor(() => assert.equal(within(claudeKeysRow).queryByRole('button', { name: 'Cancel' }), null))
  })

  it('preserves EndpointKey draft when save fails and clears it once save succeeds', async () => {
    let failNext = true
    const endpoint = {
      name: 'deep', kind: 'openai-compatible' as const, url: 'https://api.deep.example/v1',
      models: ['chat'], hasKey: false, opens: null, blocked: null,
    }
    const baseView: HarnessesView = {
      harnesses: [CLAUDE],
      providers: ALL_PROVIDERS,
      endpoints: [endpoint],
      claudeCode: null,
      variables: [],
    }
    stubView(baseView)
    api.setEndpointKey = () => {
      if (failNext) {
        failNext = false
        return Promise.reject(new Error('save failed'))
      }
      return Promise.resolve({ ...baseView, endpoints: [{ ...endpoint, hasKey: true }] })
    }
    const profile = await sampleProfile()
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))

    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'deep' })))
    const ownModels = screen.getByRole('heading', { name: 'Own models' }).closest('section')!
    await userClick(within(ownModels).getByRole('button', { name: 'deep' }))

    const input = within(ownModels).getByLabelText('API key of deep') as HTMLInputElement
    fireEvent.change(input, { target: { value: 'sk-deep-secret' } })
    await userClick(within(ownModels).getByRole('button', { name: 'Save' }))

    // Failed save keeps the pasted draft intact.
    await waitFor(() => assert.ok(within(ownModels).queryByText(/save failed/i)))
    assert.equal(input.value, 'sk-deep-secret')

    // Successful retry saves and switches to the masked Forget state.
    await userClick(within(ownModels).getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.ok(within(ownModels).queryByRole('button', { name: 'Forget' })))
  })

  it('silently discovers unimported host configs inline, skips already-imported ones, and removes the Local config row', async () => {
    const noKeys = ALL_PROVIDERS.map(p => ({ ...p, hasKey: false }))
    const openCodeCopy = { ...OPENCODE }
    const [ocRow] = toolRows([openCodeCopy], [], {
      endpoints: [],
      variables: ['NEARAI_API_KEY'],
      claudeCode: null,
    })
    assert.deepEqual(toolStatusBadge(openCodeCopy, noKeys, readyAccounts([])), { label: 'API key set', variant: 'success' })
    assert.equal(toolTone(ocRow, noKeys, readyAccounts([])), 'ok')
    assert.equal(toolSubtitle(ocRow, noKeys, readyAccounts([])), 'NEARAI_API_KEY')

    const initialView: HarnessesView = {
      harnesses: [OPENCODE],
      providers: noKeys,
      endpoints: [],
      claudeCode: null,
      variables: ['NEARAI_API_KEY'],
    }
    stubView(initialView)
    let discoverCalls = 0
    const importedIds: string[][] = []
    api.discoverHostProviderConfigs = () => {
      discoverCalls++
      return Promise.resolve([
        // Already imported via view.variables -> must be filtered out automatically!
        { id: 'opencode-cred:nearai', source: 'OpenCode (opencode.db)', harness: 'opencode', label: 'NEAR AI Cloud', destination: 'secret-variable', kind: null, baseUrl: 'https://cloud-api.near.ai/v1', models: [], hasApiKey: true, hints: ['NEARAI_API_KEY'] },
        // Not yet imported -> offered inline inside OpenCode API keys!
        { id: 'opencode-cred:deepseek', source: 'OpenCode (opencode.db)', harness: 'opencode', label: 'DeepSeek', destination: 'secret-variable', kind: null, baseUrl: 'https://api.deepseek.com/v1', models: [], hasApiKey: true, hints: ['DEEPSEEK_API_KEY'] },
        // Different harness -> must NOT show under OpenCode!
        { id: 'claude:anthropic', source: 'claude', harness: 'claude-code', label: 'Anthropic', destination: 'provider-key', kind: null, baseUrl: null, models: [], hasApiKey: true, hints: ['ANTHROPIC_API_KEY'] },
      ])
    }
    api.importHostProviderConfigs = async (_id, selectedIds) => {
      importedIds.push(selectedIds)
      return {
        view: { ...initialView, variables: [...initialView.variables, 'DEEPSEEK_API_KEY'] },
        imported: 1,
        skipped: 0,
      }
    }
    const profile = await sampleProfile()
    renderUi(h(ProvidersSection, { profile, onChange: noop, onNetwork: noop, onSignIn: noop }))
    await waitFor(() => assert.ok(screen.queryByRole('button', { name: 'OpenCode' })))
    const section = screen.getByRole('heading', { name: 'AI Agents' }).closest('section')!
    assert.ok(within(section).getByText('API key set'))
    assert.equal(within(section).queryByText('No key'), null)
    assert.equal(within(section).queryByRole('button', { name: 'Connect' }), null)
    assert.equal(within(section).queryByRole('button', { name: 'Import from this computer…' }), null)

    await userClick(within(section).getByRole('button', { name: 'OpenCode' }))
    assert.equal(within(section).queryByText('Local config'), null)
    assert.equal(within(section).queryByRole('button', { name: 'Import from this computer…' }), null)

    await waitFor(() => assert.ok(within(section).queryByText('DeepSeek')))
    assert.equal(discoverCalls, 1)
    assert.ok(within(section).getByText('Found on this computer:'))
    assert.equal(within(section).queryByText('NEAR AI Cloud'), null, 'already-imported NEARAI_API_KEY is filtered out')
    assert.equal(within(section).queryByText('Anthropic'), null, 'other harness configs are filtered out')

    // 1-click Add imports DeepSeek, refreshes view, and removes the inline suggestion!
    await userClick(within(section).getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.deepEqual(importedIds, [['opencode-cred:deepseek']]))
    await waitFor(() => assert.ok(within(section).queryByText('DEEPSEEK_API_KEY')))
    assert.equal(within(section).queryByText('Found on this computer:'), null, 'suggestion disappears once imported')
  })
})
