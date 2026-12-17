/* A server's state in plain words and its one next step (`server-status`):
   a VPS without virtualization runs profiles in Direct VPS mode, never a dead
   end; what the install fixes itself (lingering) is not a blocker; technical
   names stay out of the main line. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import type { ServerHealth, ServerView } from '../src/shared/api.ts'
import { serverMode, serverStateWord, serverStatus } from '../src/features/settings/components/server-status.ts'
import { serverProblemInfo } from '../src/features/settings/components/server-problems.ts'

const FACTS: NonNullable<ServerHealth['facts']> = {
  os: 'Linux', machine: 'x86_64', kernel: '6.12.48', supportsCpuIdentity: false, kvm: 'usable', freeGib: 120,
  systemdUser: true, gocryptfs: false, swap: false, part: '0.3.8',
}

function server(overrides: Partial<ServerView> & { problems?: ServerView['health']['problems'], facts?: Partial<typeof FACTS> } = {}): ServerView {
  const { problems = [], facts = {}, ...rest } = overrides
  return {
    id: 's1', name: 'box', host: '203.0.113.5', port: 22, user: 'deploy', isRoot: false, profiles: [],
    ownKey: null, publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
    health: { state: 'checked', hop: null, reason: null, facts: { ...FACTS, ...facts }, problems },
    usable: true, installable: true, supportsMicroVm: true, supportsDirectHost: true, directProblems: [],
    ...rest,
  }
}

const JARGON = /KVM|kvm|lingering|\/dev\//

describe('a server’s state in plain words', () => {
  it('says a ready virtualization server is ready, with no next step', () => {
    const s = serverStatus(server())
    assert.equal(s.state, 'ready')
    assert.equal(s.mode, 'vm')
    assert.equal(s.next, null)
    assert.equal(serverStateWord(server()), 'Ready')
  })

  it('runs profiles in Direct VPS mode on a VPS without virtualization, never a dead end', () => {
    // A fresh VPS: no /dev/kvm and lingering still off (the install turns it on).
    const fresh = server({
      problems: ['noKvm', 'noLinger'], facts: { kvm: 'missing', part: null },
      supportsMicroVm: false, supportsDirectHost: false, directProblems: ['noLinger'], usable: false,
    })
    assert.equal(serverMode(fresh), 'direct')
    const s = serverStatus(fresh)
    assert.equal(s.state, 'install')
    assert.equal(s.next, 'install', 'the install is offered right where it is said')
    assert.match(s.detail ?? '', /Direct VPS mode/)
    assert.doesNotMatch(s.title, /cannot/)
    assert.equal(serverProblemInfo('noKvm', 'deploy', 'direct').note, true, 'only a note, not a blocker')

    const ready = server({
      problems: ['noKvm'], facts: { kvm: 'missing' }, supportsMicroVm: false, supportsDirectHost: true,
    })
    assert.equal(serverStatus(ready).title, 'Ready in Direct VPS mode')
    assert.equal(serverStateWord(ready), 'Ready · Direct VPS')
  })

  it('asks to install the part where it is missing, and to add the key where it is refused', () => {
    assert.equal(serverStatus(server({ facts: { part: null } })).next, 'install')
    const refused = server({
      health: { state: 'unreachable', hop: 'server', refusal: 'keyRefused', reason: null, facts: null, problems: [] },
    })
    assert.equal(serverStatus(refused).next, 'addKey')
    assert.equal(serverStateWord(refused), 'Unreachable')
  })

  it('names a server nothing can run on, and sends the fixes under «More»', () => {
    const arm = server({
      problems: ['notLinux'], supportsMicroVm: false, supportsDirectHost: false, directProblems: ['notLinux'],
      usable: false,
    })
    const s = serverStatus(arm)
    assert.equal(s.state, 'blocked')
    assert.equal(s.next, null)
  })

  it('keeps technical names out of the main line', () => {
    for (const s of [
      server(),
      server({ facts: { part: null } }),
      server({ problems: ['noKvm', 'noLinger'], facts: { kvm: 'missing', part: null }, supportsMicroVm: false,
        supportsDirectHost: false, directProblems: ['noLinger'], usable: false }),
    ]) {
      const status = serverStatus(s)
      assert.doesNotMatch(`${status.title} ${status.detail ?? ''}`, JARGON)
    }
  })
})
