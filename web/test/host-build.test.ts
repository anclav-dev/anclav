/* «Computer bridge» (`HostBuildSection`): plain words, the Off / Safe /
   Unrestricted switch with its one-line hint, the confirmation before
   Unrestricted, the «Restart the machine?» question, `ComputerToolsSection` +
   `ToolRunsSection`, the `Computer bridge: unrestricted` badge, the mode words
   in events and the pure helpers. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { DIGEST_A, sampleProfile, sampleTools } from './host-build-fixtures.ts'
import { api, CoreError, type HostBuildMode } from '../src/shared/api.ts'
import { HostBuildSection } from '../src/features/profile/HostBuildSection.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { eventTone, eventWords } from '../src/features/profile/event-words.ts'
import {
  buildResultTone,
  buildResultWords,
  hostBuildModeHint,
  hostBuildModeLabel,
  needsRescan,
  newerLastBuild,
  projectDotTone,
  projectRows,
  splitChangedScripts,
} from '../src/features/profile/host-build-words.ts'

describe('HostBuildSection helpers', () => {
  it('names modes and results in plain words', () => {
    assert.deepEqual(['off', 'restricted', 'full'].map(m => hostBuildModeLabel(m as HostBuildMode)), ['Off', 'Safe', 'Unrestricted'])
    assert.equal(hostBuildModeHint('restricted'), 'Offline, sees only a copy of the project')
    assert.equal(hostBuildModeHint('full'), 'As you, with your files and internet')
    assert.equal(hostBuildModeHint('off'), 'The machine runs nothing on this computer')
    assert.equal(buildResultWords('succeeded'), 'Done')
    assert.equal(buildResultWords('failed'), 'Failed')
    assert.equal(buildResultWords('needsApproval'), 'Waiting for your “yes”')
    assert.equal(buildResultWords('refused'), 'Not started')
    assert.equal(buildResultWords('olderImage'), 'The machine’s image is too old for this: update it')
    assert.deepEqual(
      (['succeeded', 'failed', 'needsApproval', 'refused', 'olderImage'] as const).map(buildResultTone),
      ['ok', 'broken', 'attention', 'off', 'attention'],
    )
    assert.equal(projectDotTone('needsApproval'), 'attention')
    assert.equal(projectDotTone('approved'), 'ok')
  })

  it('caps changed scripts at 3 and gives rows only to projects with something to approve or take back', () => {
    assert.deepEqual(splitChangedScripts(['a.rs', 'b.rs']), { shown: ['a.rs', 'b.rs'], remaining: 0 })
    assert.deepEqual(splitChangedScripts(['a', 'b', 'c', 'd', 'e']), { shown: ['a', 'b', 'c'], remaining: 2 })
    const rows = projectRows([
      { name: 'plain', state: 'none', changedScripts: [] },
      { name: 'ok', state: 'approved', digest: DIGEST_A, changedScripts: [] },
      { name: 'broken', state: 'unreadable', changedScripts: [] },
      { name: 'pending', state: 'needsApproval', digest: DIGEST_A, changedScripts: ['build.rs'] },
      { name: 'no-digest', state: 'needsApproval', changedScripts: ['build.rs'] },
    ])
    assert.deepEqual(rows.map(r => r.name), ['pending', 'broken', 'ok'])
  })

  it('never shows an older build after a newer one and rescans only when a build starts to wait', () => {
    const older = { project: 'app', finishedAt: 100, result: 'succeeded' as const }
    const newer = { project: 'app', finishedAt: 200, result: 'needsApproval' as const }
    assert.equal(newerLastBuild(undefined, null), null)
    assert.equal(newerLastBuild(older, null), older)
    assert.equal(newerLastBuild(newer, older), newer)
    assert.equal(newerLastBuild(older, newer), newer)
    assert.equal(newerLastBuild(newer, { ...newer }), newer, 'the same build keeps its object')

    assert.equal(needsRescan(older, newer), true)
    assert.equal(needsRescan(newer, { ...newer }), false)
    assert.equal(needsRescan(undefined, newer), true)
    assert.equal(needsRescan(older, { ...older, finishedAt: 300 }), false)
    assert.equal(needsRescan(older, null), false)
  })
})

describe('HostBuildSection switch & confirmation', () => {
  it('says why in one line, switches to Safe at once and asks before Unrestricted without naming tools', async () => {
    const origSetMode = api.setHostBuildMode
    const origTools = api.computerTools
    const origRuns = api.toolRuns
    const origAsks = api.toolAsks
    const origOnAsks = api.onToolAsks
    const calls: Array<[string, HostBuildMode]> = []
    api.setHostBuildMode = (id, mode) => {
      calls.push([id, mode])
      return Promise.resolve(sampleProfile({ hostBuildMode: mode }))
    }
    api.computerTools = () => new Promise(() => {})
    api.toolRuns = () => new Promise(() => {})
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}
    try {
      function Harness() {
        const [profile, setProfile] = useState(() => sampleProfile({ hostBuildMode: 'off' }))
        return h(HostBuildSection, { profile, onChange: setProfile })
      }
      const view = renderUi(h(Harness))
      assert.ok(screen.getByText('Computer bridge'))
      assert.ok(screen.getByText(/can use the tools of this computer you enable below/))
      assert.ok(screen.getByText('The machine runs nothing on this computer'))
      assert.equal(screen.queryByText('Computer tools'), null, 'Off shows no tools')
      assert.doesNotMatch(view.container.textContent ?? '', /Xcode|host-build|cargo|xcodebuild|\bMac\b/)

      await userClick(screen.getByRole('button', { name: 'Safe' }))
      await waitFor(() => assert.deepEqual(calls, [['work', 'restricted']]))
      await waitFor(() => assert.equal(screen.getByRole('button', { name: 'Safe' }).getAttribute('aria-pressed'), 'true'))
      await waitFor(() => assert.ok(screen.getByText('Offline, sees only a copy of the project')))
      assert.ok(screen.getByText('Works for projects that sync with this computer'))

      await userClick(screen.getByRole('button', { name: 'Unrestricted' }))
      await waitFor(() => assert.ok(screen.getByText('Turn on Unrestricted mode?')))
      assert.ok(screen.getByText(/the tools you enable run as you/))
      assert.ok(screen.getByText(/outside this profile’s exit/))
      assert.ok(screen.getByText(/Every run still asks you/))
      assert.doesNotMatch(document.body.textContent ?? '', /Xcode|xcodebuild|cargo|swift|codesign|npm|pnpm/)
      assert.equal(calls.length, 1)

      await userClick(screen.getByRole('button', { name: 'Cancel' }))
      await waitFor(() => assert.equal(screen.queryByText('Turn on Unrestricted mode?'), null))
      assert.equal(calls.length, 1)

      await userClick(screen.getByRole('button', { name: 'Unrestricted' }))
      await waitFor(() => assert.ok(screen.getByText('Turn on Unrestricted mode?')))
      await userClick(screen.getByRole('button', { name: 'Turn on' }))
      await waitFor(() => assert.deepEqual(calls, [['work', 'restricted'], ['work', 'full']]))
      await waitFor(() => assert.ok(screen.getByText('As you, with your files and internet')))
    } finally {
      api.setHostBuildMode = origSetMode
      api.computerTools = origTools
      api.toolRuns = origRuns
      api.toolAsks = origAsks
      api.onToolAsks = origOnAsks
    }
  })

  it('a mode the running machine takes live changes at once, with no dialog and no note', async () => {
    const origSetMode = api.setHostBuildMode
    const origTools = api.computerTools
    const origRuns = api.toolRuns
    const origAsks = api.toolAsks
    const origOnAsks = api.onToolAsks
    api.setHostBuildMode = (_id, mode) => Promise.resolve(sampleProfile({ hostBuildMode: mode, state: 'running' }))
    api.computerTools = () => Promise.resolve(sampleTools())
    api.toolRuns = () => Promise.resolve([])
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}
    try {
      function Harness() {
        const [profile, setProfile] = useState(() => sampleProfile({ hostBuildMode: 'full', state: 'running', projects: 1 }))
        return h(HostBuildSection, { profile, onChange: setProfile })
      }
      renderUi(h(Harness))
      await waitFor(() => assert.ok(screen.getByText('Computer tools')))
      await waitFor(() => assert.ok(screen.getByText('Runs')))
      await userClick(screen.getByRole('button', { name: 'Off' }))
      await waitFor(() => assert.equal(screen.getByRole('button', { name: 'Off' }).getAttribute('aria-pressed'), 'true'))
      assert.equal(screen.queryByText('Restart the machine?'), null)
      assert.equal(screen.queryByText('Computer tools'), null)
      assert.equal(screen.queryByText('Runs'), null)
    } finally {
      api.setHostBuildMode = origSetMode
      api.computerTools = origTools
      api.toolRuns = origRuns
      api.toolAsks = origAsks
      api.onToolAsks = origOnAsks
    }
  })
})

describe('HostBuildSection on a machine that takes the mode only when it starts again', () => {
  it('asks before restarting it; «Cancel» keeps the old mode and «Restart» saves it with a restart', async () => {
    const origSetMode = api.setHostBuildMode
    const origTools = api.computerTools
    const origRuns = api.toolRuns
    const origAsks = api.toolAsks
    const origOnAsks = api.onToolAsks
    const calls: Array<[HostBuildMode, boolean]> = []
    api.setHostBuildMode = (_id, mode, restart) => {
      calls.push([mode, restart === true])
      if (restart !== true) {
        return Promise.reject(new CoreError({ kind: 'running', code: 'restartNeeded', params: {} }))
      }
      return Promise.resolve(sampleProfile({ hostBuildMode: mode, state: 'running' }))
    }
    api.computerTools = () => Promise.resolve(sampleTools())
    api.toolRuns = () => Promise.resolve([])
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}
    try {
      function Harness() {
        const [profile, setProfile] = useState(() => sampleProfile({ hostBuildMode: 'full', state: 'running', projects: 1 }))
        return h(HostBuildSection, { profile, onChange: setProfile })
      }
      renderUi(h(Harness))
      const pressed = (name: string) => screen.getByRole('button', { name }).getAttribute('aria-pressed')
      await userClick(screen.getByRole('button', { name: 'Off' }))
      await waitFor(() => assert.ok(screen.getByText('Restart the machine?')))
      assert.ok(screen.getByText('To turn on the new mode, the machine needs to restart. Projects are kept.'))
      assert.equal(screen.queryByRole('alert'), null, 'no error is shown')
      await userClick(screen.getByRole('button', { name: 'Cancel' }))
      await waitFor(() => assert.equal(screen.queryByText('Restart the machine?'), null))
      assert.equal(pressed('Unrestricted'), 'true', 'the old mode stays')
      assert.deepEqual(calls, [['off', false]])
      await userClick(screen.getByRole('button', { name: 'Off' }))
      await waitFor(() => assert.ok(screen.getByText('Restart the machine?')))
      await userClick(screen.getByRole('button', { name: 'Restart' }))
      await waitFor(() => assert.equal(pressed('Off'), 'true'))
      assert.deepEqual(calls, [['off', false], ['off', false], ['off', true]])
    } finally {
      api.setHostBuildMode = origSetMode
      api.computerTools = origTools
      api.toolRuns = origRuns
      api.toolAsks = origAsks
      api.onToolAsks = origOnAsks
    }
  })
})

describe('ProfileHeader Host: Full badge', () => {
  it('shows Host: Full badge in Full mode for local, KVM server, and Direct VPS profiles, and hides it in Safe/Off', () => {
    const noop = () => {}
    const props = { onChange: noop, onNetwork: noop }
    const variants = [
      { label: 'local', base: { location: 'local' as const, runtimeMode: 'micro_vm' as const } },
      { label: 'remote KVM', base: { location: 'server' as const, runtimeMode: 'micro_vm' as const, serverName: 'kvm-eu' } },
      { label: 'Direct VPS', base: { location: 'server' as const, runtimeMode: 'direct_host' as const, serverName: 'vps-eu' } },
    ]
    for (const { label, base } of variants) {
      const { rerender, unmount } = renderUi(h(ProfileHeader, {
        profile: sampleProfile({ ...base, hostBuildMode: 'off' }),
        ...props,
      }))
      assert.equal(screen.queryByText('Computer bridge: unrestricted'), null, `${label} off hides badge`)
      rerender(h(ProfileHeader, { profile: sampleProfile({ ...base, hostBuildMode: 'restricted' }), ...props }))
      assert.equal(screen.queryByText('Computer bridge: unrestricted'), null, `${label} restricted hides badge`)
      rerender(h(ProfileHeader, { profile: sampleProfile({ ...base, hostBuildMode: 'full' }), ...props }))
      assert.ok(screen.getByText('Computer bridge: unrestricted'), `${label} full shows badge`)
      rerender(h(ProfileHeader, { profile: sampleProfile({ ...base, hostBuildMode: 'full' }), alertsOnly: true, ...props }))
      assert.ok(screen.getByText('Computer bridge: unrestricted'), `${label} full shows badge in alertsOnly mode`)
      rerender(h(ProfileHeader, { profile: sampleProfile({ ...base, hostBuildMode: 'restricted' }), alertsOnly: true, ...props }))
      assert.equal(screen.queryByText('Computer bridge: unrestricted'), null, `${label} restricted hides badge in alertsOnly mode`)
      unmount()
    }
  })

  it('formats host_build_changed audit events with the mode words and warning tone for Unrestricted', () => {
    const fullRunning = { at: 1_700_000_000, kind: 'host_build_changed' as const, facts: { mode: 'full', later: 'yes' } }
    assert.equal(eventWords(fullRunning), 'Computer bridge changed to Unrestricted')
    assert.equal(eventTone(fullRunning), 'warning')

    const restrictedStopped = { at: 1_700_000_000, kind: 'host_build_changed' as const, facts: { mode: 'restricted' } }
    assert.equal(eventWords(restrictedStopped), 'Computer bridge changed to Safe')
    assert.equal(eventTone(restrictedStopped), 'plain')
  })
})
