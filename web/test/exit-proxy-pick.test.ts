/* A profile's proxy exit is picked with the app's one proxy picker: one of
   the saved proxies (the exit then uses it), «Add new…» (a pasted line saved
   to the list, then used); no «Import list…» here; an exit typed by hand before
   shows as «typed in». No hand-entry form. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { api, type ProfileDetail, type SavedProxyView } from '../src/shared/api.ts'

const was = {
  setExit: api.setExit, listProxies: api.listProxies, onProxyCheck: api.onProxyCheck, checkProxies: api.checkProxies,
  bindSavedProxy: api.bindSavedProxy, parseProxyLine: api.parseProxyLine, saveProxy: api.saveProxy,
}
afterEach(() => { Object.assign(api, was) })

function profileWith(exitView: ProfileDetail['exitView']): ProfileDetail {
  return {
    id: 'px', name: 'Px', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 }, stale: false, outdated: false, exitChanged: false,
    components: [], browserCap: 'ready', projects: 0, encrypted: false,
  } as unknown as ProfileDetail
}

const HOME: SavedProxyView = {
  id: 'p-home', name: 'home', kind: 'socks5', endpoint: '198.51.100.4:1080', hasPassword: false,
  names: 'proxy', profileCount: 0, profiles: [],
}

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

function stub() {
  const bound: string[] = []
  api.listProxies = async () => [HOME]
  api.onProxyCheck = () => () => {}
  api.checkProxies = async () => []
  api.bindSavedProxy = async (_id, proxyId) => {
    bound.push(proxyId)
    return profileWith({ kind: 'socks5', endpoint: HOME.endpoint, hasPassword: false, savedProxyId: proxyId })
  }
  return bound
}

describe('a profile’s proxy exit', () => {
  it('is one «Proxy» kind, picked from the list, with no hand-entry fields', async () => {
    const bound = stub()
    renderUi(h(ExitSection, { profile: profileWith({ kind: 'none', hasPassword: false }), onChange: () => {} }))
    await pickOption('Exit', 'Proxy (HTTP / SOCKS5)')
    assert.equal(screen.queryByLabelText('Address'), null, 'no address field')
    assert.equal(screen.queryByRole('option', { name: 'HTTP proxy' }), null)
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await act(async () => {
      const trigger = screen.getByRole('combobox', { name: 'Proxy' })
      fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
      fireEvent.mouseDown(trigger, { button: 0 })
      fireEvent.click(trigger)
    })
    await screen.findByRole('option', { name: 'Add new…' })
    assert.equal(screen.queryByRole('option', { name: 'Import list…' }), null, 'bulk import lives in Settings only')
    await userPress(screen.getByRole('option', { name: 'home SOCKS5 · 198.51.100.4:1080' }))
    await waitFor(() => assert.deepEqual(bound, ['p-home']))
  })

  it('adds a pasted proxy to the list and uses it', async () => {
    const bound = stub()
    api.parseProxyLine = async () => ({ kind: 'http', endpoint: '192.0.2.7:3128' })
    const added: unknown[] = []
    api.saveProxy = async input => { added.push(input); return { ...HOME, id: 'p-new', name: undefined, kind: 'http', endpoint: '192.0.2.7:3128' } }
    renderUi(h(ExitSection, { profile: profileWith({ kind: 'none', hasPassword: false }), onChange: () => {} }))
    await pickOption('Exit', 'Proxy (HTTP / SOCKS5)')
    await waitFor(() => assert.equal((screen.getByRole('combobox', { name: 'Proxy' }) as HTMLButtonElement).disabled, false))
    await pickOption('Proxy', 'Add new…')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: 'http://192.0.2.7:3128' } })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.deepEqual(bound, ['p-new']))
    assert.equal(added.length, 1)
  })

  it('shows an exit typed in before as such', async () => {
    stub()
    const typed = profileWith({ kind: 'socks5', endpoint: '203.0.113.99:1080', hasPassword: false })
    renderUi(h(ExitSection, { profile: typed, onChange: () => {} }))
    await waitFor(() => assert.ok(screen.getByRole('combobox', { name: 'Proxy' }).textContent?.includes('203.0.113.99:1080')))
  })
})
