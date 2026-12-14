/* Vercel Geist Motion & Release Polish:
   - Named Geist GPU keyframes (`drawer-in`, `sheet-up`, `fade-in`, `section-in`)
     with `motion-reduce:animate-none` and `var(--radius-md)` rounded spotlights.
   - Customizable `app.lockAll` Panic Lock shortcut (unbound by default), ref-guarded
     invocation in `useAppKeys`, and `PrivacySettings` -> `Settings → Keyboard`
     `settings:keybinding:lock-all` spotlight jump.
   - `BrowserVaultPopover` partitioning `hasTotp` entries into a dedicated top `2FA`
     group above `Logins`. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'
import { useEffect } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { TerminalDrawer } from '../src/app/TerminalDrawer.tsx'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import { BrowserVaultPopover } from '../src/features/browser/BrowserVaultPopover.tsx'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { ControlHubStatusGrid } from '../src/features/profile/ControlHubStatusGrid.tsx'
import { ProfileSettingsView } from '../src/features/profile/ProfileSettingsView.tsx'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { KeyboardSettings, PrivacySettings } from '../src/features/settings/components/SystemSections.tsx'
import { api, type AppSettings, type ProfileDetail } from '../src/shared/api.ts'
import { isMacPlatform, KEY_ACTIONS, resolveBindings, shortcutLabel, withBinding } from '../src/shared/lib/keybindings.ts'
import { clearSpotlight } from '../src/shared/lib/spotlight.ts'
import { useKeybindings } from '../src/shared/lib/use-keybindings.ts'
import { Collapsible, CollapsiblePanel } from '../src/shared/ui/collapsible.tsx'

const saved = {
  appSettings: api.appSettings,
  listProxies: api.listProxies,
  secretStore: api.secretStore,
  panicLockAll: api.panicLockAll,
  setKeybindings: api.setKeybindings,
  listVaultEntries: api.listVaultEntries,
  vaultTotpCode: api.vaultTotpCode,
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onClosePane: api.onClosePane,
  exitAddress: api.exitAddress,
  harnesses: api.harnesses,
  onHarnesses: api.onHarnesses,
}

function ResetBindingsHelper() {
  const { save } = useKeybindings()
  return h('button', { type: 'button', onClick: () => save({}) }, 'reset-all-test-bindings')
}

afterEach(async () => {
  api.setKeybindings = async () => {}
  const view = renderUi(h(ResetBindingsHelper))
  await userClick(screen.getByRole('button', { name: 'reset-all-test-bindings' }))
  view.unmount()
  Object.assign(api, saved)
  clearSpotlight()
  window.location.hash = ''
})

function sampleProfile(): ProfileDetail {
  return {
    id: 'polish-vm', name: 'Polish VM', state: 'stopped', exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready',
    sshAlias: 'anclav-polish-vm', sshConfigEnabled: false, location: 'local', encrypted: false,
    hostBuildEnabled: false, hostBuildMode: 'off', exitPin: { mode: 'off' },
    components: ['browser'], agentsEnabled: false, vaultEnabled: false, personaEnabled: false,
    stale: false, exitChanged: false, outdated: false,
    device: {
      hostname: 'debian-1a2b', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC',
      locale: 'en_US.UTF-8', mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef', diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 8192,
      minDiskMib: 8192, comfortableDiskMib: 65536, maxDiskMib: 131072,
    },
  }
}

function sampleSettings(): AppSettings {
  return {
    menuBarIcon: true,
    idle: { minutes: 30, memoryMib: 0 },
    updateHarnesses: false,
    image: { id: '2026.12', version: '1.0.0', built: '2026-12-01', sizeMib: 512, kernel: '6.12', outdated: false, hasBrowser: true },
    oldImages: [],
    ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
    privacy: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
    about: { version: '0.1.0', build: 'test' },
  } as AppSettings
}

describe('Geist motion keyframes, surfaces, overlays & rounded spotlight', () => {
  it('defines GPU-only Geist keyframes in t3.css and uses var(--radius-md) on spotlight overlays', () => {
    const t3Css = readFileSync(new URL('../src/styles/t3.css', import.meta.url), 'utf8')
    for (const token of [
      '--animate-enter: page-enter var(--duration-popup) var(--ease-out) both;',
      '--animate-drawer-in: drawer-in var(--duration-surface) var(--ease-drawer) both;',
      '--animate-sheet-up: sheet-up var(--duration-surface) var(--ease-drawer) both;',
      '--animate-fade-in: fade-in var(--duration-popup) var(--ease-out) both;',
      '--animate-section-in: section-in var(--duration-hover) var(--ease-out) both;',
      '@keyframes drawer-in',
      '@keyframes sheet-up',
      '@keyframes fade-in',
      '@keyframes section-in',
    ]) {
      assert.ok(t3Css.includes(token), `t3.css must define ${token}`)
    }
    for (const kf of ['page-enter', 'drawer-in', 'sheet-up', 'section-in']) {
      const start = t3Css.indexOf(`@keyframes ${kf}`)
      const end = t3Css.indexOf('}', t3Css.indexOf('to {', start))
      assert.match(t3Css.slice(start, end + 1), /to\s*\{\s*opacity:\s*1;\s*transform:\s*none;/, `${kf} must settle to transform: none`)
    }

    const tokensCss = readFileSync(new URL('../src/styles/design-tokens.css', import.meta.url), 'utf8')
    const spotlightBlock = tokensCss.slice(tokensCss.indexOf('[data-spotlight="active"]'))
    assert.match(spotlightBlock, /border-radius:\s*var\(--radius-md\)/)
    assert.doesNotMatch(spotlightBlock, /border-radius:\s*inherit/)

    for (const overlayPath of [
      '../src/shared/ui/dialog-styles.ts',
      '../src/shared/ui/popover.tsx',
      '../src/shared/ui/menu.tsx',
      '../src/shared/ui/select.tsx',
      '../src/shared/ui/tooltip.tsx',
    ]) {
      const src = readFileSync(new URL(overlayPath, import.meta.url), 'utf8')
      assert.match(src, /scale-\[0\.97\]/, `${overlayPath} must use scale-[0.97]`)
      assert.match(src, /motion-reduce:transition-none/, `${overlayPath} must respect reduced motion`)
      assert.doesNotMatch(src, /transition-\[width,height|transition-\[top,left/, `${overlayPath} must not animate layout geometry`)
    }
  })

  it('applies GPU motion utilities with reduced-motion guards and keeps drawer animation + children stable across Expand/Dock', async () => {
    const profile = sampleProfile()

    let childMounts = 0
    function StableBody() {
      useEffect(() => { childMounts += 1 }, [])
      return h('div', null, 'Body')
    }
    const drawer = renderUi(h(ProfileSettingsView, {
      profile,
      view: 'network',
      onSelect: () => {},
      onClose: () => {},
      children: h(StableBody),
    }))
    const backdrop = drawer.container.querySelector('[data-profile-settings-backdrop]') as HTMLElement
    const aside = drawer.container.querySelector('[data-profile-settings-panel]') as HTMLElement
    const content = drawer.container.querySelector('[data-profile-settings-content]') as HTMLElement
    assert.match(backdrop.className, /animate-fade-in/)
    assert.match(backdrop.className, /motion-reduce:animate-none/)
    assert.match(aside.className, /animate-drawer-in/)
    assert.match(aside.className, /motion-reduce:animate-none/)
    assert.match(content.className, /animate-section-in/)
    assert.match(content.className, /motion-reduce:animate-none/)
    // Expand -> Dock keeps mount animation class stable (no opacity: 0 blink) and never remounts children.
    await userClick(screen.getByRole('button', { name: 'Expand' }))
    assert.match(aside.className, /animate-drawer-in/)
    assert.doesNotMatch(aside.className, /animate-enter/)
    assert.equal(childMounts, 1)
    await userClick(screen.getByRole('button', { name: 'Dock as drawer' }))
    assert.match(aside.className, /animate-drawer-in/)
    assert.equal(childMounts, 1)
    drawer.unmount()

    const terminal = renderUi(h(TerminalDrawer, {
      profile: profile.id,
      terminal: { open: true, maximized: false, tabs: [1], activeSlot: 1, splitSlot: null, focusedPane: 'primary', nextSlot: 2 },
    }))
    const termSection = terminal.container.querySelector('[data-terminal-drawer]') as HTMLElement
    assert.match(termSection.className, /animate-sheet-up/)
    assert.match(termSection.className, /motion-reduce:animate-none/)
    terminal.unmount()

    const files = renderUi(h(FilesWorkspace, {
      profile: profile.id,
      files: { tabs: [], activePath: null },
    }))
    const filesSection = files.container.querySelector('[data-files-workspace]') as HTMLElement
    assert.match(filesSection.className, /animate-enter/)
    assert.match(filesSection.className, /motion-reduce:animate-none/)
    files.unmount()

    const browser = renderUi(h(BrowserWorkspace, {
      profile: profile.id,
      browser: { url: null, requestSeq: 0 },
    }))
    const browserSection = browser.container.querySelector('[data-browser-workspace]') as HTMLElement
    assert.match(browserSection.className, /animate-enter/)
    assert.match(browserSection.className, /motion-reduce:animate-none/)
    browser.unmount()

    const collapsible = renderUi(h(Collapsible, { defaultOpen: true }, h(CollapsiblePanel, null, 'Revealed')))
    const panel = collapsible.container.querySelector('[data-slot="collapsible-panel"]') as HTMLElement
    assert.match(panel.className, /animate-section-in/)
    assert.match(panel.className, /motion-reduce:animate-none/)
    assert.doesNotMatch(panel.className, /transition-\[height\]/)
    collapsible.unmount()

    const statusGrid = renderUi(h(ControlHubStatusGrid, {
      profile,
      running: false,
      onOpen: () => {},
      onOpenNetwork: () => {},
    }))
    const networkCell = statusGrid.container.querySelector('[data-status-block="network"]') as HTMLElement
    assert.match(networkCell.className, /\bgroup\b/)
    assert.match(networkCell.className, /active:scale-\[0\.99\]/)
    assert.match(networkCell.innerHTML, /group-hover:translate-x-0\.5/)
    assert.match(networkCell.innerHTML, /motion-reduce:transform-none/)
    statusGrid.unmount()

    const modules = renderUi(h(ControlHubModules, {
      profile,
      running: false,
      onOpen: () => {},
    }))
    const browserRow = modules.container.querySelector('[data-module-row="browser"]') as HTMLElement
    assert.match(browserRow.className, /\bgroup\b/)
    assert.match(browserRow.className, /active:scale-\[0\.99\]/)
    assert.match(browserRow.innerHTML, /group-hover:translate-x-0\.5/)
    assert.match(browserRow.innerHTML, /motion-reduce:transform-none/)
    modules.unmount()
  })
})

describe('Panic Lock customizable shortcut (app.lockAll)', () => {
  it('defaults app.lockAll to unbound, records and resets cleanly, and triggers ref-guarded panicLockAll', async () => {
    const action = KEY_ACTIONS.find(a => a.id === 'app.lockAll')
    assert.ok(action)
    assert.equal(action.default, '')
    assert.equal(action.scope, 'global')
    assert.equal(resolveBindings({})['app.lockAll'], '')
    assert.equal(withBinding({ 'app.lockAll': 'mod+shift+l' }, 'app.lockAll', null)['app.lockAll'], undefined)

    api.setKeybindings = async () => {}
    api.onClosePane = () => () => {}

    let resolveLock: ((v: { stoppedMachines: number; lockedContainers: number; errors: string[] }) => void) | null = null
    let lockCalls = 0
    api.panicLockAll = () => new Promise(resolve => {
      lockCalls += 1
      resolveLock = resolve
    })

    function KeysHarness() {
      useAppKeys({
        profile: null,
        onToggleSidebar: () => {},
        onSettings: () => {},
        onProfile: () => {},
        onNewProfile: () => {},
        onSwitcher: () => {},
      })
      return h(KeyboardSettings)
    }

    const { container } = renderUi(h(KeysHarness))
    const lockRow = container.querySelector('[data-spotlight-target="settings:keybinding:lock-all"]') as HTMLElement
    assert.ok(lockRow, 'app.lockAll row is wrapped in spotlight target')
    assert.equal(lockRow.getAttribute('data-spotlight-variant'), 'row')
    assert.ok(lockRow.textContent?.includes('Not set'))

    const mac = isMacPlatform()
    const modEvent = () => new KeyboardEvent('keydown', {
      key: 'l', code: 'KeyL', metaKey: mac, ctrlKey: !mac, shiftKey: true, bubbles: true,
    })
    const expectedLabel = shortcutLabel('mod+shift+l', mac)

    // Press Shift+Mod+L before binding: must NOT fire panicLockAll.
    await act(async () => { window.dispatchEvent(modEvent()) })
    assert.equal(lockCalls, 0)

    // Record Shift+Mod+L via KeyboardSettings.
    await userClick(screen.getByRole('button', { name: 'Edit the shortcut “Lock all machines”' }))
    await act(async () => { window.dispatchEvent(modEvent()) })
    assert.ok(lockRow.textContent?.includes(expectedLabel))

    // Trigger twice concurrently: ref guard ensures only 1 in-flight panicLockAll call.
    await act(async () => {
      window.dispatchEvent(modEvent())
      window.dispatchEvent(modEvent())
    })
    assert.equal(lockCalls, 1)

    await act(async () => {
      resolveLock?.({ stoppedMachines: 1, lockedContainers: 1, errors: [] })
      await Promise.resolve()
    })
    assert.ok(await screen.findByText('Stopped 1 machine · Locked 1 encrypted disk'))

    // Reset returns it back to unbound ("Not set").
    await userClick(screen.getByRole('button', { name: 'Lock all machines: default' }))
    assert.ok(lockRow.textContent?.includes('Not set'))
  })

  it('shows Set shortcut / bound keycap in PrivacySettings and jumps to Settings → Keyboard with spotlight', async () => {
    api.appSettings = async () => sampleSettings()
    api.listProxies = async () => []
    api.secretStore = async () => ({ chosen: { kind: 'keychain' }, stores: [{ kind: 'keychain', version: null, state: 'ready' }] })
    api.listProfiles = async () => []
    api.onProfiles = () => () => {}

    window.location.hash = '#settings/security'
    const page = renderUi(h(SettingsPage))

    const shortcutBtn = await waitFor(() => {
      const btn = page.container.querySelector('[data-panic-lock-shortcut]') as HTMLElement | null
      assert.ok(btn)
      return btn
    })
    assert.ok(shortcutBtn.textContent?.includes('Set shortcut'))

    await userClick(shortcutBtn)

    await waitFor(() => {
      const sectionBody = page.container.querySelector('[data-settings-section-body="keyboard"]') as HTMLElement | null
      assert.ok(sectionBody)
      assert.match(sectionBody.className, /animate-section-in/)
      const target = page.container.querySelector('[data-spotlight-target="settings:keybinding:lock-all"]')
      assert.ok(target)
      assert.equal(target.getAttribute('data-spotlight'), 'active')
    })

    // Bind a shortcut and verify PrivacySettings displays the formatted keycap.
    const mac = isMacPlatform()
    const expectedLabel = shortcutLabel('mod+shift+l', mac)
    await userClick(screen.getByRole('button', { name: 'Edit the shortcut “Lock all machines”' }))
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', {
        key: 'l', code: 'KeyL', metaKey: mac, ctrlKey: !mac, shiftKey: true, bubbles: true,
      }))
    })
    page.unmount()

    const privacy = renderUi(h(PrivacySettings, {
      value: { keepDays: 7, fileMib: 8, usedMib: 0, stripUploadMetadata: false },
      onChange: () => {},
    }))
    const boundBtn = privacy.container.querySelector('[data-panic-lock-shortcut]') as HTMLElement
    assert.ok(boundBtn.textContent?.includes(expectedLabel))
    assert.equal(boundBtn.getAttribute('aria-label'), 'Edit the shortcut “Lock all machines”')
  })
})

describe('BrowserVaultPopover 2FA top grouping', () => {
  it('pins hasTotp entries in a dedicated top 2FA section above a divider and Logins', async () => {
    api.listVaultEntries = async () => [
      { id: 'login-1', label: 'Linear', username: 'dev@example.com', url: 'https://linear.app', hasSecret: true, hasTotp: false, hasNotes: false, updatedAtUnix: 1 },
      { id: 'totp-1', label: 'GitHub', username: 'alice', url: 'https://github.com', hasSecret: true, hasTotp: true, hasNotes: false, updatedAtUnix: 1 },
      { id: 'login-2', label: 'Stripe', username: 'billing', url: 'https://stripe.com', hasSecret: true, hasTotp: false, hasNotes: false, updatedAtUnix: 1 },
      { id: 'totp-2', label: 'Cloudflare', username: 'ops', url: 'https://cloudflare.com', hasSecret: true, hasTotp: true, hasNotes: false, updatedAtUnix: 1 },
    ]
    api.vaultTotpCode = async () => ({ code: '654321', remainingSecs: 18, period: 30 })

    renderUi(h(BrowserVaultPopover, { profileId: 'work', onPasteText: () => {} }))
    await userClick(screen.getByRole('button', { name: 'Vault' }))

    assert.ok(await screen.findByText('GitHub'))
    const totpGroup = document.querySelector('[data-vault-group="totp"]') as HTMLElement
    const loginsGroup = document.querySelector('[data-vault-group="logins"]') as HTMLElement
    assert.ok(totpGroup && loginsGroup)

    // 2FA section appears strictly before Logins in DOM order.
    assert.equal(Boolean(totpGroup.compareDocumentPosition(loginsGroup) & Node.DOCUMENT_POSITION_FOLLOWING), true)
    assert.ok(totpGroup.textContent?.includes('2FA'))
    assert.ok(totpGroup.textContent?.includes('GitHub'))
    assert.ok(totpGroup.textContent?.includes('Cloudflare'))
    assert.equal(totpGroup.textContent?.includes('Linear'), false)

    assert.match(loginsGroup.className, /border-t/)
    assert.ok(loginsGroup.textContent?.includes('Logins'))
    assert.ok(loginsGroup.textContent?.includes('Linear'))
    assert.ok(loginsGroup.textContent?.includes('Stripe'))

    // Filtering down to only a TOTP entry hides the Logins group cleanly.
    await act(async () => {
      fireEvent.change(screen.getByLabelText('Filter vault entries'), { target: { value: 'github' } })
    })
    assert.ok(document.querySelector('[data-vault-group="totp"]'))
    assert.equal(document.querySelector('[data-vault-group="logins"]'), null)
  })
})
