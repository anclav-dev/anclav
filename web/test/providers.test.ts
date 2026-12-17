/* A profile's «Providers»: a row per coding tool, each with its preset, its dot
   and one summary. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import type { EndpointRow, HarnessRow, ProviderRow } from '../src/shared/api.ts'
import { accountLine, signInState } from '../src/features/profile/account-words.ts'
import { blockedHost, endpointSummary, endpointTone } from '../src/features/profile/endpoint-words.ts'
import { installLine, toolAction, toolRows, toolSummary, toolTone } from '../src/features/profile/tool-rows.ts'

const claude: HarnessRow = {
  id: 'claude-code', title: 'Claude Code', version: '2.1.337', installed: '2.1.337', outdated: false,
  providers: ['anthropic'], signsIn: false, login: 'claude auth login', tellsSignIn: true, updateFailed: null,
}
const keys = (hasKey: boolean): ProviderRow[] => [{ id: 'anthropic', title: 'Anthropic', hasKey }]

describe('providers', () => {
  it('lists each harness with its preset', () => {
    const cursor: HarnessRow = { ...claude, id: 'cursor', title: 'Cursor agent', providers: [], signsIn: true }
    const rows = toolRows([claude, cursor], [{ id: 'claude-code', title: 'Claude Code', on: false }])
    assert.deepEqual(rows.map(r => [r.id, r.preset?.on]), [
      ['claude-code', false],
      ['cursor', undefined],
    ])
  })

  it('says it is installed, the version and the access, and asks for attention without a key', () => {
    const [row] = toolRows([claude], [])
    assert.equal(toolSummary(row, keys(true)), 'Installed · 2.1.337 · Anthropic key')
    assert.equal(toolTone(row, keys(true)), 'ok')
    assert.equal(toolSummary(row, keys(false)), 'Installed · 2.1.337 · No key')
    assert.equal(toolTone(row, keys(false)), 'attention')
    const [signed] = toolRows([{ ...claude, signsIn: true }], [])
    assert.equal(toolSummary(signed, keys(false)), 'Installed · 2.1.337 · Signs in to its account')
    const [behind] = toolRows([{ ...claude, installed: '2.1.300', outdated: true }], [])
    assert.equal(toolSummary(behind, keys(true)), 'Installed · 2.1.300, 2.1.337 available · Anthropic key')
    assert.equal(toolTone(behind, keys(true)), 'attention')
    const [absent] = toolRows([{ ...claude, installed: null }], [])
    assert.equal(toolSummary(absent, keys(true)), 'Not installed')
    assert.equal(toolTone(absent, keys(true)), 'off')
  })

  it('offers an install, an update, or again an automatic update that failed, with why', () => {
    assert.equal(toolAction({ ...claude, installed: null }), 'Install')
    assert.equal(toolAction(claude), null, 'up to date')
    const behind = { ...claude, installed: '2.1.300', outdated: true }
    assert.equal(toolAction(behind), 'Update')
    const failed = { ...behind, updateFailed: { kind: 'offline', code: 'noExit', params: {} } as const }
    assert.equal(toolAction(failed), 'Retry')
    const [row] = toolRows([failed], [])
    assert.equal(toolSummary(row, keys(true)), 'Could not update: The machine has no way out to the network.')
    assert.equal(toolTone(row, keys(true)), 'attention')
  })

  it('tells who is signed in only for a tool that signs in and whose sign-in the machine can see', () => {
    const signed = { ...claude, signsIn: true }
    const me = { id: 'claude-code', who: 'chris@example.com', plan: 'Max' }
    assert.deepEqual(signInState(signed, { status: 'ready', accounts: [me], unreadable: [] }), { signedIn: me })
    assert.equal(signInState(signed, { status: 'ready', accounts: [], unreadable: [] }), 'needed')
    assert.equal(signInState(signed, { status: 'ready', accounts: [], unreadable: ['claude-code'] }), 'unreadable')
    assert.equal(signInState(signed, { status: 'failed' }), 'unreadable')
    assert.equal(signInState(signed, { status: 'stopped' }), 'stopped')
    assert.equal(signInState(signed, { status: 'loading' }), 'loading')
    assert.equal(signInState(claude, { status: 'ready', accounts: [me], unreadable: [] }), null, 'it uses a key')
    assert.equal(signInState({ ...signed, tellsSignIn: false }, { status: 'ready', accounts: [], unreadable: [] }), null)
    assert.equal(signInState({ ...signed, installed: null }, { status: 'ready', accounts: [], unreadable: [] }), null)
  })

  it('names the account and its plan, or only that it is signed in', () => {
    assert.equal(accountLine({ id: 'codex', who: 'chris@example.com', plan: 'Plus' }), 'chris@example.com · Plus')
    assert.equal(accountLine({ id: 'copilot', who: 'chris-gh', plan: null }), 'chris-gh')
    assert.equal(accountLine({ id: 'kimi', who: null, plan: null }), 'Signed in')
  })

  it('sums an endpoint up and asks for attention when nothing would reach it', () => {
    const e: EndpointRow = {
      name: 'deep', kind: 'openai-compatible', url: 'https://api.deep.example/v1', models: ['chat'],
      hasKey: true, opens: null, blocked: null,
    }
    assert.equal(endpointSummary(e), 'OpenAI-compatible API · 1 model · key')
    assert.equal(endpointTone(e), 'ok')
    assert.equal(endpointTone({ ...e, hasKey: false }), 'attention')
    assert.equal(endpointTone({ ...e, models: [] }), 'attention')
    const blocked = { ...e, blocked: 'list' }
    assert.equal(endpointSummary(blocked), 'Its host is blocked · OpenAI-compatible API · 1 model · key')
    assert.equal(endpointTone(blocked), 'attention')
    const local: EndpointRow = { ...e, kind: 'local', url: 'http://127.0.0.1:11434/v1', hasKey: false, opens: '127.0.0.1:11434' }
    assert.equal(endpointSummary(local), 'Server on this computer · 1 model · opens 127.0.0.1:11434')
    assert.equal(endpointTone(local), 'ok', 'a local server needs no key')
  })

  it('warns at once about a URL on a refused host', () => {
    assert.equal(blockedHost('https://api.deep.example/v1', ['deep.example']), 'deep.example')
    assert.equal(blockedHost('https://notdeep.example/v1', ['deep.example']), null)
    assert.equal(blockedHost('not a url', ['deep.example']), null)
  })

  it('shows an install as it goes: the bytes against the size, then the steps', () => {
    assert.deepEqual(installLine({ package: 'kimi', step: 'downloading', done: 50_000_000, total: 200_000_000 }),
      { value: 0.25, text: 'Downloading · 50 MB of 200 MB' })
    assert.deepEqual(installLine({ package: 'kimi', step: 'downloading', done: 3_000_000, total: null }),
      { value: null, text: 'Downloading · 3 MB' })
    assert.equal(installLine({ package: 'kimi', step: 'verifying' }).value, null)
    assert.equal(installLine({ package: 'kimi', step: 'linking' }).text, 'Linking its commands')
  })
})
