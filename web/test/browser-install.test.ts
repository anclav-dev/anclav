/* The browser as an optional part of a profile (ADR 0018), over the sample
   core: a profile without it has one card in its Browser tab and no «Browser»
   button in its header; installing it on a running machine asks to restart. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ImageInfo, type ProfileDetail } from '../src/shared/api.ts'
import { BrowserNotInstalled } from '../src/features/profile/BrowserInstall.tsx'
import { BrowserSection } from '../src/features/profile/BrowserSection.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'

const noop = () => {}

describe('browser install', () => {
  it('shows a profile without the browser one card and installs it', async () => {
    const profile = await api.getProfile('personal')
    assert.deepEqual(profile.components, [])
    let changed: ProfileDetail | null = null
    renderUi(h(BrowserSection, { profile, onChange: (p: ProfileDetail) => { changed = p } }))
    assert.ok(screen.getByText('The browser is not installed'))
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.deepEqual(changed?.components, ['browser']))
    assert.equal(screen.queryByText('Restart the machine now?'), null, 'a stopped machine gets it at its start')
  })

  it('asks a running machine to restart, never restarting on its own', async () => {
    const profile = await api.setBrowserInstalled('client-a', false, false)
    assert.equal(profile.state, 'running')
    renderUi(h(BrowserSection, { profile, onChange: noop }))
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.ok(screen.getByText('Restart the machine now?')))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal((await api.getProfile('client-a')).state, 'running')
  })

  it('has no «Browser» button in the top bar without the browser', async () => {
    const profile = await api.getProfile('scratch')
    renderUi(h(ProfileTopBar, { profileId: profile.id, profile, onTerminal: noop }))
    assert.equal(screen.queryByRole('button', { name: 'Browser' }), null)
    assert.ok(screen.getByRole('button', { name: /Terminal/ }))
  })

  it('hides «Install browser» and opens Guest image settings when no guest image is installed', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    window.location.hash = ''
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, imageOverride: null }))
    assert.ok(screen.getByText('Install a VM runtime first'))
    assert.equal(screen.queryByRole('button', { name: 'Install browser' }), null)
    await userClick(screen.getByRole('button', { name: 'Open Settings → Machines' }))
    assert.equal(window.location.hash, '#settings/machines')
  })

  it('explains missing browser layer when an image exists without browser.img', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    const image: ImageInfo = { id: 'img-1', kernel: 'Linux 6.12', built: '2026-01-01', sizeMib: 512, outdated: false, hasBrowser: false }
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, imageOverride: image }))
    assert.ok(screen.getByText('The VM runtime has no Browser component'))
    assert.equal(screen.queryByRole('button', { name: 'Install browser' }), null)
    assert.ok(screen.getByRole('button', { name: 'Open Settings → Machines' }))
  })

  it('explains outdated image when the installed image is for another version', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    const image: ImageInfo = { id: 'img-old', kernel: 'Linux 6.12', built: '2025-01-01', sizeMib: 512, outdated: true, hasBrowser: true }
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, imageOverride: image }))
    assert.ok(screen.getByText('Update the VM runtime first'))
    assert.equal(screen.queryByRole('button', { name: 'Install browser' }), null)
    assert.ok(screen.getByRole('button', { name: 'Open Settings → Machines' }))
  })

  it('shows a remote-server explanation with no install button for server profiles', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'onServer' }
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop }))
    assert.ok(screen.getByText('Browser is not available on a server'))
    assert.equal(screen.queryByRole('button', { name: 'Install browser' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Open Settings → Machines' }), null)
  })

  it('shows a loading state instead of flashing «Install a guest image first» while checking', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    let resolveImage: (value: ImageInfo | null) => void = () => {}
    const loadImage = () => new Promise<ImageInfo | null>(resolve => { resolveImage = resolve })
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, loadImage }))
    assert.ok(screen.getByText('Checking VM runtime…'))
    assert.equal(screen.queryByText('Install a VM runtime first'), null)
    assert.equal(screen.queryByRole('button', { name: 'Install browser' }), null)
    resolveImage(null)
    await waitFor(() => assert.ok(screen.getByText('Install a VM runtime first')))
  })

  it('shows FailureNote with Retry and Settings when checking the guest image fails', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    let calls = 0
    const loadImage = () => {
      calls += 1
      if (calls === 1) return Promise.reject(new Error('image store unreadable'))
      return Promise.resolve(null)
    }
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, loadImage }))
    await waitFor(() => assert.ok(screen.getByText('Could not check the VM runtime')))
    assert.ok(screen.getByRole('alert'))
    assert.equal(screen.queryByText('Install a VM runtime first'), null)
    assert.ok(screen.getByRole('button', { name: 'Open Settings → Machines' }))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    await waitFor(() => assert.ok(screen.getByText('Install a VM runtime first')))
    assert.equal(calls, 2)
  })

  it('allows installing when a running machine booted without browser but the current bootable image has it', async () => {
    const base = await api.setBrowserInstalled('client-a', false, false)
    assert.equal(base.state, 'running')
    const profile: ProfileDetail = { ...base, components: [], browserCap: 'noLayer' }
    const image: ImageInfo = { id: 'img-new', kernel: 'Linux 6.12', built: '2026-04-01', sizeMib: 512, outdated: false, hasBrowser: true }
    renderUi(h(BrowserNotInstalled, { profile, onChange: noop, imageOverride: image }))
    assert.equal(screen.queryByText('The VM runtime has no Browser component'), null)
    await userClick(screen.getByRole('button', { name: 'Install browser' }))
    await waitFor(() => assert.ok(screen.getByText('Restart the machine now?')))
    await userClick(screen.getByRole('button', { name: 'Later' }))
  })

  it('shows an inline 1-click VM runtime download banner in BrowserSection when browser is enabled but browserCap is noLayer', async () => {
    const base = await api.getProfile('client-a')
    const profile: ProfileDetail = { ...base, components: ['browser'], browserCap: 'noLayer' }
    const origDownload = api.imageDownload
    const origSettings = api.appSettings
    let started = 0
    api.appSettings = async () => ({
      ...(await origSettings()),
      image: { id: 'img-old', kernel: 'Linux 6.12', built: '2025-01-01', sizeMib: 512, outdated: true, hasBrowser: true },
    })
    api.imageDownload = async () => { started += 1 }
    try {
      renderUi(h(BrowserSection, { profile, onChange: noop }))
      await waitFor(() => assert.ok(screen.getByText('Update the VM runtime first')))
      await userClick(screen.getByRole('button', { name: 'Download VM runtime' }))
      await waitFor(() => assert.equal(started, 1))
    } finally {
      api.imageDownload = origDownload
      api.appSettings = origSettings
    }
  })
})
