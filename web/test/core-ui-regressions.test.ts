/* Regression tests for core UI interactions, dialogs, and tray controls. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import { BrowserAgentBar } from '../src/features/browser/BrowserAgentBar.tsx'
import { BrowserVaultPopover } from '../src/features/browser/BrowserVaultPopover.tsx'
import { ExportProfileDialog } from '../src/features/bundle/ExportProfileDialog.tsx'
import { FileExplorer } from '../src/features/files/FileExplorer.tsx'
import { FilePane } from '../src/features/files/FilePane.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, type AgentBrowserStatus, type ProfileSummary } from '../src/shared/api.ts'
import { isMacPlatform } from '../src/shared/lib/keybindings.ts'

const saved = {
  browserAgentStatus: api.browserAgentStatus,
  browserAgentStop: api.browserAgentStop,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  listProfiles: api.listProfiles,
  usage: api.usage,
  trayFit: api.trayFit,
  trayQuit: api.trayQuit,
  listVaultEntries: api.listVaultEntries,
  profileBundleInfo: api.profileBundleInfo,
  chooseExportBundlePath: api.chooseExportBundlePath,
  exportProfileBundle: api.exportProfileBundle,
}

afterEach(() => { Object.assign(api, saved) })

function KeysProbe({ events }: { events: string[] }) {
  useAppKeys({
    profile: 'client-a',
    onToggleSidebar: () => events.push('sidebar.toggle'),
    onSettings: () => events.push('settings.open'),
    onProfile: id => events.push(`profile:${id}`),
    onNewProfile: () => events.push('profile.new'),
    onSwitcher: () => events.push('switcher.open'),
  })
  return null
}

describe('Core UI regressions', () => {
  it('blocks useAppKeys hotkeys while an open dialog or alert-dialog popup exists', async () => {
    const events: string[] = []
    renderUi(h(KeysProbe, { events }))
    const mac = isMacPlatform()
    const mod = mac ? { metaKey: true, ctrlKey: false } : { metaKey: false, ctrlKey: true }

    const popup = document.body.appendChild(document.createElement('div'))
    popup.setAttribute('data-slot', 'dialog-popup')
    try {
      await act(async () => {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ...mod, bubbles: true, cancelable: true }))
      })
      assert.deepEqual(events, [], 'open modal suppresses global shortcut')

      popup.setAttribute('data-closed', '')
      await act(async () => {
        window.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ...mod, bubbles: true, cancelable: true }))
      })
      assert.deepEqual(events, ['switcher.open'], 'closed modal no longer blocks global shortcut')
    } finally {
      popup.remove()
    }
  })

  it('prevents stale BrowserAgentBar polls from overwriting Stop state', async () => {
    let resolveStalePoll!: (s: AgentBrowserStatus) => void
    let pollCalls = 0
    api.onProfiles = () => () => {}
    api.browserAgentStatus = () => {
      pollCalls += 1
      if (pollCalls === 1) return Promise.resolve({ enabled: true, active: true, paused: false })
      return new Promise<AgentBrowserStatus>(resolve => { resolveStalePoll = resolve })
    }
    api.browserAgentStop = async () => ({ enabled: true, active: false, paused: true })

    let triggerProfiles = () => {}
    api.onProfiles = listener => { triggerProfiles = () => listener([]); return () => {} }

    renderUi(h(BrowserAgentBar, { profileId: 'agent-race' }))
    const stopBtn = await screen.findByRole('button', { name: 'Stop agent' })

    // Trigger an overlapping poll, then click Stop before the poll resolves.
    await act(async () => { triggerProfiles() })
    await waitFor(() => assert.equal(pollCalls, 2))
    await userClick(stopBtn)
    assert.ok(await screen.findByText('Agent paused'))

    // Now the stale poll resolves with paused=false: it must be ignored.
    await act(async () => { resolveStalePoll({ enabled: true, active: true, paused: false }) })
    assert.ok(screen.getByText('Agent paused'))
    assert.equal(screen.queryByText('Stop agent'), null)
  })

  it('shows transitioning loading state in FileExplorer and FilePane without Start button', () => {
    const v1 = renderUi(h(FileExplorer, {
      profileId: 'p1', running: false, state: 'starting',
      onStart: () => {}, onOpenFile: () => {}, onFileMoved: () => {},
    }))
    assert.ok(screen.getByText('Starting…'))
    assert.equal(screen.queryByText('Machine is stopped'), null)
    assert.equal(screen.queryByRole('button', { name: 'Start' }), null)
    v1.unmount()

    const v2 = renderUi(h(FilePane, {
      profileId: 'p1', path: '/tmp/a.txt', running: false, state: 'stopping',
      controls: { focused: true, onFocus: () => {}, toolbar: null },
      onStart: () => {}, onReveal: () => {},
    }))
    assert.ok(screen.getByText('Stopping'))
    assert.equal(screen.queryByRole('button', { name: 'Start' }), null)
    v2.unmount()
  })

  it('recovers TrayWindow stoppingAll state and shows error toast when trayQuit(true) rejects', async () => {
    const sample: ProfileSummary = {
      id: 'w', name: 'Work', state: 'running', exit: 'none',
      hardware: { cpu: 'host', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'ready',
    }
    api.listProfiles = async () => [sample]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.usage = async () => ({ app: { cpu: 1, memory: 1 }, total: { cpu: 1, memory: 1 }, machines: {} })
    api.trayFit = async () => {}
    api.trayQuit = async () => { throw new Error('stop failed') }

    renderUi(h(TrayWindow))
    const btn = await screen.findByRole('button', { name: 'Quit & stop machines' })
    await userClick(btn)
    await waitFor(() => assert.ok(screen.getByText('stop failed')))
    const restored = screen.getByRole('button', { name: 'Quit & stop machines' })
    assert.equal(restored.hasAttribute('disabled'), false)
  })

  it('renders distinct error state with Retry in BrowserVaultPopover without empty-vault copy', async () => {
    let calls = 0
    api.listVaultEntries = async () => {
      calls += 1
      if (calls === 1) throw new Error('Vault is locked')
      return []
    }
    renderUi(h(BrowserVaultPopover, { profileId: 'p-vault' }))
    await userClick(screen.getByRole('button', { name: 'Vault' }))
    assert.ok(await screen.findByText('Vault is locked'))
    assert.equal(screen.queryByText('No vault entries for this profile yet.'), null)
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    assert.ok(await screen.findByText('No vault entries for this profile yet.'))
  })

  it('shows Retry on ExportProfileDialog profileBundleInfo error and disables checkboxes while busy', async () => {
    let infoCalls = 0
    api.profileBundleInfo = async () => {
      infoCalls += 1
      if (infoCalls === 1) throw new Error('disk probe failed')
      return {
        isLocal: true, encrypted: false, diskExists: true, diskAllocatedBytes: 1024, diskLogicalBytes: 2048,
        maxDiskBytes: 4096, diskArch: 'aarch64', userDataAvailable: true, browserRunning: false, hasSecrets: true,
        suggestedFileName: 'p-exp.anclav',
      }
    }
    let resolvePick!: (v: null) => void
    api.chooseExportBundlePath = () => new Promise(resolve => { resolvePick = resolve })

    const stopped = { id: 'p-exp', name: 'Exp', state: 'stopped' as const, location: 'local' as const, encrypted: false }
    renderUi(h(ExportProfileDialog, { open: true, profile: stopped, onOpenChange: () => {} }))
    assert.ok(await screen.findByText('disk probe failed'))
    await userClick(screen.getByRole('button', { name: 'Retry' }))
    await waitFor(() => assert.equal(infoCalls, 2))

    const inputs = document.querySelectorAll<HTMLInputElement>('input[type="password"]')
    fireEvent.change(inputs[0], { target: { value: 'strong-passphrase' } })
    fireEvent.change(inputs[1], { target: { value: 'strong-passphrase' } })
    await userClick(screen.getByRole('button', { name: 'Choose location & export' }))

    const boxes = screen.getAllByRole('checkbox')
    assert.ok(boxes.length >= 2)
    for (const box of boxes) {
      assert.ok(box.hasAttribute('disabled') || box.getAttribute('aria-disabled') === 'true')
    }
    const radios = screen.getAllByRole('radio')
    assert.equal(radios.length, 3)
    for (const radio of radios) {
      assert.ok(radio.hasAttribute('disabled') || radio.getAttribute('aria-disabled') === 'true')
    }
    await act(async () => { resolvePick(null) })
  })
})
