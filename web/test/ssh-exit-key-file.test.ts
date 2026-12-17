/* An SSH exit key loaded from a file stays in Rust: the page holds only its
   token and file name, the token is used once, and an expired pick asks for
   the file again (ADR 0034, F-07). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { api, CoreError, type ExitInput, type ExitView, type ProfileDetail } from '../src/shared/api.ts'
import {
  applyProbedHostKey, buildSshExitInput, emptySshExitForm, trustProbedHostKey, updateSshPrivateKey, withSshKeyFile,
} from '../src/shared/ssh-exit-form.ts'

const EP_A = '203.0.113.10:22'
const SAMPLE_KEY = '-----BEGIN OPENSSH PRIVATE KEY-----\nabc123\n-----END OPENSSH PRIVATE KEY-----'
const PROBED_A = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostAKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostAFingerprint01',
}

function sampleProfile(exitView: ExitView = { kind: 'none', hasPassword: false }): ProfileDetail {
  return {
    id: 'work', name: 'Work', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 },
    stale: false, outdated: false, exitChanged: false, components: [], browserCap: 'ready', projects: 0,
    encrypted: false, hostBuildMode: 'off', personaEnabled: false, agentsEnabled: true,
  } as unknown as ProfileDetail
}

const savedApi = {
  listProxies: api.listProxies, onProxyCheck: api.onProxyCheck, listServers: api.listServers,
  probeSshExitHostKey: api.probeSshExitHostKey, pickSshExitKeyFile: api.pickSshExitKeyFile, setExit: api.setExit,
}
afterEach(() => { Object.assign(api, savedApi) })

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByRole('option', { name: optionName })
  await userPress(item)
}

async function fillAndTrust() {
  renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
  await pickOption('Exit', 'SSH Proxy')
  fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
  fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ubuntu' } })
  await userClick(screen.getByRole('button', { name: 'Load from file' }))
  await userClick(screen.getByRole('button', { name: 'Verify host key' }))
  await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
}

describe('an SSH key loaded from a file', () => {
  it('keeps a key loaded from a file in Rust: the page holds only its token and name', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.listServers = async () => []
    api.probeSshExitHostKey = async () => PROBED_A
    api.pickSshExitKeyFile = async () => ({ token: 'tok-picked-1', label: 'id_ed25519' })
    const sent: ExitInput[] = []
    api.setExit = async (_id, exit) => {
      sent.push(exit)
      return sampleProfile()
    }

    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ubuntu' } })
    await userClick(screen.getByRole('button', { name: 'Load from file' }))
    const keyField = screen.getByLabelText('Private key') as HTMLTextAreaElement
    await waitFor(() => assert.equal(keyField.placeholder, 'Key loaded from id_ed25519 (paste to replace)'))
    assert.equal(keyField.value, '', 'no key material in the page')

    await userClick(screen.getByRole('button', { name: 'Verify host key' }))
    await userClick(await screen.findByRole('button', { name: 'Trust this host key' }))
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.equal(sent.length, 1))
    assert.equal(sent[0].privateKeyToken, 'tok-picked-1')
    assert.equal(sent[0].privateKey, undefined)

    const pasted = buildSshExitInput(trustProbedHostKey(applyProbedHostKey(updateSshPrivateKey(withSshKeyFile(
      { ...emptySshExitForm(), host: '203.0.113.10', user: 'ubuntu' }, { token: 'tok', label: 'k' }), SAMPLE_KEY),
    PROBED_A, EP_A).form))
    assert.equal(pasted?.privateKey, SAMPLE_KEY, 'pasting a key replaces the picked one')
    assert.equal(pasted?.privateKeyToken, undefined)
  })

  it('asks for the file again when the pick expired before the save', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.listServers = async () => []
    api.probeSshExitHostKey = async () => PROBED_A
    api.pickSshExitKeyFile = async () => ({ token: 'tok-old', label: 'id_ed25519' })
    api.setExit = async () => {
      throw new CoreError({ kind: 'invalid', code: 'sshExit', params: { why: 'keyFileExpired' } })
    }
    await fillAndTrust()
    const keyField = screen.getByLabelText('Private key') as HTMLTextAreaElement
    assert.equal(keyField.placeholder, 'Key loaded from id_ed25519 (paste to replace)')
    await userClick(screen.getByRole('button', { name: 'Save' }))
    assert.ok(await screen.findByText('The key file you picked is no longer kept. Load it from the file again.'))
    await waitFor(() => assert.equal(keyField.placeholder, '-----BEGIN OPENSSH PRIVATE KEY-----'))
  })
})
