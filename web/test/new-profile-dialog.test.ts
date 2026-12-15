/* «New profile» dialog (`features/profiles/NewProfileDialog.tsx`):
   - no autoFocus on open; optional name with auto-generated short name
   - 3 flagship presets (`AI Agent` [default], `Private Browser`, `Clean Linux`),
     user templates, Browser OS vs Match this VM reconciliation
   - compact collapsible Hardware & Modules rows; clean terminology (`Isolated Browser`, `Device Identity`) */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import {
  DRAWN_A, DRAWN_B, pickOption, restoreNewProfileApi, setupNewProfileDefaults,
} from './new-profile-fixtures.ts'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import {
  api, type BrowserChange, type ProfileSummary, type ProfileTemplateView, type Resources,
} from '../src/shared/api.ts'

afterEach(restoreNewProfileApi)

describe('NewProfileDialog', () => {
  it('opens on AI Agent preset with collapsed Modules summary and creates without focusing Name', async () => {
    setupNewProfileDefaults()
    let submitted: {
      name: string
      personaEnabled: boolean | undefined
      agentsEnabled: boolean | undefined
      vaultEnabled: boolean | undefined
      resources: Resources
    } | null = null
    let browserInstalled = false
    api.createProfile = async (
      name, _device, resources, exit, _server, _folder, _encrypted, personaEnabled, agentsEnabled, _wg, vaultEnabled,
    ) => {
      submitted = { name, personaEnabled, agentsEnabled, vaultEnabled, resources }
      return {
        id: 'gen-1', name, state: 'stopped', exit,
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
        projects: 0, browserCap: 'notInstalled', personaEnabled: Boolean(personaEnabled), agentsEnabled: agentsEnabled !== false,
      } as ProfileSummary
    }
    api.setBrowserInstalled = async (_id, on) => { browserInstalled = on; return {} as Awaited<ReturnType<typeof api.setBrowserInstalled>> }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })

    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup?.classList.contains('max-w-dialog-lg'), 'NewProfileDialog uses spacious lg width')
    assert.equal(screen.queryByRole('combobox', { name: 'Location' }), null, 'hides Location select when no servers exist')
    assert.equal(screen.queryByRole('button', { name: 'Add server' }), null, 'hides Add server footer link when no servers exist')
    const nameInput = screen.getByRole('textbox', { name: 'Name' }) as HTMLInputElement
    assert.equal(document.activeElement === nameInput, false, 'Name input must not autoFocus on dialog open')
    assert.match(nameInput.placeholder, /^[a-z]+-[a-z]+$/)

    assert.equal(screen.getByRole('button', { name: 'AI Agent' }).getAttribute('aria-pressed'), 'true')
    assert.equal(screen.queryByRole('group', { name: 'AI harnesses' }), null)
    assert.ok(screen.getByText('AI Agents · Isolated Browser'))
    assert.equal(screen.queryByRole('switch', { name: 'AI Agents' }), null, 'raw module switches stay collapsed by default')

    await userClick(screen.getByRole('button', { name: 'Customize modules' }))
    assert.equal(screen.getByRole('switch', { name: 'AI Agents' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText('For OAuth login and web in the same network'))
    assert.equal(screen.getByRole('switch', { name: 'Device Identity' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Vault' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Encrypt environment' }).getAttribute('aria-checked'), 'false')

    const createBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    assert.equal(createBtn.disabled, false, 'Create & Start is active once defaults load')
    await userClick(createBtn)
    await waitFor(() => assert.equal(createdId, 'gen-1'))
    assert.equal(submitted!.name, nameInput.placeholder)
    assert.equal(submitted!.agentsEnabled, true)
    assert.equal(submitted!.personaEnabled, false)
    assert.equal(submitted!.vaultEnabled, false)
    assert.equal(browserInstalled, true)
    assert.deepEqual(submitted!.resources, { cores: 4, memoryMib: 4096, diskMib: 65536 })
  })

  it('applies Private Browser & Clean Linux presets, templates, collapsible hardware, and resolves Browser OS vs Match this VM cleanly', async () => {
    let draws = 0
    setupNewProfileDefaults()
    api.drawDevice = async () => (draws++ === 0 ? DRAWN_A : DRAWN_B)

    const templates: ProfileTemplateView[] = []
    api.listTemplates = async () => [...templates]
    api.saveTemplate = async input => {
      const savedTpl: ProfileTemplateView = {
        id: 'tpl-1', name: input.name, encrypted: input.encrypted, exitKind: input.exitKind,
        savedProxyId: input.savedProxyId ?? undefined, resources: input.resources,
        browserEnabled: input.browserEnabled, browserOs: input.browserOs ?? undefined,
        browserMatchDevice: input.browserMatchDevice, personaEnabled: input.personaEnabled,
        agentsEnabled: input.agentsEnabled, vaultEnabled: input.vaultEnabled,
      }
      templates.push(savedTpl)
      return savedTpl
    }
    api.deleteTemplate = async id => {
      const idx = templates.findIndex(t => t.id === id)
      if (idx >= 0) templates.splice(idx, 1)
    }

    const order: string[] = []
    let browserChange: BrowserChange | null = null
    let createdPersona: boolean | undefined
    let createdAgents: boolean | undefined
    let createdVault: boolean | undefined
    api.createProfile = async (
      name, _device, resources, exit, _server, _folder, _encrypted, personaEnabled, agentsEnabled, _wg, vaultEnabled,
    ) => {
      createdPersona = personaEnabled
      createdAgents = agentsEnabled
      createdVault = vaultEnabled
      order.push('createProfile')
      return {
        id: 'anti-1', name, state: 'stopped', exit,
        hardware: { cpu: 'Neoverse-N1', cores: resources.cores, memoryMib: resources.memoryMib },
        projects: 0, browserCap: 'notInstalled', personaEnabled, agentsEnabled, vaultEnabled,
      } as ProfileSummary
    }
    api.setBrowserInstalled = async (_id, on) => { order.push(`setBrowserInstalled:${on}`); return {} as Awaited<ReturnType<typeof api.setBrowserInstalled>> }
    api.matchBrowserDevice = async () => { order.push('matchBrowserDevice'); return {} as Awaited<ReturnType<typeof api.matchBrowserDevice>> }
    api.changeBrowser = async (_id, change) => { browserChange = change; order.push(`changeBrowser:${change.setting}`); return {} as Awaited<ReturnType<typeof api.changeBrowser>> }

    let createdId = ''
    await act(async () => {
      renderUi(h(NewProfileDialog, { open: true, onOpenChange: () => {}, onCreated: id => { createdId = id } }))
    })
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    await userClick(screen.getByRole('button', { name: 'Private Browser' }))
    assert.ok(screen.getByText('Isolated Browser · Device Identity · Vault'))

    await userClick(screen.getByRole('button', { name: 'Customize modules' }))
    assert.equal(screen.getByRole('switch', { name: 'AI Agents' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Match this VM' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Device Identity' }).getAttribute('aria-checked'), 'true')
    assert.equal(screen.getByRole('switch', { name: 'Vault' }).getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText('sam@debian-4f1c'))

    await userClick(screen.getByRole('button', { name: 'Windows' }))
    assert.equal(screen.getByRole('switch', { name: 'Match this VM' }).getAttribute('aria-checked'), 'false', 'picking non-Linux OS turns off Match this VM')
    await userClick(screen.getByRole('button', { name: 'Draw again' }))
    assert.ok(await screen.findByText('admin@vm-9b2e'))

    await userClick(screen.getByRole('button', { name: 'Customize' }))
    await pickOption('Memory', '8 GB')
    assert.ok(screen.getByText('8 GB · 4 cores · 64 GB'))

    await userClick(screen.getByRole('button', { name: 'Templates' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Save template' }))
    fireEvent.change(screen.getByRole('textbox', { name: 'Template name' }), { target: { value: 'EU Win' } })
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.equal(screen.queryByRole('textbox', { name: 'Template name' }), null))

    await userClick(screen.getByRole('button', { name: 'Clean Linux' }))
    assert.equal(screen.getByRole('switch', { name: 'AI Agents' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Isolated Browser' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Device Identity' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Vault' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.queryByText('admin@vm-9b2e'), null)

    await userClick(screen.getByRole('button', { name: 'Templates' }))
    await userClick(await screen.findByRole('menuitem', { name: 'EU Win' }))
    assert.equal(screen.getByRole('switch', { name: 'AI Agents' }).getAttribute('aria-checked'), 'false')
    assert.equal(screen.getByRole('switch', { name: 'Device Identity' }).getAttribute('aria-checked'), 'true')
    assert.ok(screen.getByText('8 GB · 4 cores · 64 GB'))

    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(createdId, 'anti-1'))
    assert.equal(createdPersona, true)
    assert.equal(createdAgents, false)
    assert.equal(createdVault, true)
    assert.deepEqual(browserChange, { setting: 'os', value: { custom: 'windows' } })
    assert.deepEqual(order, [
      'createProfile',
      'setBrowserInstalled:true',
      'changeBrowser:os',
    ], 'picking Windows auto-disables Match this VM so matchBrowserDevice does not conflict')
  })
})
