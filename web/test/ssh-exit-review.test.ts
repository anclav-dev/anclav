/* Regression tests for the SSH Proxy exit review fixes (ADR 0034):
   - a host-key answer that arrives after host/port changed is dropped;
   - host names compare case-insensitively when keeping the saved key;
   - a failed SSH exit on «New profile» removes the profile instead of
     leaving (or starting) an offline machine. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { api, type DrawnDevice, type ExitView, type ProfileSummary } from '../src/shared/api.ts'
import {
  applyProbedHostKey, emptySshExitForm, isSshExitFormDirty, isSshHostKeyVerified, keepsSavedSshKey,
  sshEndpointKey, trustProbedHostKey, updateSshHost, updateSshPrivateKey,
} from '../src/shared/ssh-exit-form.ts'
import { NetworkStepError, submitNewProfile } from '../src/features/profiles/new-profile-submit.ts'

const PROBED_A = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostAKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostAFingerprint01',
}

const SAVED: ExitView = {
  kind: 'ssh',
  hasPassword: false,
  ssh: {
    host: 'vps.example.com', port: 22, user: 'ops', hostKey: PROBED_A.hostKey,
    fingerprint: PROBED_A.fingerprint, names: 'proxy', hasPassphrase: false,
  },
} as ExitView

const savedApi = { createProfile: api.createProfile, setExit: api.setExit, deleteProfile: api.deleteProfile }
afterEach(() => { Object.assign(api, savedApi) })

describe('ssh exit review fixes', () => {
  it('drops a probed host key that arrives after the endpoint changed', () => {
    let f = updateSshPrivateKey({ ...updateSshHost(emptySshExitForm(), 'host-a.example'), user: 'ops' }, 'k')
    const probedFor = sshEndpointKey(f.host, f.port)
    // The person switches to host B while host A's keyscan is still running.
    f = updateSshHost(f, 'host-b.example')
    const res = applyProbedHostKey(f, PROBED_A, probedFor)
    assert.equal(res.form.probed, null, "host A's key must never be offered for host B")
    assert.equal(isSshHostKeyVerified(trustProbedHostKey(res.form)), false)

    const fresh = applyProbedHostKey(f, PROBED_A, sshEndpointKey(f.host, f.port))
    assert.equal(fresh.form.probed?.hostKey, PROBED_A.hostKey)
    assert.equal(isSshHostKeyVerified(trustProbedHostKey(fresh.form)), true)
  })

  it('treats host names case-insensitively for the saved key and dirty state', () => {
    const f = { ...emptySshExitForm(), host: 'VPS.Example.com', port: '22', user: 'ops',
      hostKey: PROBED_A.hostKey, trustedForHost: 'vps.example.com:22' }
    assert.equal(keepsSavedSshKey(f, SAVED), true)
    assert.equal(isSshExitFormDirty(f, SAVED), false)
    assert.equal(sshEndpointKey('VPS.Example.com', 22), 'vps.example.com:22')
  })

  it('removes the new profile and reports on the network field when the SSH exit fails', async () => {
    const deleted: string[] = []
    api.createProfile = () => Promise.resolve({ id: 'p1', exit: 'none', browserCap: 'ready' } as ProfileSummary)
    api.setExit = () => Promise.reject(new Error('the SSH key is not valid'))
    api.deleteProfile = id => { deleted.push(id); return Promise.resolve() }
    await assert.rejects(
      submitNewProfile({
        name: 'n', drawn: { device: {}, view: { cpu: 'x' } } as unknown as DrawnDevice,
        resources: { cores: 1, memoryMib: 512, diskMib: 8192 }, exitChoice: 'ssh', proxyLine: '',
        pickedWg: null, sshExit: { kind: 'ssh', host: 'h.example', port: 22, user: 'u' },
        place: 'local', server: '', folder: '', encrypted: false, installBrowser: false,
        browserOs: 'linux', browserMatchDevice: false, personaEnabled: false, agentsEnabled: false,
        vaultEnabled: false, cpuKey: null,
      }),
      (e: unknown) => e instanceof NetworkStepError && e.message.includes('not valid'),
    )
    assert.deepEqual(deleted, ['p1'])
  })
})
