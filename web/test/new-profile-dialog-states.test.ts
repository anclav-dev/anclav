/* «New profile» dialog state & guard tests (`features/profiles/NewProfileDialog.tsx`):
   - missing/outdated guest image Finish setup notice and accurate copy
   - browser-layer guard on local & server; secret cleanup on close; server gocryptfs gate
   - pending preset reconciliation while appSettings resolves; footer Add server link */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import {
  pickOption, restoreNewProfileApi, sampleServer, SETTINGS_WITH_BROWSER, setupNewProfileDefaults,
} from './new-profile-fixtures.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { api, type AppSettings, type ProfileSummary } from '../src/shared/api.ts'

afterEach(restoreNewProfileApi)

describe('NewProfileDialog states and guards', () => {
  it('distinguishes missing/outdated guest image with Finish setup notice and accurate copy', async () => {
    setupNewProfileDefaults()
    api.appSettings = async () => ({ ...SETTINGS_WITH_BROWSER, image: null })
    api.createProfile = async (name, _device, resources, exit) => ({
      id: 'no-img-1', name, state: 'stopped', exit,
      hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
      projects: 0, browserCap: 'notInstalled', personaEnabled: true, agentsEnabled: true,
    }) as ProfileSummary

    let setupOpened = 0
    let closed = 0
    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, {
        open: true,
        onOpenChange: open => { if (!open) closed += 1 },
        onCreated: id => { createdId = id },
        onSetupImage: () => { setupOpened += 1 },
      }))
    })

    assert.ok(await screen.findByText('No VM runtime installed yet. Finish setup before starting a machine.'))
    assert.ok(screen.getByText('Install a VM runtime first'))
    assert.equal(screen.queryByText('The VM runtime has no Browser component'), null)

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'no-img-1'))

    // Clicking Finish setup closes the dialog and invokes onSetupImage.
    await act(async () => {
      renderUi(h(NewProfileDialog, {
        open: true,
        onOpenChange: open => { if (!open) closed += 1 },
        onCreated: () => {},
        onSetupImage: () => { setupOpened += 1 },
      }))
    })
    await userClick(await screen.findByRole('button', { name: 'Finish setup' }))
    assert.equal(setupOpened, 1)
    assert.ok(closed >= 2)
  })

  it('disables Private Browser and keeps AI Agent active without browser when guest image has no browser layer', async () => {
    setupNewProfileDefaults()
    api.listServers = async () => [sampleServer('srv-1', 'Box One', false)]
    api.appSettings = async () => ({
      ...SETTINGS_WITH_BROWSER,
      image: { ...SETTINGS_WITH_BROWSER.image!, hasBrowser: false },
    })

    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    assert.equal(screen.getByRole('button', { name: 'AI Agent' }).getAttribute('aria-pressed'), 'true')
    assert.equal((screen.getByRole('button', { name: 'Private Browser' }) as HTMLButtonElement).disabled, true)
    assert.ok(screen.getByText('AI Agents'))

    await userClick(screen.getByRole('button', { name: 'Customize modules' }))
    assert.equal(screen.getByRole('switch', { name: 'Browser' }).getAttribute('aria-disabled'), 'true')

    await pickOption('Location', 'Server')
    assert.equal(screen.getByRole('switch', { name: 'Browser' }).getAttribute('aria-disabled'), 'true')
  })

  it('clears pasted proxy secret on cancel/reopen and gates server gocryptfs accurately', async () => {
    const cryptServer = sampleServer('srv-crypt', 'Crypt Box', true)
    const plainServer = sampleServer('srv-plain', 'Plain Box', false)
    setupNewProfileDefaults()
    api.listServers = async () => [cryptServer, plainServer]

    let createdCall: { server: string | null; encrypted: boolean | undefined } | null = null
    api.createProfile = async (name, _device, resources, exit, server, _folder, encrypted) => {
      createdCall = { server, encrypted }
      return {
        id: 'remote-enc', name, state: 'stopped', exit,
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
        projects: 0, browserCap: 'onServer',
      } as ProfileSummary
    }

    let createdId = ''
    const view = renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    await pickOption('Proxy', 'Add new…')
    const pasteInput = screen.getByLabelText('Paste a proxy line') as HTMLInputElement
    fireEvent.change(pasteInput, { target: { value: 'socks5://u:topsecret@1.2.3.4:1080' } })
    assert.equal(pasteInput.value, 'socks5://u:topsecret@1.2.3.4:1080')

    await act(async () => {
      view.rerender(h(NewProfileDialog, { open: false, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    await act(async () => {
      view.rerender(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    assert.equal(screen.queryByLabelText('Paste a proxy line'), null)
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    await pickOption('Proxy', 'Add new…')
    assert.equal((screen.getByLabelText('Paste a proxy line') as HTMLInputElement).value, '')
    await pickOption('Network', 'Offline')

    const localEncSwitch = screen.getByRole('switch', { name: 'Encrypt environment' })
    assert.equal(localEncSwitch.getAttribute('aria-checked'), 'false')
    await userClick(localEncSwitch)
    assert.equal(localEncSwitch.getAttribute('aria-checked'), 'true')

    await pickOption('Location', 'Server')
    assert.ok(await screen.findByText('Runs around the clock on this server.'))
    assert.equal((await screen.findByRole('switch', { name: 'Encrypt environment' })).getAttribute('aria-checked'), 'true')
    await pickOption('Server', 'Plain Box')
    await waitFor(() => {
      const sw = screen.getByRole('switch', { name: 'Encrypt environment' })
      assert.equal(sw.getAttribute('aria-disabled'), 'true')
      assert.equal(sw.getAttribute('aria-checked'), 'false')
    })
    assert.ok(screen.getByText('Requires gocryptfs on this server.'))
    await pickOption('Server', 'Crypt Box')
    const restored = await screen.findByRole('switch', { name: 'Encrypt environment' })
    assert.equal(restored.getAttribute('aria-disabled'), null)
    assert.equal(restored.getAttribute('aria-checked'), 'false')
    await userClick(restored)
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'remote-enc'))
    assert.deepEqual(createdCall, { server: 'srv-crypt', encrypted: true })
  })

  it('reconciles a pending Private Browser preset once appSettings resolves with browser layer', async () => {
    setupNewProfileDefaults()
    let resolveSettings: (value: AppSettings) => void = () => {}
    api.appSettings = () => new Promise<AppSettings>(resolve => { resolveSettings = resolve })

    let createCalls = 0
    let saveCalls = 0
    let browserInstalled = false
    api.saveTemplate = async () => { saveCalls += 1; throw new Error('unexpected saveTemplate while pending') }
    api.createProfile = async (name, _device, resources, exit) => {
      createCalls += 1
      return {
        id: 'race-1', name, state: 'stopped', exit, projects: 0, browserCap: 'notInstalled', personaEnabled: true,
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
      }
    }
    api.setBrowserInstalled = async (_id, on) => { browserInstalled = on; return {} as Awaited<ReturnType<typeof api.setBrowserInstalled>> }
    api.matchBrowserDevice = async () => ({} as Awaited<ReturnType<typeof api.matchBrowserDevice>>)

    let createdId = ''
    await act(async () => { renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } })) })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    const presetBtn = screen.getByRole('button', { name: 'Private Browser' })
    await userClick(presetBtn)
    assert.equal(presetBtn.getAttribute('aria-pressed'), 'true')
    assert.equal((screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement).disabled, true)
    await act(async () => { fireEvent.keyDown(screen.getByRole('textbox', { name: 'Name' }), { key: 'Enter' }) })
    assert.equal(createCalls, 0, 'Enter in Name input must not create while browser layer is pending')
    await userClick(screen.getByRole('button', { name: 'Templates' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Save template' }))
    fireEvent.change(screen.getByRole('textbox', { name: 'Template name' }), { target: { value: 'Pending' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))
    assert.ok(await screen.findByText('Still loading device defaults.'))
    assert.equal(saveCalls, 0, 'saveTemplate must not save while browser layer is pending')

    await act(async () => { resolveSettings(SETTINGS_WITH_BROWSER) })
    await userClick(screen.getByRole('button', { name: 'Customize modules' }))
    await waitFor(() => assert.equal(screen.getByRole('switch', { name: 'Browser' }).getAttribute('aria-checked'), 'true'))
    assert.equal(presetBtn.getAttribute('aria-pressed'), 'true')

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'race-1'))
    assert.equal(createCalls, 1)
    assert.equal(browserInstalled, true)
  })

  it('hides Add server [Beta] from the footer when no remote servers are configured', async () => {
    setupNewProfileDefaults()
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: () => {} }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    assert.equal(screen.queryByRole('button', { name: 'Add server' }), null)
    assert.equal(screen.queryByText('Beta'), null)
  })
})
