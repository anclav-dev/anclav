/* Recovery key backup/restore dialogs in Settings → Secrets & Privacy and
   Panic Lock All across Settings, TrayWindow, and ⌘K ProfileSwitcher. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileSwitcher } from '../src/app/ProfileSwitcher.tsx'
import { SecretsSettings } from '../src/features/settings/components/SecretsSections.tsx'
import { PrivacySettings } from '../src/features/settings/components/SystemSections.tsx'
import { TrayWindow } from '../src/features/tray/TrayWindow.tsx'
import { api, CoreError, type MasterKeyBackend, type ProfileSummary, type SecretStoreView } from '../src/shared/api.ts'

let emitProfiles: ((list: ProfileSummary[]) => void) | null = null

const saved = {
  secretStore: api.secretStore,
  setMasterKeyBackend: api.setMasterKeyBackend,
  exportVaultRecoveryKey: api.exportVaultRecoveryKey,
  copyVaultRecoveryKey: api.copyVaultRecoveryKey,
  restoreVaultRecoveryKey: api.restoreVaultRecoveryKey,
  panicLockAll: api.panicLockAll,
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  listFolders: api.listFolders,
  onFolders: api.onFolders,
  usage: api.usage,
  trayFit: api.trayFit,
  trayQuit: api.trayQuit,
}

afterEach(() => {
  Object.assign(api, saved)
})

function storeView(
  kind: 'keychain' | '1password' | 'bitwarden',
  masterKeyBackend?: MasterKeyBackend,
): SecretStoreView {
  return {
    chosen: { kind, onepasswordVault: 'anclav', bitwardenFolder: 'anclav', bitwardenCollection: null },
    stores: [
      { kind: 'keychain', version: null, state: 'ready' },
      { kind: '1password', version: '2.30.0', state: 'ready' },
      { kind: 'bitwarden', version: '2024.9.0', state: 'ready' },
    ],
    ...(masterKeyBackend ? { masterKeyBackend } : {}),
  }
}

function sampleProfile(overrides: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id: 'work',
    name: 'Work',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'host', cores: 2, memoryMib: 2048 },
    projects: 0,
    browserCap: 'ready',
    location: 'local',
    ...overrides,
  }
}

describe('Vault recovery key backup and restore', () => {
  it('shows masked recovery key modal with Reveal and 30s Copy only when Keychain is active', async () => {
    const sampleKey = 'ANCL-12345-ABCDE-67890-FGHJK-MNPQR-STVWX-YZ012-34567-89ABC-DEFGH-JKMNP'
    let copied = 0
    api.secretStore = async () => storeView('keychain')
    api.exportVaultRecoveryKey = async () => sampleKey
    api.copyVaultRecoveryKey = async () => { copied += 1 }

    renderUi(h(SecretsSettings))
    const showBtn = await screen.findByRole('button', { name: 'Show recovery key…' })
    await userClick(showBtn)

    assert.ok(screen.getByText('Store this key offline. Anyone with it and your Secret Store file can read your saved secrets.'))
    assert.equal(screen.queryByText(sampleKey), null, 'masked by default')

    await userClick(screen.getByRole('button', { name: 'Reveal' }))
    assert.ok(await screen.findByText(sampleKey))

    await userClick(screen.getByRole('button', { name: 'Copy' }))
    await waitFor(() => assert.equal(copied, 1))
    assert.ok(await screen.findByText('Copied (clears in 30s)'))

    await userClick(screen.getByRole('button', { name: 'Hide' }))
    assert.equal(screen.queryByText(sampleKey), null)
  })

  it('hides the recovery key row when using an external password manager', async () => {
    api.secretStore = async () => storeView('1password')
    renderUi(h(SecretsSettings))
    await screen.findByText('1Password: Ready')
    assert.equal(screen.queryByRole('button', { name: 'Show recovery key…' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Restore from recovery key…' }), null)
  })

  it('validates and restores a recovery key in the restore modal', async () => {
    const submitted: string[] = []
    api.secretStore = async () => storeView('keychain')
    api.restoreVaultRecoveryKey = async key => {
      submitted.push(key)
      if (key === 'BAD-KEY') {
        throw new CoreError({ kind: 'invalid', code: 'recoveryKey', params: { why: 'vaultMismatch' } })
      }
    }

    renderUi(h(SecretsSettings))
    await userClick(await screen.findByRole('button', { name: 'Restore from recovery key…' }))

    const field = screen.getByPlaceholderText('ANCL-XXXXX-XXXXX-…')
    assert.equal(field.getAttribute('spellcheck'), 'false')

    await act(async () => { fireEvent.change(field, { target: { value: 'BAD-KEY' } }) })
    await userClick(screen.getByRole('button', { name: 'Restore key' }))
    assert.ok(await screen.findByText('This recovery key does not match this data directory’s Secret Store.'))

    await act(async () => { fireEvent.change(field, { target: { value: 'ANCL-GOOD-KEY' } }) })
    await userClick(screen.getByRole('button', { name: 'Restore key' }))
    assert.ok(await screen.findByText(/Recovery key verified and saved to (macOS Keychain|the local Secret Store)/))
    assert.deepEqual(submitted, ['BAD-KEY', 'ANCL-GOOD-KEY'])
  })

  it('ignores a stale reveal response when ShowRecoveryKeyDialog closes mid-request', async () => {
    const staleKey = 'ANCL-STALE-KEY00-00000-00000-00000-00000-00000-00000-00000-00000-00000'
    let resolveExport: ((value: string) => void) | null = null
    let calls = 0
    api.secretStore = async () => storeView('keychain')
    api.exportVaultRecoveryKey = () => new Promise<string>(resolve => {
      calls += 1
      resolveExport = resolve
    })

    renderUi(h(SecretsSettings))
    await userClick(await screen.findByRole('button', { name: 'Show recovery key…' }))
    await userClick(screen.getByRole('button', { name: 'Reveal' }))
    assert.equal(calls, 1)

    // Close the modal while exportVaultRecoveryKey is still pending.
    await userClick(screen.getAllByRole('button', { name: 'Close' })[0])

    // Resolve the stale promise after closing.
    await act(async () => {
      resolveExport?.(staleKey)
      await Promise.resolve()
    })

    // Reopening must stay masked with key cleared, requiring a fresh Reveal click.
    await userClick(screen.getByRole('button', { name: 'Show recovery key…' }))
    assert.equal(screen.queryByText(staleKey), null, 'stale key must not leak on reopen')
    assert.ok(screen.getByRole('button', { name: 'Reveal' }))
  })

  it('switches Master key storage between Local key file and Keychain, aligns hints/dialogs, and guards stale Check', async () => {
    const calls: MasterKeyBackend[] = []
    let resolvePendingCheck: ((v: SecretStoreView) => void) | null = null
    let checkCalls = 0
    api.secretStore = () => {
      checkCalls += 1
      if (checkCalls === 1) return Promise.resolve(storeView('keychain', 'keyfile'))
      return new Promise<SecretStoreView>(resolve => { resolvePendingCheck = resolve })
    }
    api.setMasterKeyBackend = async backend => {
      calls.push(backend)
      return storeView('keychain', backend)
    }

    const view = renderUi(h(SecretsSettings))
    assert.ok(await screen.findByText('Master key storage'))
    assert.ok(screen.getByText('Stored in ~/.config/anclav/keys (mode 0600) outside the data folder. No OS Keychain prompts after app updates.'))
    assert.ok(screen.getByText('anclav stores a single master key in a private local key file (~/.config/anclav/keys, mode 0600). All proxy passwords, server keys, and API keys are encrypted locally with it.'))
    assert.ok(screen.getByText('Back up or restore the master key for the local Secret Store.'))

    // RestoreRecoveryKeyDialog uses local Secret Store wording while Local key file is active.
    await userClick(screen.getByRole('button', { name: 'Restore from recovery key…' }))
    assert.ok(await screen.findByText('Paste your saved recovery key to unlock the local Secret Store on this computer.'))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))

    // Start an in-flight Check, then switch backend before Check resolves: stale Check must NOT overwrite switch.
    await userClick(screen.getByRole('button', { name: 'Check' }))
    const keychainToggle = screen.getByRole('button', { name: /macOS Keychain|System Keychain/ })
    await userClick(keychainToggle)
    await waitFor(() => assert.deepEqual(calls, ['keychain']))
    assert.ok(await screen.findByText('Stored in the OS Keychain. Unsigned open-source updates may prompt again to allow access.'))
    assert.ok(await screen.findByText(/Switched master key storage to (macOS|System) Keychain/))

    await act(async () => {
      resolvePendingCheck?.(storeView('keychain', 'keyfile'))
      await Promise.resolve()
    })
    assert.ok(screen.getByText('Stored in the OS Keychain. Unsigned open-source updates may prompt again to allow access.'))

    await userClick(screen.getByRole('button', { name: 'Local key file' }))
    await waitFor(() => assert.deepEqual(calls, ['keychain', 'keyfile']))
    assert.ok(await screen.findByText('Stored in ~/.config/anclav/keys (mode 0600) outside the data folder. No OS Keychain prompts after app updates.'))
    assert.ok(await screen.findByText('Switched master key storage to Local key file'))

    // External password manager hides the Master key storage row.
    view.unmount()
    api.secretStore = async () => storeView('1password')
    renderUi(h(SecretsSettings))
    await screen.findByText('1Password: Ready')
    assert.equal(screen.queryByText('Master key storage'), null)
  })
})

describe('Panic Lock All', () => {
  it('confirms when local VMs are running in Settings → Privacy and displays toast summary', async () => {
    let lockedCalls = 0
    api.listProfiles = async () => [sampleProfile({ state: 'running' })]
    api.onProfiles = listener => {
      emitProfiles = listener
      return () => { if (emitProfiles === listener) emitProfiles = null }
    }
    api.onMachineError = () => () => {}
    api.panicLockAll = async () => {
      lockedCalls += 1
      return { stoppedMachines: 2, lockedContainers: 1, errors: [] }
    }

    renderUi(h(PrivacySettings, {
      value: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
      onChange: () => {},
    }))

    await act(async () => { emitProfiles?.([sampleProfile({ state: 'running' })]) })

    await userClick(screen.getByRole('button', { name: 'Lock all' }))
    assert.ok(await screen.findByText('Lock all machines?'))
    assert.equal(lockedCalls, 0, 'waits for confirmation when VMs are running')

    const buttons = screen.getAllByRole('button', { name: 'Lock all' })
    await userClick(buttons[buttons.length - 1])
    await waitFor(() => assert.equal(lockedCalls, 1))
    assert.ok(await screen.findByText('Stopped 2 machines · Locked 1 encrypted disk'))
  })

  it('wires Lock all in TrayWindow without quitting and in ⌘K ProfileSwitcher', async () => {
    let locked = 0
    let quitCalled = 0
    api.listProfiles = async () => [sampleProfile({ state: 'stopped' })]
    api.onMachineError = () => () => {}
    api.listFolders = async () => []
    api.onFolders = () => () => {}
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      total: { cpu: 1, memory: 64 * 1024 * 1024 },
      machines: {},
    })
    api.trayFit = async () => {}
    api.trayQuit = async () => { quitCalled += 1 }
    api.panicLockAll = async () => {
      locked += 1
      return { stoppedMachines: 1, lockedContainers: 2, errors: [] }
    }

    renderUi(h(TrayWindow))
    await act(async () => { emitProfiles?.([sampleProfile({ state: 'stopped' })]) })
    await userClick(screen.getByRole('button', { name: 'Lock all' }))
    await waitFor(() => assert.equal(locked, 1))
    assert.equal(quitCalled, 0)
    assert.ok(await screen.findByText('Stopped 1 machine · Locked 2 encrypted disks'))

    renderUi(h(ProfileSwitcher, { open: true, onOpenChange: () => {}, onPick: () => {} }))
    const input = screen.getByRole('textbox')
    await act(async () => { fireEvent.change(input, { target: { value: 'panic' } }) })
    await userClick(await screen.findByRole('option', { name: 'Lock all machines' }))
    await waitFor(() => assert.equal(locked, 2))
  })

  it('surfaces error count and details when panicLockAll reports partial failures', async () => {
    api.listProfiles = async () => [sampleProfile({ state: 'stopped' })]
    api.onMachineError = () => () => {}
    api.usage = async () => ({
      app: { cpu: 1, memory: 64 * 1024 * 1024 },
      total: { cpu: 1, memory: 64 * 1024 * 1024 },
      machines: {},
    })
    api.trayFit = async () => {}
    api.panicLockAll = async () => ({
      stoppedMachines: 1,
      lockedContainers: 0,
      errors: ['Work: encrypted container is still busy'],
    })

    renderUi(h(TrayWindow))
    await act(async () => { emitProfiles?.([sampleProfile({ state: 'stopped' })]) })
    await userClick(screen.getByRole('button', { name: 'Lock all' }))
    assert.ok(await screen.findByText(
      'Stopped 1 machine · Locked 0 encrypted disks · 1 failed: Work: encrypted container is still busy',
    ))
  })
})
