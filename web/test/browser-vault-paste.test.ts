/* Regression tests for BrowserVaultPopover direct RFB paste (zero host
   clipboard, zero JS secret reads, per-field paste for username/secret/totp)
   and live wall-clock TOTP refresh via shared `useLiveTotp`. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { BrowserVaultPopover } from '../src/features/browser/BrowserVaultPopover.tsx'
import { CopyGate } from '../src/features/browser/keys.ts'
import { keysFor } from '../src/features/browser/view-keys.ts'
import { api, type VaultEntrySummary, type VaultPasteField } from '../src/shared/api.ts'

const orig = {
  listVaultEntries: api.listVaultEntries,
  vaultTotpCode: api.vaultTotpCode,
  copyVaultField: api.copyVaultField,
  browserPaste: api.browserPaste,
  pasteVaultFieldToBrowser: api.pasteVaultFieldToBrowser,
}

afterEach(() => {
  Object.assign(api, orig)
})

const FULL_ENTRY: VaultEntrySummary = {
  id: 'entry-full',
  label: 'GitHub',
  username: 'alice@example.com',
  url: 'https://github.com',
  hasSecret: true,
  hasTotp: true,
  hasNotes: false,
  updatedAtUnix: 1_750_000_000,
}

describe('BrowserVaultPopover direct RFB paste & live TOTP', () => {
  it('pastes username, secret, and totp independently via pasteVaultFieldToBrowser without touching copyVaultField or browserPaste', async () => {
    const pasted: Array<[string, string, VaultPasteField]> = []
    let copyCalls = 0
    let browserPasteCalls = 0
    let focusCalls = 0

    api.listVaultEntries = async () => [FULL_ENTRY]
    api.vaultTotpCode = async () => ({ code: '654321', remainingSecs: 25, period: 30 })
    api.copyVaultField = async () => { copyCalls += 1 }
    api.browserPaste = async () => { browserPasteCalls += 1; return 'never-used' }
    api.pasteVaultFieldToBrowser = async (profileId, entryId, field) => {
      pasted.push([profileId, entryId, field])
    }

    renderUi(h(BrowserVaultPopover, { profileId: 'prof-1', onFocusBrowser: () => { focusCalls += 1 } }))

    const cases: Array<[string, VaultPasteField]> = [
      ['Paste user', 'username'],
      ['Paste pass', 'secret'],
      ['Paste TOTP', 'totp'],
    ]

    for (const [buttonName, expectedField] of cases) {
      await userClick(screen.getByRole('button', { name: 'Vault' }))
      const btn = await screen.findByRole('button', { name: buttonName })
      const beforeCount = pasted.length
      await userClick(btn)
      await waitFor(() => assert.equal(pasted.length, beforeCount + 1))
      assert.deepEqual(pasted.at(-1), ['prof-1', 'entry-full', expectedField])
    }

    assert.equal(copyCalls, 0, 'paste must never call copyVaultField (no host OS clipboard)')
    assert.equal(browserPasteCalls, 0, 'paste must never call browserPaste (no secret in JS)')
    assert.ok(focusCalls >= 3, 'browser canvas must be focused before RFB paste')
  })

  it('refreshes TOTP automatically after countdown expiry instead of freezing at 0s', async () => {
    let calls = 0
    api.listVaultEntries = async () => [FULL_ENTRY]
    api.vaultTotpCode = async () => {
      calls += 1
      return calls === 1
        ? { code: '111222', remainingSecs: 1, period: 30 }
        : { code: '333444', remainingSecs: 29, period: 30 }
    }

    renderUi(h(BrowserVaultPopover, { profileId: 'prof-1' }))
    await userClick(screen.getByRole('button', { name: 'Vault' }))

    assert.ok(await screen.findByText('111 222'))
    assert.ok(await screen.findByText('333 444', {}, { timeout: 3000 }))
    assert.ok(calls >= 2)
  })

  it('never leaks Xvnc ServerCutText back to host clipboard after focusing browser input and triggering Vault paste', () => {
    const hostCopies: string[] = []
    const origCopy = api.browserCopy
    api.browserCopy = async text => { hostCopies.push(text) }
    try {
      const screenEl = document.createElement('div')
      document.body.appendChild(screenEl)
      const listeners = new Map<string, (e: Event) => void>()
      const fakeRfb = {
        sendKey: () => {},
        clipboardPasteFrom: () => {},
        addEventListener: (ev: string, fn: (e: Event) => void) => { listeners.set(ev, fn) },
        removeEventListener: (ev: string) => { listeners.delete(ev) },
      }
      const gate = new CopyGate()
      const stop = keysFor(fakeRfb as never, screenEl, { copy: gate })

      // 1. User clicks password input in guest browser -> arms CopyGate for one copy.
      screenEl.dispatchEvent(new MouseEvent('mousedown', { button: 0, bubbles: true }))
      screenEl.dispatchEvent(new MouseEvent('click', { button: 0, bubbles: true }))
      // 2. Focus leaves screen (clicking Vault toolbar button) -> clears CopyGate.
      screenEl.dispatchEvent(new FocusEvent('focusout', { relatedTarget: document.body }))
      // 3. Vault paste suppresses clipboard echo while RFB ClientCutText runs.
      gate.suppress(true)
      listeners.get('clipboard')?.(new CustomEvent('clipboard', { detail: { text: 'super-secret-pass' } }))
      gate.suppress(false)
      // 4. Even an immediate post-paste ServerCutText echo within the grace window is ignored.
      listeners.get('clipboard')?.(new CustomEvent('clipboard', { detail: { text: 'super-secret-pass' } }))

      assert.deepEqual(hostCopies, [], 'Xvnc ServerCutText echo must never write Vault secrets to host clipboard')
      stop()
      screenEl.remove()
    } finally {
      api.browserCopy = origCopy
    }
  })
})
