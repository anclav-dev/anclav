/* TrayWindow: popup surface token, profiles load error state with Retry (no
   stuck skeleton when usage also fails), isolated startMachine error toast,
   and compact ToastProvider without narrow-window bottom lift. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { render } from '@testing-library/react'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, type ProfileSummary } from '../src/shared/api.ts'
import { ToastProvider } from '../src/shared/ui/toast.tsx'
import { TooltipProvider } from '../src/shared/ui/tooltip.tsx'

let emitProfiles: ((profiles: ProfileSummary[]) => void) | null = null

const saved = {
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  usage: api.usage,
  trayFit: api.trayFit,
  trayOpenMain: api.trayOpenMain,
  trayOpenSettings: api.trayOpenSettings,
  trayQuit: api.trayQuit,
  startMachine: api.startMachine,
}

afterEach(() => {
  Object.assign(api, saved)
})

function sampleProfile(overrides: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'host', cores: 2, memoryMib: 2048 },
    projects: 0,
    browserCap: 'ready',
    ...overrides,
  }
}

describe('TrayWindow', () => {
  it('renders an error alert with Retry and no skeleton when listProfiles and usage fail, then recovers on Retry', async () => {
    let attempt = 0
    api.listProfiles = async () => {
      attempt += 1
      if (attempt === 1) throw new Error('core daemon unreachable')
      return [sampleProfile()]
    }
    api.onProfiles = listener => {
      emitProfiles = listener
      return () => { if (emitProfiles === listener) emitProfiles = null }
    }
    api.onMachineError = () => () => {}
    api.usage = async () => {
      if (attempt <= 1) throw new Error('usage unavailable')
      return {
        app: { cpu: 1, memory: 64 * 1024 * 1024 },
        total: { cpu: 1, memory: 64 * 1024 * 1024 },
        machines: {},
      }
    }
    api.trayFit = async () => {}

    const { container } = renderUi(h(TrayWindow))

    const surface = container.firstElementChild
    assert.ok(surface?.className.includes('popup-surface'), 'tray window uses popup-surface token')

    await waitFor(() => assert.ok(screen.getByRole('alert')))
    assert.ok(screen.getByText("Couldn't load profiles"))
    assert.ok(screen.getByText('core daemon unreachable'))
    assert.equal(container.querySelector('[data-slot="skeleton"]'), null, 'no stuck skeleton in error state')

    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.ok(await screen.findByText('Work'))
    assert.equal(screen.queryByRole('alert'), null)
  })

  it('surfaces startMachine failures through compact ToastProvider without bottom lift', async () => {
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      total: { cpu: 1, memory: 64 * 1024 * 1024 },
      machines: {},
    })
    api.trayFit = async () => {}
    api.startMachine = async () => { throw new Error('guest image missing') }

    render(h(TooltipProvider, null, h(ToastProvider, { compact: true }, h(TrayWindow))))

    assert.ok(emitProfiles, 'profiles-store registered onProfiles listener')
    await act(async () => {
      emitProfiles!([sampleProfile({ id: 'isolated', name: 'Isolated' })])
    })

    const startButton = await screen.findByRole('button', { name: 'Start' })
    await userClick(startButton)

    await waitFor(() => assert.ok(screen.getByText('guest image missing')))
    const viewport = document.querySelector('[data-slot="toast-viewport"]')
    assert.ok(viewport, 'toast viewport is mounted')
    assert.equal(viewport.className.includes('--toast-lift:10rem'), false, 'compact tray toast omits 10rem bottom lift')
    assert.ok(viewport.className.includes('--toast-inset:--spacing(2)'), 'compact tray toast uses compact inset')
  })

  it('wires Open anclav, Settings, Quit, and Quit & stop machines footer actions', async () => {
    const calls: string[] = []
    api.listProfiles = async () => [sampleProfile({ state: 'running' })]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      total: { cpu: 5, memory: 512 * 1024 * 1024 },
      machines: { work: { cpu: 4, memory: 448 * 1024 * 1024 } },
    })
    api.trayFit = async () => {}
    api.trayOpenMain = async () => { calls.push('main') }
    api.trayOpenSettings = async () => { calls.push('settings') }
    api.trayQuit = async stop => { calls.push(stop ? 'quit-stop' : 'quit') }

    renderUi(h(TrayWindow))
    await userClick(screen.getByRole('button', { name: 'Open anclav' }))
    await userClick(screen.getByRole('button', { name: 'Settings' }))
    await userClick(screen.getByRole('button', { name: 'Quit' }))
    await userClick(screen.getByRole('button', { name: 'Quit & stop machines' }))

    assert.deepEqual(calls, ['main', 'settings', 'quit', 'quit-stop'])
    assert.ok(screen.getByRole('button', { name: 'Stopping machines…' }).hasAttribute('disabled'))
  })
})
