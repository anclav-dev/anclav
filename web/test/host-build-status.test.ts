/* The live status of «Computer bridge»
   (`HostBuildLiveStatus` through `HostBuildSection`): loading, a failed load,
   no synced projects, no build yet, the last build and how it ended, projects
   waiting for a «yes» with «Allow» (Safe only), a quiet take-back, the light
   poll that rescans when a build starts to wait, and stale answers. */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it, mock } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { DIGEST_A, DIGEST_B, sampleLast, sampleProfile, sampleStatus } from './host-build-fixtures.ts'
import { api, CoreError, type HostBuildStatus, type ProfileDetail } from '../src/shared/api.ts'
import { HostBuildLiveStatus } from '../src/features/profile/HostBuildLiveStatus.tsx'
import { LAST_BUILD_POLL_MS, useHostBuildStatus } from '../src/features/profile/useHostBuild.ts'

const saved = {
  hostBuildStatus: api.hostBuildStatus,
  hostBuildLast: api.hostBuildLast,
  approveHostBuild: api.approveHostBuild,
  revokeHostBuild: api.revokeHostBuild,
  onProjects: api.onProjects,
}

beforeEach(() => {
  api.onProjects = () => () => {}
  api.hostBuildLast = () => Promise.resolve(null)
})

afterEach(() => {
  mock.timers.reset()
  Object.assign(api, saved)
})

function LiveStatusHarness({ profile, onOpenProjects }: { profile: ProfileDetail; onOpenProjects?: () => void }) {
  const status = useHostBuildStatus(profile)
  if (profile.hostBuildMode === 'off') return null
  return h(HostBuildLiveStatus, {
    mode: profile.hostBuildMode,
    hasProjects: profile.projects > 0,
    projects: status.ready?.projects ?? null,
    lastBuild: status.lastBuild,
    error: status.error,
    now: status.now,
    busyProject: status.busyProject,
    onRetry: status.refresh,
    onApprove: status.approve,
    onRevoke: status.revoke,
    onOpenProjects,
  })
}

function show(overrides: Partial<ProfileDetail>, onOpenProjects?: () => void) {
  return renderUi(h(LiveStatusHarness, { profile: sampleProfile({ projects: 1, ...overrides }), onOpenProjects }))
}

describe('HostBuildSection live status', () => {
  it('shows a skeleton while loading and a reason with Retry when the status fails', async () => {
    api.hostBuildStatus = () => new Promise(() => {})
    const loading = show({ hostBuildMode: 'restricted' })
    assert.ok(screen.getByRole('status', { name: 'Loading build status' }))
    loading.unmount()

    let calls = 0
    api.hostBuildStatus = () => {
      calls += 1
      return calls === 1 ? Promise.reject(new Error('Status unavailable')) : Promise.resolve(sampleStatus('full'))
    }
    show({ hostBuildMode: 'full' })
    await waitFor(() => assert.ok(screen.getByText('Status unavailable')))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    await waitFor(() => assert.ok(screen.getByText('No builds yet')))
  })

  it('points to Projects when nothing syncs with this computer', async () => {
    api.hostBuildStatus = () => Promise.resolve(sampleStatus('restricted'))
    let opened = 0
    show({ hostBuildMode: 'restricted', projects: 0 }, () => { opened += 1 })
    assert.ok(screen.getByText('Works for projects that sync with this computer'))
    assert.equal(screen.queryByText('Last build'), null)
    await userClick(screen.getByRole('button', { name: 'Go to projects' }))
    assert.equal(opened, 1)
  })

  it('says when there was no build yet and shows the last one with when and how it ended', async () => {
    api.hostBuildStatus = () => Promise.resolve(sampleStatus('full'))
    const none = show({ hostBuildMode: 'full' })
    await waitFor(() => assert.ok(screen.getByText('No builds yet')))
    none.unmount()

    api.hostBuildStatus = () => Promise.resolve(sampleStatus('full', [], sampleLast('succeeded', 'my-app', 300)))
    const ok = show({ hostBuildMode: 'full' })
    await waitFor(() => assert.ok(screen.getByText('Done')))
    assert.ok(screen.getByText('my-app'))
    assert.ok(screen.getByText('5 min ago'))
    assert.equal(screen.queryByRole('button', { name: 'Allow' }), null)
    ok.unmount()

    api.hostBuildStatus = () => Promise.resolve(sampleStatus('full', [], sampleLast('failed', 'my-app', 7200)))
    show({ hostBuildMode: 'full' })
    await waitFor(() => assert.ok(screen.getByText('Failed')))
    assert.ok(screen.getByText('2 h ago'))
  })

  it('lists projects waiting for a «yes» with Allow, and lets an earlier approval be taken back quietly', async () => {
    let current: HostBuildStatus = sampleStatus('restricted', [
      { name: 'plain', state: 'none', changedScripts: [] },
      { name: 'ok-app', state: 'approved', digest: DIGEST_A, approvedAt: 1_700_000_000, changedScripts: [] },
      { name: 'pending-app', state: 'needsApproval', digest: DIGEST_B, changedScripts: ['Cargo.toml', 'build.rs', 'package.json', 'Package.swift'] },
      { name: 'broken-app', state: 'unreadable', changedScripts: [] },
    ], sampleLast('needsApproval', 'pending-app', 30))
    const approved: Array<[string, string, string]> = []
    const revoked: Array<[string, string]> = []
    api.hostBuildStatus = () => Promise.resolve(current)
    api.approveHostBuild = (id, project, digest) => {
      approved.push([id, project, digest])
      current = { ...current, projects: current.projects.map(p => (p.name === project
        ? { ...p, state: 'approved', approvedAt: 1_700_000_100, changedScripts: [] } : p)) }
      return Promise.resolve(current)
    }
    api.revokeHostBuild = (id, project) => {
      revoked.push([id, project])
      current = { ...current, projects: current.projects.map(p => (p.name === project
        ? { ...p, state: 'needsApproval', changedScripts: ['build.rs'] } : p)) }
      return Promise.resolve(current)
    }

    const view = show({ hostBuildMode: 'restricted' })
    await waitFor(() => assert.ok(screen.getByText('Build scripts changed')))
    assert.ok(screen.getByText('Waiting for your “yes”'))
    assert.ok(screen.getByText('just now'))
    assert.equal(view.container.querySelector('[data-host-build-project="plain"]'), null, 'nothing to approve, no row')
    assert.ok(screen.getByText('Cargo.toml'))
    assert.ok(screen.getByText('+1 more'))
    assert.ok(screen.getByText('Folder unreadable'))
    assert.ok(screen.getByText('Allowed'))
    for (const row of view.container.querySelectorAll('[data-host-build-project]')) {
      assert.ok(row.querySelectorAll('button').length <= 1, 'at most one action per row')
    }

    await userClick(screen.getByRole('button', { name: 'Allow' }))
    await waitFor(() => assert.deepEqual(approved, [['work', 'pending-app', DIGEST_B]]))
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: 'Allow' }), null))

    await userClick(screen.getAllByRole('button', { name: 'Revoke' })[0])
    await waitFor(() => assert.deepEqual(revoked, [['work', 'ok-app']]))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow' })))
  })

  it('polls only the last build while running and rescans when a build starts to wait', async () => {
    mock.timers.enable({ apis: ['setInterval'] })
    let statusCalls = 0
    let lastCalls = 0
    const waiting = sampleLast('needsApproval', 'app', 5)
    api.hostBuildStatus = () => {
      statusCalls += 1
      return Promise.resolve(statusCalls === 1
        ? sampleStatus('restricted', [{ name: 'app', state: 'none', changedScripts: [] }], sampleLast('succeeded', 'app', 600))
        : sampleStatus('restricted', [{ name: 'app', state: 'needsApproval', digest: DIGEST_A, changedScripts: ['build.rs'] }], waiting))
    }
    api.hostBuildLast = () => {
      lastCalls += 1
      return Promise.resolve(lastCalls === 1 ? sampleLast('succeeded', 'app', 600) : waiting)
    }

    show({ hostBuildMode: 'restricted', state: 'running' })
    await waitFor(() => assert.ok(screen.getByText('Done')))
    await act(async () => { mock.timers.tick(LAST_BUILD_POLL_MS) })
    await waitFor(() => assert.equal(lastCalls, 1))
    assert.equal(statusCalls, 1, 'the same build: no rescan')

    await act(async () => { mock.timers.tick(LAST_BUILD_POLL_MS) })
    await waitFor(() => assert.equal(statusCalls, 2))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow' })))
  })

  it('does not poll a stopped machine', async () => {
    mock.timers.enable({ apis: ['setInterval'] })
    let lastCalls = 0
    api.hostBuildStatus = () => Promise.resolve(sampleStatus('full'))
    api.hostBuildLast = () => {
      lastCalls += 1
      return Promise.resolve(null)
    }
    show({ hostBuildMode: 'full', state: 'stopped' })
    await waitFor(() => assert.ok(screen.getByText('No builds yet')))
    await act(async () => { mock.timers.tick(LAST_BUILD_POLL_MS * 3) })
    assert.equal(lastCalls, 0)
  })

  it('ignores a slow status after Allow and rescans when the scripts changed again', async () => {
    const changedErr = new CoreError({ kind: 'invalid', code: 'hostBuildTrustDigest', params: { why: 'changed' } })
    let resolveSlow: ((status: HostBuildStatus) => void) | null = null
    let statusCalls = 0
    let projectChanged: (() => void) | null = null
    api.onProjects = listener => {
      projectChanged = () => listener({ id: 'work' } as Parameters<typeof listener>[0])
      return () => {}
    }
    api.hostBuildStatus = () => {
      statusCalls += 1
      if (statusCalls === 2) return new Promise(resolve => { resolveSlow = resolve })
      const digest = statusCalls === 1 ? DIGEST_A : DIGEST_B
      return Promise.resolve(sampleStatus('restricted', [{ name: 'app', state: 'needsApproval', digest, changedScripts: ['build.rs'] }]))
    }
    let approveCalls = 0
    api.approveHostBuild = () => {
      approveCalls += 1
      return approveCalls === 1
        ? Promise.resolve(sampleStatus('restricted', [{ name: 'app', state: 'approved', digest: DIGEST_A, changedScripts: [] }]))
        : Promise.reject(changedErr)
    }

    show({ hostBuildMode: 'restricted' })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow' })))
    await act(async () => { projectChanged?.() })
    await userClick(screen.getByRole('button', { name: 'Allow' }))
    await waitFor(() => assert.ok(screen.getByText('Allowed')))
    ;(resolveSlow as ((s: HostBuildStatus) => void) | null)?.(
      sampleStatus('restricted', [{ name: 'app', state: 'needsApproval', digest: DIGEST_A, changedScripts: ['build.rs'] }]),
    )
    await new Promise(resolve => setTimeout(resolve, 20))
    assert.ok(screen.getByText('Allowed'), 'the slow answer is dropped')

    await act(async () => { projectChanged?.() })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow' })))
    await userClick(screen.getByRole('button', { name: 'Allow' }))
    await waitFor(() => assert.equal(statusCalls, 4))
  })
})
