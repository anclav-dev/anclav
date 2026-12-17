/* EntryHopSection: remote-profile detection uses `profile.location === 'server'`
   rather than `profile.browserCap === 'onServer'`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { EntryHopSection } from '../src/features/profile/EntryHopSection.tsx'
import { EntryDefaultSection } from '../src/features/settings/components/EntryDefaultSection.tsx'
import { api, type EntryOverrideView, type EntryRouteView, type ProfileDetail } from '../src/shared/api.ts'

const saved = {
  getProfileEntry: api.getProfileEntry,
  getDefaultEntry: api.getDefaultEntry,
  listServers: api.listServers,
  listProxies: api.listProxies,
}

afterEach(() => {
  Object.assign(api, saved)
})

async function sampleProfile(overrides: Partial<ProfileDetail>): Promise<ProfileDetail> {
  const base = await api.getProfile('personal')
  return { ...base, exit: 'socks5', ...overrides }
}

describe('EntryHopSection', () => {
  it('excludes SSH server entry type when profile.location is server even if browserCap is ready', async () => {
    api.getProfileEntry = async () => ({
      mode: 'custom',
      custom: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
      effective: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
    })
    api.listServers = async () => []
    api.listProxies = async () => []

    const profile = await sampleProfile({ location: 'server', browserCap: 'ready' })
    await act(async () => {
      renderUi(h(EntryHopSection, { profile }))
    })

    const typeTrigger = await screen.findByRole('combobox', { name: 'Entry type' })
    await userClick(typeTrigger)
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Proxy (HTTP / SOCKS5)' })))
    assert.equal(screen.queryByRole('option', { name: 'SSH server' }), null)
  })

  it('includes SSH server entry type when profile.location is local even if browserCap is onServer', async () => {
    api.getProfileEntry = async () => ({
      mode: 'custom',
      custom: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
      effective: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
    })
    api.listServers = async () => []
    api.listProxies = async () => []

    const profile = await sampleProfile({ location: 'local', browserCap: 'onServer' })
    await act(async () => {
      renderUi(h(EntryHopSection, { profile }))
    })

    const typeTrigger = await screen.findByRole('combobox', { name: 'Entry type' })
    await userClick(typeTrigger)
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'SSH server' })))
  })

  it('shows a loading skeleton while getProfileEntry is pending and recovers on Retry after failure', async () => {
    let settle!: (value: EntryOverrideView) => void
    let fail!: (error: unknown) => void
    let calls = 0
    api.getProfileEntry = () => {
      calls += 1
      return new Promise<EntryOverrideView>((resolve, reject) => {
        settle = resolve
        fail = reject
      })
    }

    const profile = await sampleProfile({ location: 'local' })
    renderUi(h(EntryHopSection, { profile }))

    assert.ok(screen.getByRole('status', { name: 'Loading entry hop' }))
    assert.equal(screen.queryByRole('combobox', { name: 'Entry hop' }), null)

    await act(async () => { fail(new Error('entry store offline')) })
    await waitFor(() => assert.ok(screen.getByRole('alert')))
    assert.ok(screen.getByText('entry store offline'))

    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(calls, 2)
    assert.ok(screen.getByRole('status', { name: 'Loading entry hop' }))

    await act(async () => {
      settle({ mode: 'off', effective: { kind: 'off', hasPassword: false } })
    })
    assert.ok(await screen.findByRole('combobox', { name: 'Entry hop' }))
  })
})

describe('EntryDefaultSection', () => {
  it('shows a loading skeleton while getDefaultEntry is pending and recovers on Retry after failure', async () => {
    let settle!: (value: EntryRouteView) => void
    let fail!: (error: unknown) => void
    let calls = 0
    api.getDefaultEntry = () => {
      calls += 1
      return new Promise<EntryRouteView>((resolve, reject) => {
        settle = resolve
        fail = reject
      })
    }

    renderUi(h(EntryDefaultSection))

    assert.ok(screen.getByRole('status', { name: 'Loading entry hop' }))
    assert.equal(screen.queryByRole('combobox', { name: 'Hide connection to proxy by default' }), null)

    await act(async () => { fail(new Error('settings unavailable')) })
    await waitFor(() => assert.ok(screen.getByRole('alert')))
    assert.ok(screen.getByText('settings unavailable'))

    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.equal(calls, 2)
    assert.ok(screen.getByRole('status', { name: 'Loading entry hop' }))

    await act(async () => {
      settle({ kind: 'off', hasPassword: false })
    })
    assert.ok(await screen.findByRole('combobox', { name: 'Hide connection to proxy by default' }))
  })
})
