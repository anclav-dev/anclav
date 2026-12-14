/* Browser toolbar Vault popover: inline Add entry form (including 2FA TOTP). */
import { strict as assert } from 'node:assert'
import { afterEach, beforeEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type VaultEntryInput, type VaultEntrySummary } from '../src/shared/api.ts'
import { BrowserVaultPopover } from '../src/features/browser/BrowserVaultPopover.tsx'

const orig = {
  listVaultEntries: api.listVaultEntries,
  addVaultEntry: api.addVaultEntry,
  vaultTotpCode: api.vaultTotpCode,
}

beforeEach(() => {
  api.vaultTotpCode = async () => ({ code: '123456', remainingSecs: 25, period: 30 })
})

afterEach(() => {
  Object.assign(api, orig)
})

describe('BrowserVaultPopover inline Add entry', () => {
  it('adds a new 2FA entry from the popover and pins it immediately in the top 2FA group', async () => {
    const submitted: [string, VaultEntryInput][] = []
    api.listVaultEntries = async () => [
      {
        id: 'login-1', label: 'Linear', username: 'dev@example.com', url: 'https://linear.app',
        hasSecret: true, hasTotp: false, hasNotes: false, updatedAtUnix: 1,
      },
    ]
    api.addVaultEntry = async (profileId, input): Promise<VaultEntrySummary> => {
      submitted.push([profileId, input])
      return {
        id: 'totp-new',
        label: input.label,
        username: input.username,
        url: input.url ?? undefined,
        hasSecret: Boolean(input.secret),
        hasTotp: Boolean(input.totpSecret),
        hasNotes: Boolean(input.notes),
        updatedAtUnix: 2,
      }
    }

    renderUi(h(BrowserVaultPopover, { profileId: 'work', onPasteText: () => {} }))
    await userClick(screen.getByRole('button', { name: 'Vault' }))
    assert.ok(await screen.findByText('Linear'))

    await userClick(screen.getByRole('button', { name: 'Add entry' }))
    await act(async () => {
      fireEvent.change(screen.getByLabelText('Label'), { target: { value: 'Cloudflare' } })
      fireEvent.change(screen.getByLabelText('Username'), { target: { value: 'ops@example.com' } })
      fireEvent.change(screen.getByLabelText('Password or secret'), { target: { value: 's3cr3t!' } })
      fireEvent.change(screen.getByLabelText('2FA secret (TOTP)'), { target: { value: 'JBSWY3DPEHPK3PXP' } })
    })
    await userClick(screen.getByRole('button', { name: 'Save' }))

    await waitFor(() => assert.ok(document.querySelector('[data-vault-group="totp"]')))
    assert.equal(submitted.length, 1)
    assert.equal(submitted[0][0], 'work')
    assert.equal(submitted[0][1].label, 'Cloudflare')
    assert.equal(submitted[0][1].totpSecret, 'JBSWY3DPEHPK3PXP')
    const totpGroup = document.querySelector('[data-vault-group="totp"]') as HTMLElement
    assert.ok(totpGroup.textContent?.includes('Cloudflare'))
  })
})
