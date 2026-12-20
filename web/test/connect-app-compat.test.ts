/* External app compatibility matrix (`appHarnessCompatibility`) and
   `ConnectAppsList` dimming, compatible-first sorting, and 1-click AI Agents jump. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ExternalAppView, type HarnessesChanged, type HarnessesView, type ProfileDetail } from '../src/shared/api.ts'
import { ConnectDialogHost } from '../src/app/ProfileTopBarEditor.tsx'
import { ConnectEditorDialog } from '../src/features/profile/ConnectEditorDialog.tsx'
import { appHarnessCompatibility } from '../src/features/profile/connect-editor-model.ts'
import { publishHarnessesView } from '../src/shared/machine-work.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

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

function opencodeView(installed: string | null): HarnessesView {
  return {
    harnesses: [{
      id: 'opencode', title: 'OpenCode', version: '2.2.5', installed, outdated: false,
      update: installed ? 'latest' : null, providers: [], signsIn: false,
      login: 'opencode auth login', headlessLogin: null, tellsSignIn: true,
      permissionMode: 'ask', updateFailed: null,
    }],
    providers: [], endpoints: [], claudeCode: null, variables: [],
  }
}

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

  it('reopening ConnectEditorDialog after publishHarnessesView or onHarnesses immediately shows OpenCode enabled', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origOnHarnesses = api.onHarnesses
    const listeners = new Set<(change: HarnessesChanged) => void>()

    api.listExternalApps = async () => [mgr('opencode', 'OpenCode')]
    api.listProjects = async () => []
    api.onHarnesses = listener => {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    }

    try {
      // 1) Local publishHarnessesView while modal is closed keeps cache fresh on reopen.
      api.harnesses = async () => opencodeView(null)
      const localProfile = sampleProfile({ id: 'live-reopen', agentsEnabled: true })
      const localView = renderUi(h(ConnectEditorDialog, { profile: localProfile, open: true, onClose: () => {} }))
      const btn1 = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      await waitFor(() => assert.equal(btn1.disabled, true))

      localView.rerender(h(ConnectEditorDialog, { profile: localProfile, open: false, onClose: () => {} }))
      api.harnesses = () => new Promise<HarnessesView>(() => {})
      await act(async () => { publishHarnessesView('live-reopen', opencodeView('2.2.5')) })
      localView.rerender(h(ConnectEditorDialog, { profile: localProfile, open: true, onClose: () => {} }))

      const reopenedLocal = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      assert.equal(reopenedLocal.disabled, false, 'OpenCode must be immediately enabled without waiting for api.harnesses')
      localView.unmount()

      // 2) Core onHarnesses event while modal is closed keeps cache fresh on reopen.
      api.harnesses = async () => opencodeView(null)
      const eventProfile = sampleProfile({ id: 'event-reopen', agentsEnabled: true })
      const eventView = renderUi(h(ConnectEditorDialog, { profile: eventProfile, open: true, onClose: () => {} }))
      const btn2 = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      await waitFor(() => assert.equal(btn2.disabled, true))

      eventView.rerender(h(ConnectEditorDialog, { profile: eventProfile, open: false, onClose: () => {} }))
      api.harnesses = () => new Promise<HarnessesView>(() => {})
      await act(async () => {
        for (const cb of listeners) cb({ id: 'event-reopen', view: opencodeView('2.2.5') })
      })
      eventView.rerender(h(ConnectEditorDialog, { profile: eventProfile, open: true, onClose: () => {} }))

      const reopenedEvent = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      assert.equal(reopenedEvent.disabled, false, 'OpenCode must be immediately enabled after core onHarnesses event')
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.onHarnesses = origOnHarnesses
    }
  })

  it('live update while ConnectEditorDialog is open immediately enables OpenCode', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origOnHarnesses = api.onHarnesses
    const listeners = new Set<(change: HarnessesChanged) => void>()

    api.listExternalApps = async () => [mgr('opencode', 'OpenCode')]
    api.listProjects = async () => []
    api.harnesses = async () => opencodeView(null)
    api.onHarnesses = listener => {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    }

    try {
      const profile = sampleProfile({ id: 'live-open', agentsEnabled: true })
      renderUi(h(ConnectEditorDialog, { profile, open: true, onClose: () => {} }))
      const btn = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      await waitFor(() => assert.equal(btn.disabled, true))

      await act(async () => { publishHarnessesView('live-open', opencodeView('2.2.5')) })
      assert.equal((screen.getByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement).disabled, false)

      await act(async () => {
        for (const cb of listeners) cb({ id: 'live-open', view: opencodeView(null) })
      })
      assert.equal((screen.getByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement).disabled, true)

      await act(async () => {
        for (const cb of listeners) cb({ id: 'live-open', view: opencodeView('2.2.5') })
      })
      assert.equal((screen.getByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement).disabled, false)
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.onHarnesses = origOnHarnesses
    }
  })

  it('ConnectDialogHost immediately reflects updated agentsEnabled from profiles-store on reopen', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origGetProfile = api.getProfile
    const origListProfiles = api.listProfiles

    const initial = sampleProfile({ id: 'host-sync', agentsEnabled: false })
    let getProfileCalls = 0
    api.listExternalApps = async () => [mgr('opencode', 'OpenCode')]
    api.listProjects = async () => []
    api.harnesses = async () => opencodeView('2.2.5')
    api.listProfiles = async () => [initial]
    api.getProfile = async () => {
      getProfileCalls += 1
      return initial
    }

    try {
      refreshProfiles()
      function Harness() {
        const [open, updateOpen] = useState(true)
        return h('div', null,
          h('button', { type: 'button', onClick: () => updateOpen(v => !v) }, 'toggle-host'),
          h(ConnectDialogHost, { profileId: 'host-sync', open, onClose: () => updateOpen(false) }),
        )
      }
      renderUi(h(Harness))
      const disabledBtn = await screen.findByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
      await waitFor(() => assert.equal(disabledBtn.disabled, true))
      assert.ok(screen.getByText('AI Agents module is turned off for this profile.'))

      await userClick(screen.getAllByRole('button', { name: 'Close' })[0]!)

      // Simulate profiles-store updating agentsEnabled=true while api.getProfile is still pending on reopen.
      api.listProfiles = async () => [{ ...initial, agentsEnabled: true }]
      api.getProfile = () => {
        getProfileCalls += 1
        return new Promise<ProfileDetail>(() => {})
      }
      await act(async () => {
        refreshProfiles()
        await new Promise<void>(resolve => { setTimeout(resolve, 0) })
      })

      await userClick(screen.getByRole('button', { name: 'toggle-host' }))
      await waitFor(() => {
        const enabledBtn = screen.getByRole('button', { name: /^OpenCode/ }) as HTMLButtonElement
        assert.equal(enabledBtn.disabled, false)
      })
      assert.equal(screen.queryByText('AI Agents module is turned off for this profile.'), null)
      assert.equal(getProfileCalls, 2)
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.getProfile = origGetProfile
      api.listProfiles = origListProfiles
    }
  })

  it('auto-enables SSH config when opening a Desktop connect guide or copying SSH host', async () => {
    const origListApps = api.listExternalApps
    const origListProjects = api.listProjects
    const origHarnesses = api.harnesses
    const origSetSsh = api.setSshConfig
    const origClip = api.clipboardWrite
    const sshCalls: boolean[] = []

    api.listExternalApps = async () => [mgr('opencode', 'OpenCode')]
    api.listProjects = async () => []
    api.harnesses = async () => opencodeView('2.2.5')
    api.setSshConfig = async on => {
      sshCalls.push(on)
      return {} as Awaited<ReturnType<typeof api.setSshConfig>>
    }
    api.clipboardWrite = async () => {}

    try {
      const desktopView = renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ id: 'ssh-auto', sshAlias: 'anclav-ssh-auto', sshConfigEnabled: false }),
        open: true,
        initialAppId: 'opencode',
        onClose: () => {},
      }))
      await waitFor(() => assert.deepEqual(sshCalls, [true]))
      desktopView.unmount()

      // Footer "Copy host" also auto-enables SSH config when no app guide is open yet.
      sshCalls.length = 0
      const footerView = renderUi(h(ConnectEditorDialog, {
        profile: sampleProfile({ id: 'ssh-footer', sshAlias: 'anclav-ssh-footer', sshConfigEnabled: false }),
        open: true,
        onClose: () => {},
      }))
      await userClick(await screen.findByRole('button', { name: 'Copy host' }))
      await waitFor(() => assert.deepEqual(sshCalls, [true]))
      footerView.unmount()
    } finally {
      api.listExternalApps = origListApps
      api.listProjects = origListProjects
      api.harnesses = origHarnesses
      api.setSshConfig = origSetSsh
      api.clipboardWrite = origClip
    }
  })
})
