/* HostBuildSection & ProfileHeader: 3-way host bridge mode selector, Full mode
   confirmation dialog, project script trust states, approve/revoke actions, and
   `Host: Full` header badge. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, type HostBuildMode, type HostBuildStatus, type ProfileDetail } from '../src/shared/api.ts'
import { HostBuildSection } from '../src/features/profile/HostBuildSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { eventTone, eventWords } from '../src/features/profile/event-words.ts'
import {
  projectDotTone,
  shortDigest,
  splitChangedScripts,
} from '../src/features/profile/host-build-words.ts'

const DIGEST_A = '1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef'
const DIGEST_B = 'fedcba0987654321fedcba0987654321fedcba0987654321fedcba0987654321'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  const mode = overrides.hostBuildMode ?? (overrides.hostBuildEnabled ? 'restricted' : 'off')
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: mode !== 'off',
    hostBuildMode: mode,
    exitPin: { mode: 'off' },
    components: [],
    stale: false,
    exitChanged: false,
    outdated: false,
    device: {
      hostname: 'debian-1a2b',
      user: 'dev',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 8192,
      minDiskMib: 8192,
      comfortableDiskMib: 65536,
      maxDiskMib: 131072,
    },
    ...overrides,
  }
}

describe('HostBuildSection helpers', () => {
  it('truncates digests to 8 hex characters and caps changed scripts at 3', () => {
    assert.equal(shortDigest(DIGEST_A), '12345678')
    assert.deepEqual(splitChangedScripts(['a.rs', 'b.rs']), { shown: ['a.rs', 'b.rs'], remaining: 0 })
    assert.deepEqual(splitChangedScripts(['a', 'b', 'c', 'd', 'e']), { shown: ['a', 'b', 'c'], remaining: 2 })
    assert.equal(projectDotTone('none'), 'off')
    assert.equal(projectDotTone('approved'), 'ok')
    assert.equal(projectDotTone('needsApproval'), 'attention')
    assert.equal(projectDotTone('unreadable'), 'broken')
  })
})

describe('HostBuildSection 3-way selector & confirmation', () => {
  it('switches to Restricted immediately and gates Full behind ConfirmDialog', async () => {
    const origSetMode = api.setHostBuildMode
    const calls: Array<[string, HostBuildMode]> = []
    let updated: ProfileDetail | null = null
    api.setHostBuildMode = (id, mode) => {
      calls.push([id, mode])
      return Promise.resolve(sampleProfile({ hostBuildMode: mode }))
    }
    try {
      renderUi(h(HostBuildSection, {
        profile: sampleProfile({ hostBuildMode: 'off' }),
        onChange: p => { updated = p },
      }))
      assert.ok(screen.getByText('Host build bridge'))
      assert.equal(screen.queryByText('host-build cargo test'), null)

      await userClick(screen.getByRole('button', { name: 'Restricted' }))
      await waitFor(() => assert.deepEqual(calls, [['work', 'restricted']]))
      assert.equal((updated as ProfileDetail | null)?.hostBuildMode, 'restricted')

      // Selecting Full opens confirmation dialog and does not call API until confirmed.
      await userClick(screen.getByRole('button', { name: 'Full' }))
      await waitFor(() => assert.ok(screen.getByText('Enable full host access?')))
      assert.ok(screen.getByText(/cargo, swift, xcodebuild, xcrun, codesign, open, npm, and pnpm/))
      assert.ok(screen.getByText(/network, filesystem, and Keychain/))
      assert.equal(calls.length, 1)

      await userClick(screen.getByRole('button', { name: 'Cancel' }))
      await waitFor(() => assert.equal(screen.queryByText('Enable full host access?'), null))
      assert.equal(calls.length, 1)

      await userClick(screen.getByRole('button', { name: 'Full' }))
      await waitFor(() => assert.ok(screen.getByText('Enable full host access?')))
      await userClick(screen.getByRole('button', { name: 'Enable full access' }))
      await waitFor(() => assert.deepEqual(calls, [['work', 'restricted'], ['work', 'full']]))
      assert.equal((updated as ProfileDetail | null)?.hostBuildMode, 'full')
    } finally {
      api.setHostBuildMode = origSetMode
    }
  })

  it('shows transparent command list in Full mode without script approval fetch', async () => {
    const origStatus = api.hostBuildStatus
    let statusCalls = 0
    api.hostBuildStatus = () => {
      statusCalls += 1
      return Promise.resolve({ enabled: true, mode: 'full', projects: [] })
    }
    try {
      renderUi(h(HostBuildSection, {
        profile: sampleProfile({ hostBuildMode: 'full', state: 'running' }),
        onChange: () => {},
      }))
      assert.ok(screen.getByText(/xcodebuild, xcrun, swift, codesign, and open/))
      assert.ok(screen.getByText('Changing this setting takes effect the next time the machine starts.'))
      assert.equal(screen.queryByRole('button', { name: 'Refresh build scripts' }), null)
      assert.equal(statusCalls, 0)
    } finally {
      api.hostBuildStatus = origStatus
    }
  })

  it('shows restart-required note when switching a running machine to Off', async () => {
    const origSetMode = api.setHostBuildMode
    api.setHostBuildMode = (_id, mode) => Promise.resolve(sampleProfile({ hostBuildMode: mode, state: 'running' }))
    try {
      function Harness() {
        const [profile, setProfile] = useState(() => sampleProfile({ hostBuildMode: 'full', state: 'running' }))
        return h(HostBuildSection, { profile, onChange: setProfile })
      }
      renderUi(h(Harness))
      await userClick(screen.getByRole('button', { name: 'Off' }))
      await waitFor(() => assert.equal(screen.getByRole('button', { name: 'Off' }).getAttribute('aria-pressed'), 'true'))
      assert.ok(screen.getByText('Changing this setting takes effect the next time the machine starts.'))
    } finally {
      api.setHostBuildMode = origSetMode
    }
  })
})

describe('HostBuildSection Restricted trust workflow', () => {
  it('renders all 4 project trust states and handles approve and revoke', async () => {
    const origStatus = api.hostBuildStatus
    const origApprove = api.approveHostBuild
    const origRevoke = api.revokeHostBuild
    const origOnProjects = api.onProjects

    let current: HostBuildStatus = {
      enabled: true,
      mode: 'restricted',
      projects: [
        { name: 'plain', state: 'none', changedScripts: [] },
        { name: 'ok-app', state: 'approved', digest: DIGEST_A, approvedAt: 1_700_000_000, changedScripts: [] },
        {
          name: 'pending-app',
          state: 'needsApproval',
          digest: DIGEST_B,
          changedScripts: ['Cargo.toml', 'build.rs', 'package.json', 'Package.swift'],
        },
        { name: 'broken-app', state: 'unreadable', changedScripts: [] },
      ],
    }
    const approvedCalls: Array<[string, string, string]> = []
    const revokedCalls: Array<[string, string]> = []

    api.hostBuildStatus = () => Promise.resolve(current)
    api.approveHostBuild = (id, project, digest) => {
      approvedCalls.push([id, project, digest])
      current = {
        ...current,
        projects: current.projects.map(p => (p.name === project
          ? { ...p, state: 'approved', digest, approvedAt: 1_700_000_100, changedScripts: [] }
          : p)),
      }
      return Promise.resolve(current)
    }
    api.revokeHostBuild = (id, project) => {
      revokedCalls.push([id, project])
      current = {
        ...current,
        projects: current.projects.map(p => (p.name === project
          ? { ...p, state: 'needsApproval', approvedAt: undefined, changedScripts: ['build.rs'] }
          : p)),
      }
      return Promise.resolve(current)
    }
    api.onProjects = () => () => {}

    try {
      renderUi(h(HostBuildSection, {
        profile: sampleProfile({ hostBuildMode: 'restricted', state: 'running' }),
        onChange: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByText('No build scripts')))
      assert.ok(screen.getByText('host-build cargo test'))
      assert.ok(screen.getByText('Changing this setting takes effect the next time the machine starts.'))
      assert.ok(screen.getByText('Approved'))
      assert.ok(screen.getByText('12345678'))
      assert.ok(screen.getByText('Approval required'))
      assert.ok(screen.getByText('Cargo.toml'))
      assert.ok(screen.getByText('build.rs'))
      assert.ok(screen.getByText('package.json'))
      assert.ok(screen.getByText('+1 more'))
      assert.ok(screen.getByText('Folder unreadable'))

      await userClick(screen.getByRole('button', { name: 'Approve' }))
      await waitFor(() => assert.deepEqual(approvedCalls, [['work', 'pending-app', DIGEST_B]]))
      await waitFor(() => assert.ok(screen.getByText('fedcba09')))

      const revokeButtons = screen.getAllByRole('button', { name: 'Revoke' })
      await userClick(revokeButtons[0])
      await waitFor(() => assert.deepEqual(revokedCalls, [['work', 'ok-app']]))
    } finally {
      api.hostBuildStatus = origStatus
      api.approveHostBuild = origApprove
      api.revokeHostBuild = origRevoke
      api.onProjects = origOnProjects
    }
  })

  it('shows empty state when Restricted with no attached projects', async () => {
    const origStatus = api.hostBuildStatus
    const origOnProjects = api.onProjects
    api.hostBuildStatus = () => Promise.resolve({ enabled: true, mode: 'restricted', projects: [] })
    api.onProjects = () => () => {}
    try {
      renderUi(h(HostBuildSection, {
        profile: sampleProfile({ hostBuildMode: 'restricted' }),
        onChange: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByText('Attach a project above to run sandboxed host builds.')))
    } finally {
      api.hostBuildStatus = origStatus
      api.onProjects = origOnProjects
    }
  })

  it('ignores stale fetch responses after approve and auto-refreshes on TOCTOU mismatch', async () => {
    const origStatus = api.hostBuildStatus
    const origApprove = api.approveHostBuild
    const origOnProjects = api.onProjects

    const changedErr = new CoreError({ kind: 'invalid', code: 'hostBuildTrustDigest', params: { why: 'changed' } })
    assert.equal(changedErr.message, 'Build scripts changed since the last scan. Review the updated scripts and approve again.')

    let resolveSlowRefresh: ((status: HostBuildStatus) => void) | null = null
    let statusCalls = 0
    api.hostBuildStatus = () => {
      statusCalls += 1
      if (statusCalls === 1) {
        return Promise.resolve({
          enabled: true,
          mode: 'restricted',
          projects: [{ name: 'app', state: 'needsApproval', digest: DIGEST_A, changedScripts: ['build.rs'] }],
        })
      }
      if (statusCalls === 2) {
        return new Promise(resolve => { resolveSlowRefresh = resolve })
      }
      return Promise.resolve({
        enabled: true,
        mode: 'restricted',
        projects: [{ name: 'app', state: 'needsApproval', digest: DIGEST_B, changedScripts: ['Cargo.toml', 'build.rs'] }],
      })
    }
    let approveCalls = 0
    api.approveHostBuild = () => {
      approveCalls += 1
      if (approveCalls === 1) {
        return Promise.resolve({
          enabled: true,
          mode: 'restricted',
          projects: [{ name: 'app', state: 'approved', digest: DIGEST_A, approvedAt: 1_700_000_200, changedScripts: [] }],
        })
      }
      return Promise.reject(changedErr)
    }
    let projectListenerCount = 0
    api.onProjects = () => {
      projectListenerCount += 1
      return () => {}
    }

    try {
      renderUi(h(HostBuildSection, {
        profile: sampleProfile({ hostBuildMode: 'restricted' }),
        onChange: () => {},
      }))
      await waitFor(() => assert.ok(screen.getByText('Approval required')))

      await userClick(screen.getByRole('button', { name: 'Refresh build scripts' }))
      await userClick(screen.getByRole('button', { name: 'Approve' }))
      await waitFor(() => assert.ok(screen.getByText('Approved')))

      assert.ok(resolveSlowRefresh)
      ;(resolveSlowRefresh as (s: HostBuildStatus) => void)({
        enabled: true,
        mode: 'restricted',
        projects: [{ name: 'app', state: 'needsApproval', digest: DIGEST_A, changedScripts: ['build.rs'] }],
      })
      await new Promise(resolve => setTimeout(resolve, 20))
      assert.ok(screen.getByText('Approved'))
      assert.equal(projectListenerCount, 1)

      await userClick(screen.getByRole('button', { name: 'Refresh build scripts' }))
      await waitFor(() => assert.ok(screen.getByText('Cargo.toml')))
      await userClick(screen.getByRole('button', { name: 'Approve' }))
      await waitFor(() => assert.equal(statusCalls, 4))
    } finally {
      api.hostBuildStatus = origStatus
      api.approveHostBuild = origApprove
      api.onProjects = origOnProjects
    }
  })
})

describe('ProfileHeader Host: Full badge', () => {
  it('shows Host: Full badge only when local profile is in Full mode', () => {
    const noop = () => {}
    const { rerender } = renderUi(h(ProfileHeader, {
      profile: sampleProfile({ hostBuildMode: 'restricted' }),
      onChange: noop,
      onTerminal: noop,
      onBrowser: noop,
      onNetwork: noop,
      onDeleted: noop,
    }))
    assert.equal(screen.queryByText('Host access: Full'), null)

    rerender(h(ProfileHeader, {
      profile: sampleProfile({ hostBuildMode: 'full' }),
      onChange: noop,
      onTerminal: noop,
      onBrowser: noop,
      onNetwork: noop,
      onDeleted: noop,
    }))
    assert.ok(screen.getByText('Host access: Full'))
  })

  it('formats host_build_changed audit events with warning tone for Full mode', () => {
    const fullRunning = { at: 1_700_000_000, kind: 'host_build_changed' as const, facts: { mode: 'full', later: 'yes' } }
    assert.equal(eventWords(fullRunning), 'Host build bridge changed to Full: applies after a restart')
    assert.equal(eventTone(fullRunning), 'warning')

    const restrictedStopped = { at: 1_700_000_000, kind: 'host_build_changed' as const, facts: { mode: 'restricted' } }
    assert.equal(eventWords(restrictedStopped), 'Host build bridge changed to Restricted')
    assert.equal(eventTone(restrictedStopped), 'plain')
  })
})
