/* External app compatibility matrix (`appHarnessCompatibility`) and
   `ConnectAppsList` dimming, compatible-first sorting, and 1-click AI Agents jump. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ExternalAppView, type ProfileDetail } from '../src/shared/api.ts'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { appHarnessCompatibility } from '../src/features/profile/connect-editor-model.ts'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work', name: 'Work', state: 'stopped', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'notInstalled', sshAlias: 'anclav-work', sshConfigEnabled: false,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    exitPin: { mode: 'off' }, components: [], stale: false, exitChanged: false, outdated: false,
    device: {
      hostname: 'debian-1a2b', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03', machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false }, privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
    ...overrides,
  }
}

const mgr = (id: string, title: string): ExternalAppView => ({
  id, title, kind: 'manager', installed: true, directRemote: false,
})

describe('ConnectEditorDialog compatibility gating', () => {
  it('dims incompatible AI managers with clear reason, sorts compatible first, and offers 1-click AI Agents button', async () => {
    const t3 = mgr('t3code', 'T3 Code')
    const orca = mgr('orca', 'Orca')
    const opencode = mgr('opencode', 'OpenCode')
    const claude = mgr('claude', 'Claude Desktop')
    const editor: ExternalAppView = { id: 'cursor', title: 'Cursor', kind: 'editor', installed: true, directRemote: true }

    assert.deepEqual(appHarnessCompatibility(editor, new Set(), false), { compatible: true })
    assert.deepEqual(appHarnessCompatibility(t3, null, true), { compatible: true })
    assert.deepEqual(appHarnessCompatibility(t3, new Set(['antigravity']), true), { compatible: true })
    assert.deepEqual(appHarnessCompatibility(t3, new Set(['opencode']), true), {
      compatible: false, reason: 'Needs Claude Code or Codex (T3 Code does not support OpenCode v2)',
    })
    assert.deepEqual(appHarnessCompatibility(t3, new Set(), true), {
      compatible: false, reason: 'Needs Claude Code or Codex in AI Agents',
    })
    assert.deepEqual(appHarnessCompatibility(orca, new Set(), true), {
      compatible: false, reason: 'Install at least one agent in AI Agents first',
    })
    assert.deepEqual(appHarnessCompatibility(claude, new Set(['opencode']), true), {
      compatible: false, reason: 'Install Claude Code in AI Agents first',
    })
    assert.deepEqual(appHarnessCompatibility(orca, null, false), {
      compatible: false, reason: 'AI Agents module is turned off for this profile.',
    })

    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    let closed = 0
    let openedProviders = 0

    api.listExternalApps = async () => [t3, claude, opencode, editor]
    api.listProjects = async () => []
    api.harnesses = async () => ({
      harnesses: [{
        id: 'opencode', title: 'OpenCode', version: '2.2.5', installed: '2.2.5', outdated: false, update: 'latest',
        providers: [], signsIn: false, login: 'opencode auth login', headlessLogin: null,
        tellsSignIn: true, permissionMode: 'ask', updateFailed: null,
      }],
      providers: [], endpoints: [], claudeCode: null, variables: [],
    })

    try {
      renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ agentsEnabled: true }), open: true,
        onClose: () => { closed += 1 },
        onOpenProviders: () => { openedProviders += 1 },
      }))
      const t3Btn = await screen.findByRole('button', { name: /T3 Code/ }) as HTMLButtonElement
      await waitFor(() => assert.equal(t3Btn.disabled, true))
      assert.ok(t3Btn.className.includes('opacity-60'))
      assert.ok(t3Btn.closest('[data-slot="hint-box"]'), 'disabled row wraps in Hint box for full-text hover tooltip')
      assert.ok(screen.getByText('Needs Claude Code or Codex (T3 Code does not support OpenCode v2)'))
      assert.ok(screen.getByText('Install Claude Code in AI Agents first'))

      const openCodeBtn = screen.getByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      assert.equal(openCodeBtn.disabled, false)
      assert.ok(
        openCodeBtn.compareDocumentPosition(t3Btn) & Node.DOCUMENT_POSITION_FOLLOWING,
        'compatible apps sort above incompatible apps',
      )

      const jumpButtons = screen.getAllByRole('button', { name: 'AI Agents' })
      assert.equal(jumpButtons.length, 2)
      await userClick(jumpButtons[0]!)
      assert.equal(closed, 1)
      assert.equal(openedProviders, 1)
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
    }
  })
})
