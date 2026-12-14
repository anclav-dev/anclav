/* Surgical subscriptions on `shared/profiles-store.ts`: `useProfileState(id)`
   and `useProfileSummary(id)` must never re-render when an unrelated profile
   updates — even when the core broadcasts freshly deserialized JSON objects
   for the entire list. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'
import { Profiler, useEffect } from 'react'

import { api, type ProfileState, type ProfileSummary } from '../src/shared/api.ts'
import { useProfileState, useProfileSummary } from '../src/shared/profiles-store.ts'
import { act, h, renderUi, waitFor } from './render.ts'

function makeProfile(id: string, overrides: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id,
    name: `Profile ${id}`,
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'host', cores: 4, memoryMib: 4096 },
    projects: 1,
    browserCap: 'ready',
    ...overrides,
  }
}

let emitProfiles: ((profiles: ProfileSummary[]) => void) | null = null
let initialProfiles: ProfileSummary[] = [
  makeProfile('alpha', { state: 'running', projects: 2 }),
  makeProfile('beta', { state: 'stopped', projects: 1 }),
]

const saved = {
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
}

before(() => {
  api.listProfiles = async () => structuredClone(initialProfiles)
  api.onProfiles = listener => {
    emitProfiles = listener
    return () => { if (emitProfiles === listener) emitProfiles = null }
  }
  api.onMachineError = () => () => {}
})

after(() => {
  Object.assign(api, saved)
  emitProfiles = null
})

async function pushProfiles(next: ProfileSummary[]) {
  assert.ok(emitProfiles, 'profiles-store registered an onProfiles listener')
  await act(async () => {
    emitProfiles!(structuredClone(next))
  })
}

function StateProbe({ id, onSeen }: { id: string; onSeen: (state: ProfileState | undefined) => void }) {
  const state = useProfileState(id)
  useEffect(() => { onSeen(state) })
  return h('span', null, state ?? 'none')
}

function SummaryProbe({ id, onSeen }: { id: string; onSeen: (summary: ProfileSummary | undefined) => void }) {
  const summary = useProfileSummary(id)
  useEffect(() => { onSeen(summary) })
  return h('span', null, summary?.name ?? 'none')
}

describe('profiles-store surgical selectors', () => {
  it('useProfileState(id) ignores unrelated profile updates and non-state changes on the same profile', async () => {
    let renders = 0
    let seen: ProfileState | undefined

    renderUi(h(Profiler, { id: 'state-probe', onRender: () => { renders += 1 } },
      h(StateProbe, { id: 'alpha', onSeen: next => { seen = next } })))
    await waitFor(() => assert.equal(seen, 'running'))
    const settledRenders = renders

    // Unrelated profile changes state + fields; alpha is freshly cloned with identical data.
    await pushProfiles([
      makeProfile('alpha', { state: 'running', projects: 2 }),
      makeProfile('beta', { state: 'running', projects: 5, exitDown: 'timeout' }),
    ])
    assert.equal(renders, settledRenders, 'must not re-render when another profile changes')

    // Same profile changes non-state fields while staying `running`.
    await pushProfiles([
      makeProfile('alpha', { state: 'running', name: 'Renamed Alpha', projects: 9, hardware: { cpu: 'host', cores: 8, memoryMib: 8192 } }),
      makeProfile('beta', { state: 'running', projects: 5 }),
    ])
    assert.equal(renders, settledRenders, 'must not re-render when only non-state fields change')

    // Target profile actually changes state.
    await pushProfiles([
      makeProfile('alpha', { state: 'stopping', name: 'Renamed Alpha', projects: 9, hardware: { cpu: 'host', cores: 8, memoryMib: 8192 } }),
      makeProfile('beta', { state: 'running', projects: 5 }),
    ])
    assert.equal(seen, 'stopping')
    assert.equal(renders, settledRenders + 1, 're-renders once on own state change')
  })

  it('useProfileSummary(id) ignores unrelated profile updates even with freshly cloned nested objects', async () => {
    const baseAlpha = makeProfile('alpha', {
      state: 'running',
      projects: 3,
      hardware: { cpu: 'm3', cores: 4, memoryMib: 4096 },
      install: { package: 'claude', step: 'downloading', done: 1024, total: 4096 },
    })
    const baseBeta = makeProfile('beta', { state: 'stopped', projects: 1 })

    let renders = 0
    let seen: ProfileSummary | undefined

    renderUi(h(Profiler, { id: 'summary-probe', onRender: () => { renders += 1 } },
      h(SummaryProbe, { id: 'alpha', onSeen: next => { seen = next } })))
    await pushProfiles([baseAlpha, baseBeta])
    assert.equal(seen?.projects, 3)
    const firstRef = seen
    const settledRenders = renders

    // Broadcast where beta changes completely and alpha is a deep clone with identical values.
    await pushProfiles([
      baseAlpha,
      makeProfile('beta', { state: 'running', name: 'Beta v2', projects: 42, browserWaiting: true }),
    ])
    assert.equal(renders, settledRenders, 'must not re-render when an unrelated profile updates')
    assert.equal(seen, firstRef, 'preserves object reference for unchanged profile')

    // Identical broadcast again is also a no-op.
    await pushProfiles([
      baseAlpha,
      makeProfile('beta', { state: 'running', name: 'Beta v2', projects: 42, browserWaiting: true }),
    ])
    assert.equal(renders, settledRenders, 'must not re-render on identical snapshot')

    // Nested field change on alpha triggers exactly one re-render.
    await pushProfiles([
      makeProfile('alpha', {
        ...baseAlpha,
        hardware: { cpu: 'm3', cores: 8, memoryMib: 8192 },
      }),
      makeProfile('beta', { state: 'running', name: 'Beta v2', projects: 42, browserWaiting: true }),
    ])
    assert.equal(seen?.hardware.cores, 8)
    assert.equal(renders, settledRenders + 1, 're-renders when own nested field changes')

    // Removing alpha updates selector to `undefined`.
    await pushProfiles([
      makeProfile('beta', { state: 'running', name: 'Beta v2', projects: 42, browserWaiting: true }),
    ])
    assert.equal(seen, undefined)
    assert.equal(renders, settledRenders + 2, 're-renders when profile is removed')
  })
})
