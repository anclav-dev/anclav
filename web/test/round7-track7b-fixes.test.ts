/* Regression tests for Round 7 Track 7B findings:
   #1 (P0): ConfirmDialog onCancel vs onClose so Confirmations «Replace» and
            useEndingGuard confirm never fire cancel side effects.
   #4 (P1): failure-toast clipboard.write error handling, BrowserWindow
            UnlockStoreHost wiring, and TrayWindow cross-window toast routing.
   #7 (P2): ProfileTopBar machine.toggle shortcut suppressed behind open modals. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { after, afterEach, before, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { Confirmations } from '../src/features/files/Confirmations.tsx'
import { beginWork } from '../src/features/profile/machine-work.ts'
import { useEndingGuard } from '../src/features/profile/useEndingGuard.tsx'
import { UnlockStoreHost } from '../src/features/settings/components/UnlockStoreHost.tsx'
import { api, CoreError, type ProfileDetail } from '../src/shared/api.ts'
import {
  installBrowserToastActions, installTrayToastActions, listenCrossWindowToastActions, showFailure,
} from '../src/shared/failure-toast.ts'
import { isMacPlatform } from '../src/shared/lib/keybindings.ts'
import { hasOpenModal } from '../src/shared/lib/modal.ts'
import { clearSpotlight, peekSpotlight } from '../src/shared/lib/spotlight.ts'
import { askUnlock, onUnlockAsked, type UnlockAsk } from '../src/shared/secret-unlock.ts'
import { consumeServerFocus } from '../src/shared/server-update-nav.ts'
import { STORAGE_KEYS } from '../src/shared/storage.ts'
import { ConfirmDialog } from '../src/shared/ui/confirm-dialog.tsx'
import { showError } from '../src/shared/ui/error-toast.ts'

const savedApi = {
  clipboardWrite: api.clipboardWrite,
  trayOpenSettings: api.trayOpenSettings,
  trayOpenMain: api.trayOpenMain,
  startMachine: api.startMachine,
  stopMachine: api.stopMachine,
  exitAddress: api.exitAddress,
  usage: api.usage,
  getProfile: api.getProfile,
  onPorts: api.onPorts,
  unlockSecretStore: api.unlockSecretStore,
}

afterEach(() => {
  Object.assign(api, savedApi)
  clearSpotlight()
  consumeServerFocus()
  window.location.hash = ''
  for (const el of document.querySelectorAll('[data-test-modal]')) el.remove()
})

describe('Finding #1 (P0): ConfirmDialog onCancel vs onClose', () => {
  it('Confirmations «Replace» calls onReplace(true) ONLY, while Cancel and Escape call onReplace(false) ONLY', async () => {
    const calls: boolean[] = []
    function Harness() {
      const [pending, setPending] = useState<string[] | null>(['notes.md'])
      return h('div', null,
        h('button', { type: 'button', onClick: () => setPending(['notes.md']) }, 'Reopen'),
        h(Confirmations, {
          removing: null,
          pending,
          onRemoveClose: () => {},
          onRemove: () => {},
          onReplace: replace => {
            calls.push(replace)
            setPending(null)
          },
        }),
      )
    }

    renderUi(h(Harness))

    await userClick(await screen.findByRole('button', { name: 'Replace' }))
    assert.deepEqual(calls, [true], 'clicking Replace must invoke onReplace(true) only, never onReplace(false)')

    await userClick(screen.getByRole('button', { name: 'Reopen' }))
    await userClick(await screen.findByRole('button', { name: 'Cancel' }))
    assert.deepEqual(calls, [true, false], 'clicking Cancel must invoke onReplace(false) only')

    await userClick(screen.getByRole('button', { name: 'Reopen' }))
    const dialog = await screen.findByRole('alertdialog')
    await act(async () => { fireEvent.keyDown(dialog, { key: 'Escape', bubbles: true }) })
    await waitFor(() => assert.deepEqual(calls, [true, false, false]))
  })

  it('useEndingGuard confirm never calls onCancel, while Cancel invokes onCancel without stopping', async () => {
    const events: string[] = []
    const endWork = beginWork('guard-profile')
    function Probe() {
      const guard = useEndingGuard(
        'guard-profile',
        () => events.push('stop'),
        () => events.push('restart'),
        () => events.push('cancel'),
      )
      return h('div', null,
        h('button', { type: 'button', onClick: guard.stop }, 'Ask stop'),
        h('button', { type: 'button', onClick: guard.restart }, 'Ask restart'),
        guard.dialog,
      )
    }

    try {
      renderUi(h(Probe))

      await userClick(screen.getByRole('button', { name: 'Ask stop' }))
      await userClick(await screen.findByRole('button', { name: 'Stop the machine' }))
      assert.deepEqual(events, ['stop'], 'confirming stop must not trigger onCancel')

      await userClick(screen.getByRole('button', { name: 'Ask restart' }))
      await userClick(await screen.findByRole('button', { name: 'Cancel' }))
      assert.deepEqual(events, ['stop', 'cancel'], 'cancelling restart must trigger onCancel only')

      await userClick(screen.getByRole('button', { name: 'Ask restart' }))
      await userClick(await screen.findByRole('button', { name: 'Restart the machine' }))
      assert.deepEqual(events, ['stop', 'cancel', 'restart'], 'confirming restart must not trigger onCancel')
    } finally {
      endWork()
    }
  })

  it('ConfirmDialog without onCancel still runs onClose then onConfirm on confirm', async () => {
    const order: string[] = []
    renderUi(h(ConfirmDialog, {
      open: true,
      title: 'Confirm?',
      action: 'Proceed',
      onClose: () => order.push('close'),
      onConfirm: () => order.push('confirm'),
    }, 'Details'))

    await userClick(await screen.findByRole('button', { name: 'Proceed' }))
    assert.deepEqual(order, ['close', 'confirm'])
  })
})

describe('Finding #4 (P1): failure-toast clipboard & cross-window toast actions', () => {
  let onSetItem: ((key: string, value: string) => void) | null = null
  const storageProto = Object.getPrototypeOf(window.localStorage) as Storage
  const origSetItem = storageProto.setItem

  before(() => {
    storageProto.setItem = function (key: string, value: string) {
      onSetItem?.(key, value)
      origSetItem.call(this, key, value)
    }
  })

  after(() => {
    onSetItem = null
    storageProto.setItem = origSetItem
  })

  it('uses clipboard.write with rejection handling for Copy details in showFailure', async () => {
    const written: string[] = []
    api.clipboardWrite = async text => {
      written.push(text)
      throw new Error('clipboard unavailable')
    }

    renderUi(h('div'))
    const err = new CoreError({ kind: 'failed', code: 'internal', params: { detail: 'stderr: boom' } })
    await act(async () => { showFailure('Start failed', err) })

    const copyBtn = await screen.findByRole('button', { name: 'Copy details' })
    await userClick(copyBtn)
    assert.deepEqual(written, ['stderr: boom'], 'Copy details routes through api.clipboardWrite and swallows rejections')
  })

  it('routes TrayWindow Finish setup, Update server, and Unlock via localStorage + storage event with immediate cleanup', async () => {
    const trayCalls: string[] = []
    const mainReceived: string[] = []
    const payloads: string[] = []
    const storageKey = STORAGE_KEYS.crossWindowToastAction.name
    api.trayOpenSettings = async () => { trayCalls.push('settings') }
    api.trayOpenMain = async () => { trayCalls.push('main') }

    onSetItem = (key, value) => { if (key === storageKey) payloads.push(value) }

    const stopMain = listenCrossWindowToastActions({
      onNoImage: () => mainReceived.push('noImage'),
      onServerUpdate: srv => mainReceived.push(`server:${srv ?? ''}`),
      onUnlock: kind => mainReceived.push(`unlock:${kind}`),
    })
    const stopTray = installTrayToastActions()

    try {
      renderUi(h('div'))

      // 1. Finish setup (noImage)
      const noImg = new CoreError({ kind: 'noImage', code: 'noImage', params: {} })
      await act(async () => { showFailure('No guest image', noImg) })
      await userClick(await screen.findByRole('button', { name: 'Finish setup' }))
      assert.equal(window.location.hash, '', 'tray must not mutate its own hash')
      assert.equal(window.localStorage.getItem(storageKey), null, 'transient action key is cleared immediately')

      // 2. Update server (serverPartSkew)
      const skew = new CoreError({
        kind: 'failed',
        code: 'serverPartSkew',
        params: { name: 'eu-box', installed: '0.3.7', app: '0.3.8', newer: 'false' },
      })
      await act(async () => { showError(skew) })
      await userClick(await screen.findByRole('button', { name: 'Update server' }))
      assert.equal(window.location.hash, '', 'tray must not mutate its own hash for server update')
      assert.equal(window.localStorage.getItem(storageKey), null, 'server name is never left persisted in localStorage')

      // 3. Unlock (store locked)
      const locked = new CoreError({ kind: 'locked', code: 'storeLocked', params: { store: 'bitwarden' } })
      await act(async () => { showError(locked) })
      await userClick(await screen.findByRole('button', { name: 'Unlock' }))
      assert.equal(window.localStorage.getItem(storageKey), null, 'unlock action key is cleared immediately')

      assert.equal(payloads.length, 3)
      assert.deepEqual(trayCalls, ['settings', 'settings', 'main'])

      // Simulate cross-window delivery via StorageEvent (+ duplicate nonce ignored).
      for (const value of payloads) {
        window.dispatchEvent(new StorageEvent('storage', { key: storageKey, newValue: value }))
      }
      window.dispatchEvent(new StorageEvent('storage', { key: storageKey, newValue: payloads[2] }))
      window.dispatchEvent(new StorageEvent('storage', { key: storageKey, newValue: null }))
      assert.deepEqual(mainReceived, ['noImage', 'server:eu-box', 'unlock:bitwarden'])
    } finally {
      onSetItem = null
      stopTray()
      stopMain()
    }
  })

  it('main-window storage listener applies guest-image spotlight, server focus, and unlock ask', () => {
    const unlocked: UnlockAsk[] = []
    const storageKey = STORAGE_KEYS.crossWindowToastAction.name
    const stopUnlock = onUnlockAsked(ask => { unlocked.push(ask) })
    const stopMain = listenCrossWindowToastActions()

    try {
      window.dispatchEvent(new StorageEvent('storage', {
        key: storageKey,
        newValue: JSON.stringify({ type: 'noImage', nonce: 'n1' }),
      }))
      assert.equal(window.location.hash, '#settings/machines')
      assert.equal(peekSpotlight(), 'settings:guest-image')

      window.dispatchEvent(new StorageEvent('storage', {
        key: storageKey,
        newValue: JSON.stringify({ type: 'serverUpdate', server: 'hetzner-2', nonce: 'n2' }),
      }))
      assert.equal(window.location.hash, '#settings/integrations')
      assert.equal(peekSpotlight(), 'settings:servers')
      assert.equal(consumeServerFocus(), 'hetzner-2')

      window.dispatchEvent(new StorageEvent('storage', {
        key: storageKey,
        newValue: JSON.stringify({ type: 'unlock', kind: 'bitwarden', nonce: 'n3' }),
      }))
      assert.equal(unlocked.length, 1)
      assert.equal(unlocked[0]?.kind, 'bitwarden')
    } finally {
      stopMain()
      stopUnlock()
    }
  })

  it('BrowserWindow routes noImage/serverPartSkew via storage while UnlockStoreHost handles Unlock locally', async () => {
    const browserMain = readFileSync(new URL('../src/browser-main.tsx', import.meta.url), 'utf8')
    const trayMain = readFileSync(new URL('../src/tray-main.tsx', import.meta.url), 'utf8')
    assert.match(browserMain, /UnlockStoreHost/)
    assert.match(browserMain, /installBrowserToastActions\(\)/)
    assert.match(trayMain, /installTrayToastActions\(\)/)

    const storageKey = STORAGE_KEYS.crossWindowToastAction.name
    const payloads: string[] = []
    onSetItem = (key, value) => { if (key === storageKey) payloads.push(value) }

    const stopBrowser = installBrowserToastActions()
    try {
      renderUi(h(UnlockStoreHost))

      const noImg = new CoreError({ kind: 'noImage', code: 'noImage', params: {} })
      await act(async () => { showFailure('No guest image', noImg) })
      await userClick(await screen.findByRole('button', { name: 'Finish setup' }))
      assert.equal(window.location.hash, '', 'BrowserWindow must not mutate its own hash')
      assert.equal(payloads.length, 1)
      assert.equal(window.localStorage.getItem(storageKey), null)

      await act(async () => { askUnlock({ kind: 'bitwarden' }) })
      assert.ok(await screen.findByRole('heading', { name: 'Unlock Bitwarden' }))
    } finally {
      onSetItem = null
      stopBrowser()
    }
  })
})

describe('Finding #7 (P2): ProfileTopBar machine.toggle blocked behind open modals', () => {
  function sampleProfile(): ProfileDetail {
    return {
      id: 'modal-vm', name: 'Modal VM', state: 'stopped', exit: 'none',
      hardware: { cpu: 'host', cores: 2, memoryMib: 2048 },
      projects: 0, browserCap: 'ready', agentsEnabled: true, personaEnabled: false, vaultEnabled: false,
      device: {
        hostname: 'debian', user: 'dev', cpu: 'host', timezone: 'UTC', locale: 'en_US.UTF-8',
        mac: '52:54:00:3a:91:7e', machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d', diskSerial: 'a3f9c2d17e5b40c8961f',
      },
      resources: { cores: 2, memoryMib: 2048, diskMib: 32768 },
      sizes: {
        maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
        minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
      },
      exitView: { kind: 'none' }, exitPin: { mode: 'off' }, components: [], sshAlias: 'anclav-modal-vm',
      sshConfigEnabled: false, location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
      stale: false, exitChanged: false, outdated: false, privacy: { presets: [], blocked: [] }, ports: [],
    }
  }

  it('suppresses machine.toggle while [role="dialog"] or [role="alertdialog"] is open, and fires once closed', async () => {
    let starts = 0
    const profile = sampleProfile()
    api.exitAddress = async () => null
    api.usage = async () => ({ app: { memory: 1 }, total: { memory: 1 }, machines: {} })
    api.getProfile = async () => profile
    api.onPorts = () => () => {}
    api.startMachine = async () => { starts += 1 }

    renderUi(h(ProfileTopBar, { profileId: profile.id, profile }))
    const mac = isMacPlatform()
    const pressToggle = () => act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', {
        code: 'KeyS', key: 'S', shiftKey: true, metaKey: mac, ctrlKey: !mac, bubbles: true, cancelable: true,
      }))
    })

    // 1. Blocked while [role="dialog"] is open.
    const dialog = document.body.appendChild(document.createElement('div'))
    dialog.setAttribute('data-test-modal', '')
    dialog.setAttribute('role', 'dialog')
    assert.equal(hasOpenModal(), true)
    await pressToggle()
    assert.equal(starts, 0, 'machine.toggle must not fire behind an open [role="dialog"]')
    dialog.remove()

    // 2. Blocked while [role="alertdialog"] is open.
    const alertDialog = document.body.appendChild(document.createElement('div'))
    alertDialog.setAttribute('data-test-modal', '')
    alertDialog.setAttribute('role', 'alertdialog')
    assert.equal(hasOpenModal(), true)
    await pressToggle()
    assert.equal(starts, 0, 'machine.toggle must not fire behind an open [role="alertdialog"]')

    // 3. Toast/popover with role="dialog" must NOT count as a blocking modal.
    alertDialog.setAttribute('data-closed', '')
    const toast = document.body.appendChild(document.createElement('div'))
    toast.setAttribute('data-test-modal', '')
    toast.setAttribute('role', 'dialog')
    toast.setAttribute('data-slot', 'toast')
    assert.equal(hasOpenModal(), false)
    toast.remove()

    // 4. Fires once the modal is closed.
    await pressToggle()
    await waitFor(() => assert.equal(starts, 1))
  })
})
