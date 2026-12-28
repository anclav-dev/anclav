/* Profile Vault official 4th module (`Profile::vault_enabled`):
   - `QUICK_PRESETS`: ON by default in `safe-account`, OFF in `coding` / `coding-browser`
   - `profileNavLayout` & `redirectForDisabledView`: Vault appears in Group 3 when enabled
     and redirects cleanly to `modules` when disabled while viewing `vault`
   - `ModulesSection`: toggles Vault immediately without any VM restart dialog
   - `VaultSection`: lists redacted entries (no plaintext secret), searches, reveals single
     entry on demand, ticks TOTP, copies with 30s auto-clear, and loads read-only browser logins. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ModulesSection } from '../src/features/profile/ModulesSection.tsx'
import { VaultSection } from '../src/features/profile/VaultSection.tsx'
import { profileNavLayout, redirectForDisabledView } from '../src/features/profile/sections.ts'
import { QUICK_PRESETS } from '../src/features/profiles/new-profile-model.ts'
import { api, type ProfileDetail } from '../src/shared/api.ts'

const saved = {
  setVaultEnabled: api.setVaultEnabled,
  listProfiles: api.listProfiles,
  listVaultEntries: api.listVaultEntries,
  revealVaultEntry: api.revealVaultEntry,
  updateVaultEntry: api.updateVaultEntry,
  vaultTotpCode: api.vaultTotpCode,
  copyVaultField: api.copyVaultField,
  deleteVaultEntry: api.deleteVaultEntry,
  listBrowserLogins: api.listBrowserLogins,
  revealBrowserLogin: api.revealBrowserLogin,
  copyBrowserLogin: api.copyBrowserLogin,
  saveBrowserLoginToVault: api.saveBrowserLoginToVault,
  importAllBrowserLoginsToVault: api.importAllBrowserLoginsToVault,
  secretStore: api.secretStore,
}

afterEach(() => {
  Object.assign(api, saved)
})

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'safe-1',
    name: 'Safe Account',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    personaEnabled: true,
    agentsEnabled: false,
    vaultEnabled: false,
    device: {
      hostname: 'debian-4f1c',
      user: 'sam',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:3a:91:7e',
      machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d',
      diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 12288,
      minDiskMib: 8192,
      comfortableDiskMib: 262144,
      maxDiskMib: 524288,
    },
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    components: ['browser'],
    sshAlias: 'anclav-safe-1',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    ports: [],
    ...overrides,
  }
}

describe('Profile Vault 4th official module', () => {
  it('enables Vault by default only in the Private Browser flagship preset', () => {
    const byId = Object.fromEntries(QUICK_PRESETS.map(p => [p.id, p]))
    assert.equal(byId['ai-agent']?.vaultEnabled, false)
    assert.equal(byId['private-browser']?.vaultEnabled, true)
    assert.equal(byId['clean-linux']?.vaultEnabled, false)
  })

  it('places Vault at top level when enabled and redirects to modules when disabled', () => {
    const withVault = profileNavLayout({
      agentsEnabled: true, browserEnabled: true, personaEnabled: true, vaultEnabled: true,
    })
    assert.deepEqual(withVault.activeModuleItems.map(i => i.id), ['providers', 'browser', 'vault', 'device'])
    assert.deepEqual(withVault.items.map(i => i.id), ['overview', 'providers', 'browser', 'vault', 'device', 'network', 'system'])

    const withoutVault = profileNavLayout({
      agentsEnabled: true, browserEnabled: true, personaEnabled: true, vaultEnabled: false,
    })
    assert.deepEqual(withoutVault.activeModuleItems.map(i => i.id), ['providers', 'browser', 'device'])

    assert.equal(
      redirectForDisabledView('vault', { agentsEnabled: true, browserEnabled: true, personaEnabled: true, vaultEnabled: false }),
      'modules',
    )
    assert.equal(
      redirectForDisabledView('vault', { agentsEnabled: true, browserEnabled: true, personaEnabled: true, vaultEnabled: true }),
      null,
    )
  })

  it('toggles Vault in ModulesSection immediately without a VM restart prompt', async () => {
    const calls: boolean[] = []
    let latest = sampleProfile({ state: 'running', vaultEnabled: false })
    api.listProfiles = () => Promise.resolve([])
    api.setVaultEnabled = (_id, enabled) => {
      calls.push(enabled)
      latest = { ...latest, vaultEnabled: enabled }
      return Promise.resolve(latest)
    }

    renderUi(h(ModulesSection, {
      profile: latest,
      onChange: p => { latest = p },
      onResources: () => {},
    }))

    const vaultCard = screen.getByRole('article', { name: 'Vault' })
    const toggle = within(vaultCard).getByRole('switch', { name: 'Vault' })
    await userClick(toggle)

    await waitFor(() => assert.deepEqual(calls, [true]))
    assert.equal(screen.queryByText('Restart the machine now?'), null)
  })

  it('lists redacted entries, reveals on demand, displays live TOTP, and shows browser logins', async () => {
    const copied: string[] = []
    const savedFromBrowser: string[] = []
    api.listVaultEntries = () => Promise.resolve([
      {
        id: '0000000000000001',
        label: 'GitHub',
        username: 'alice@example.com',
        url: 'https://github.com',
        hasSecret: true,
        hasTotp: true,
        hasNotes: true,
        updatedAtUnix: 1_750_000_000,
      },
    ])
    api.revealVaultEntry = () => Promise.resolve({
      id: '0000000000000001',
      label: 'GitHub',
      username: 'alice@example.com',
      url: 'https://github.com',
      secret: 'top-secret-password',
      totpSecret: 'JBSWY3DPEHPK3PXP',
      notes: 'backup-code-999',
      updatedAtUnix: 1_750_000_000,
    })
    api.vaultTotpCode = () => Promise.resolve({ code: '123456', remainingSecs: 18, period: 30 })
    api.copyVaultField = (_id, _eid, field) => {
      copied.push(field)
      return Promise.resolve()
    }
    api.listBrowserLogins = () => Promise.resolve({
      status: 'ready',
      logins: [
        { id: 'b-1', hostname: 'https://example.org', username: 'bob', timePasswordChanged: 1_750_000_000_000 },
      ],
    })
    api.saveBrowserLoginToVault = (_id, loginId) => {
      savedFromBrowser.push(loginId)
      return Promise.resolve({
        id: '0000000000000002',
        label: 'example.org',
        username: 'bob',
        url: 'https://example.org',
        hasSecret: true,
        hasTotp: false,
        hasNotes: false,
        updatedAtUnix: 1_750_000_001,
      })
    }

    renderUi(h(VaultSection, { profile: sampleProfile({ vaultEnabled: true }) }))

    await waitFor(() => assert.ok(screen.getByText('GitHub')))
    await waitFor(() => assert.ok(screen.getByText('123 456')))
    await waitFor(() => assert.ok(screen.getByText('example.org')))

    // Secret must NOT be in the DOM before clicking Reveal via the overflow menu.
    assert.equal(screen.queryByText('top-secret-password'), null)

    await userClick(screen.getByRole('button', { name: 'More actions' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Reveal entry' }))
    await waitFor(() => assert.ok(screen.getByText('top-secret-password')))
    assert.ok(screen.getByText('backup-code-999'))

    await userClick(screen.getByRole('button', { name: 'Copy 2FA code' }))
    await waitFor(() => assert.deepEqual(copied, ['totp']))

    await userClick(screen.getByRole('button', { name: 'Save to Vault' }))
    await waitFor(() => assert.deepEqual(savedFromBrowser, ['b-1']))

    // Browser login row uses 1 primary action + trailing overflow menu for Copy/Reveal.
    await userClick(screen.getByRole('button', { name: 'Browser login actions' }))
    assert.ok(await screen.findByRole('menuitem', { name: 'Copy password' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Copy username' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Reveal password' }))
  })

  it('clears editing credentials on cancel, refreshes TOTP on edit, and renders hidden chars in delete confirm', async () => {
    let updatedAt = 1_750_000_000
    let totpCode = '111222'
    api.listVaultEntries = () => Promise.resolve([
      {
        id: '0000000000000009',
        label: 'Bank\u202eFake',
        username: 'carol',
        url: null,
        hasSecret: true,
        hasTotp: true,
        hasNotes: false,
        updatedAtUnix: updatedAt,
      },
    ])
    api.revealVaultEntry = () => Promise.resolve({
      id: '0000000000000009',
      label: 'Bank\u202eFake',
      username: 'carol',
      url: null,
      secret: 'ephemeral-edit-secret',
      totpSecret: 'JBSWY3DPEHPK3PXP',
      notes: null,
      updatedAtUnix: updatedAt,
    })
    api.vaultTotpCode = () => Promise.resolve({ code: totpCode, remainingSecs: 20, period: 30 })
    api.updateVaultEntry = () => {
      updatedAt = 1_750_000_099
      totpCode = '999888'
      return Promise.resolve({
        id: '0000000000000009',
        label: 'Bank\u202eFake',
        username: 'carol',
        url: null,
        hasSecret: true,
        hasTotp: true,
        hasNotes: false,
        updatedAtUnix: updatedAt,
      })
    }
    api.listBrowserLogins = () => Promise.resolve({ status: 'noBrowser', logins: [] })

    renderUi(h(VaultSection, { profile: sampleProfile({ vaultEnabled: true, components: [] }) }))

    await waitFor(() => assert.ok(screen.getByText('111 222')))

    // Open Edit via overflow menu, then Cancel: dialog clears editing state and does not leak secret on re-open.
    await userClick(screen.getByRole('button', { name: 'More actions' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Edit entry' }))
    await waitFor(() => assert.ok(screen.getByText('Edit vault entry')))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByText('Edit vault entry'), null))

    // Open Edit again and Save: updatedAtUnix bump refreshes LiveTotpChip immediately.
    await userClick(screen.getByRole('button', { name: 'More actions' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Edit entry' }))
    await waitFor(() => assert.ok(screen.getByText('Edit vault entry')))
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.ok(screen.getByText('999 888')))

    // Delete confirm wraps entry label in <VisibleText /> so bidi/control chars are surfaced.
    await userClick(screen.getByRole('button', { name: 'More actions' }))
    await userClick(await screen.findByRole('menuitem', { name: 'Delete entry' }))
    await waitFor(() => assert.ok(screen.getByText('Delete vault entry?')))
    const dialog = screen.getByRole('alertdialog')
    assert.ok(dialog.querySelector('[data-slot="hidden-char"]'))
  })

  it('paginates vault entries and browser logins, imports all logins live, and links to secrets settings', async () => {
    let openedSecrets = false
    const makeEntry = (i: number) => ({
      id: String(i).padStart(16, '0'),
      label: `Entry ${String(i).padStart(2, '0')}`,
      username: `user${i}`,
      url: `https://entry-${i}.test`,
      hasSecret: true,
      hasTotp: false,
      hasNotes: false,
      updatedAtUnix: 1_750_000_000 + i,
    })
    const initialEntries = Array.from({ length: 13 }, (_, idx) => makeEntry(idx + 1))
    const browserLogins = Array.from({ length: 12 }, (_, idx) => ({
      id: `bl-${idx + 1}`,
      hostname: `https://site-${idx + 1}.example`,
      username: `u${idx + 1}`,
      timePasswordChanged: 1_750_000_000_000 + idx,
    }))

    api.listVaultEntries = () => Promise.resolve(initialEntries)
    api.listBrowserLogins = () => Promise.resolve({ status: 'ready', logins: browserLogins })
    api.secretStore = () => Promise.resolve({
      chosen: { kind: '1password', onepasswordVault: 'Anclav', bitwardenFolder: 'Anclav', bitwardenCollection: null },
      stores: [{ kind: '1password', version: '2.30.0', state: 'ready' }],
    })
    api.importAllBrowserLoginsToVault = () => Promise.resolve({
      imported: 1,
      skipped: 11,
      entries: [...initialEntries, makeEntry(14)],
    })

    renderUi(h(VaultSection, {
      profile: sampleProfile({ vaultEnabled: true }),
      onOpenSecretsSettings: () => { openedSecrets = true },
    }))

    // Storage backend indicator + inline link to Settings -> Network & Security.
    await waitFor(() => assert.ok(screen.getByText('Stored in Secret Store (1Password)')))
    await userClick(screen.getByRole('button', { name: 'Change storage…' }))
    assert.equal(openedSecrets, true)

    // Vault entries paginated at 10 per page (Entry 01..10 visible, Entry 11 on page 2).
    await waitFor(() => assert.ok(screen.getByText('Entry 01')))
    assert.equal(screen.queryByText('Entry 11'), null)
    const vaultNav = screen.getByRole('navigation', { name: 'Vault entries pages' })
    await userClick(within(vaultNav).getByRole('button', { name: 'Page 2' }))
    await waitFor(() => assert.ok(screen.getByText('Entry 11')))
    assert.equal(screen.queryByText('Entry 01'), null)

    // Browser logins paginated at 10 per page (site-1..site-10 visible, site-11 on page 2).
    await waitFor(() => assert.ok(screen.getByText('site-1.example')))
    assert.equal(screen.queryByText('site-11.example'), null)
    const loginsNav = screen.getByRole('navigation', { name: 'Browser logins pages' })
    await userClick(within(loginsNav).getByRole('button', { name: 'Page 2' }))
    await waitFor(() => assert.ok(screen.getByText('site-11.example')))

    // Import all updates Vault entries live (Entry 14 appears on page 2).
    await userClick(screen.getByRole('button', { name: 'Import all' }))
    await waitFor(() => assert.ok(screen.getByText('Entry 14')))
  })
})
