/* TrayWindow: popup surface token, profiles load error state with Retry (no
   stuck skeleton when usage also fails), isolated startMachine error toast,
   compact ToastProvider without narrow-window bottom lift, Esc closing, and
   the kept-hidden window: its height told only when it changes, and a fresh
   menu (no focus left on a control) after hiding, and a reload when the
   interface language changes. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { render } from '@testing-library/react'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, type ProfileSummary, type ToolAsk } from '../src/shared/api.ts'
import { ToastProvider } from '../src/shared/ui/toast.tsx'
import { TooltipProvider } from '../src/shared/ui/tooltip.tsx'

let emitProfiles: ((profiles: ProfileSummary[]) => void) | null = null

const saved = {
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  usage: api.usage,
  trayFit: api.trayFit,
  trayClose: api.trayClose,
  trayOpenMain: api.trayOpenMain,
  trayOpenSettings: api.trayOpenSettings,
  trayQuit: api.trayQuit,
  startMachine: api.startMachine,
  onLanguage: api.onLanguage,
  toolAsks: api.toolAsks,
  onToolAsks: api.onToolAsks,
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

  it('closes the window on Esc, but not while text is being composed', async () => {
    let closes = 0
    api.listProfiles = async () => [sampleProfile()]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({ app: { cpu: 1, memory: 1 }, total: { cpu: 1, memory: 1 }, machines: {} })
    api.trayFit = async () => {}
    api.trayClose = async () => { closes += 1 }

    renderUi(h(TrayWindow))
    await act(async () => { fireEvent.keyDown(window, { key: 'Escape', isComposing: true }) })
    await act(async () => { fireEvent.keyDown(window, { key: 'Enter' }) })
    assert.equal(closes, 0)
    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.equal(closes, 1)
  })

  it('reloads when the interface language changes, so the kept page follows it', async () => {
    let language: (() => void) | null = null
    let unsubscribed = 0
    let reloads = 0
    api.listProfiles = async () => [sampleProfile()]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({ app: { cpu: 1, memory: 1 }, total: { cpu: 1, memory: 1 }, machines: {} })
    api.trayFit = async () => {}
    api.onLanguage = listener => { language = listener; return () => { unsubscribed += 1 } }

    const view = renderUi(h(TrayWindow, { reloadPage: () => { reloads += 1 } }))
    await waitFor(() => assert.ok(language))
    assert.equal(reloads, 0)
    await act(async () => { language?.() })
    assert.equal(reloads, 1)
    view.unmount()
    assert.equal(unsubscribed, 1)
  })

  it('tells its height, then again only when it changes, and drops focus when hidden', async () => {
    const told: number[] = []
    api.listProfiles = async () => [sampleProfile()]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({ app: { cpu: 1, memory: 1 }, total: { cpu: 1, memory: 1 }, machines: {} })
    api.trayFit = async height => { told.push(height) }
    let height = 180
    const measure = HTMLElement.prototype.getBoundingClientRect
    HTMLElement.prototype.getBoundingClientRect = () =>
      ({ x: 0, y: 0, top: 0, left: 0, width: 320, right: 320, height, bottom: height, toJSON: () => ({}) }) as DOMRect
    let hidden = false
    Object.defineProperty(document, 'hidden', { configurable: true, get: () => hidden })
    try {
      const { rerender } = renderUi(h(TrayWindow))
      await waitFor(() => assert.deepEqual(told, [180]))
      rerender(h(TooltipProvider, null, h(ToastProvider, null, h(TrayWindow))))
      assert.deepEqual(told, [180], 'the same height is not told again')
      height = 204
      rerender(h(TooltipProvider, null, h(ToastProvider, null, h(TrayWindow))))
      assert.deepEqual(told, [180, 204])

      const open = screen.getByRole('button', { name: 'Open anclav' })
      open.focus()
      assert.ok(document.activeElement === open)
      hidden = true
      await act(async () => { document.dispatchEvent(new Event('visibilitychange')) })
      assert.ok(document.activeElement !== open, 'focus left the control')
    } finally {
      HTMLElement.prototype.getBoundingClientRect = measure
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => false })
    }
  })

  it('shows a pending tool request banner that opens the main window and clears when answered', async () => {
    let pushAsks: ((asks: ToolAsk[]) => void) | null = null
    let openedMain = 0
    api.listProfiles = async () => [sampleProfile()]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({ app: { cpu: 1, memory: 1 }, total: { cpu: 1, memory: 1 }, machines: {} })
    api.trayFit = async () => {}
    api.trayOpenMain = async () => { openedMain += 1 }
    api.toolAsks = async () => [
      { id: 'ask-1', profileId: 'work', kind: 'run', toolId: 'apple/xcodebuild', toolName: 'xcodebuild', askedAt: 1, waitsFor: 120 },
      { id: 'ask-2', profileId: 'work', kind: 'run', toolId: 'rust/cargo', toolName: 'cargo', askedAt: 2, waitsFor: 120 },
    ]
    api.onToolAsks = listener => { pushAsks = listener; return () => { if (pushAsks === listener) pushAsks = null } }

    renderUi(h(TrayWindow))
    const banner = await screen.findByRole('button', { name: /Tool request: xcodebuild/ })
    assert.ok(banner.textContent?.includes('+1'))
    assert.ok(banner.textContent?.includes('Open'))

    await userClick(banner)
    assert.equal(openedMain, 1)

    await act(async () => { pushAsks?.([]) })
    await waitFor(() => assert.equal(screen.queryByRole('button', { name: /Tool request:/ }), null))
  })
})
