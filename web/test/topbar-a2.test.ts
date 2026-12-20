/* The profile top bar as the person chose it (layout «N»): ● name ⋯, then
   the exit as a short country code, the memory and the forwarded
   ports as plain items with no outline, each opening a small popover under it
   (its facts, and a button that opens the expanded profile settings at its
   section); then «Explorer», «Terminal», «Browser»; then «Connect app» and ⚙
   last. Plus the words the person chose, in all six languages. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { useProfileConfigure } from '../src/app/profile-configure.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { compactExitLabel } from '../src/app/topbar-words.ts'
import { dropProfile } from '../src/app/workspace-mode-store.ts'
import type { ProfileView } from '../src/features/profile/index.ts'
import { api, type ProfileDetail } from '../src/shared/api.ts'
import { refreshProfiles, useProfileSummary } from '../src/shared/profiles-store.ts'

const noop = () => {}
const saved = { exitAddress: api.exitAddress, usage: api.usage, getProfile: api.getProfile, onPorts: api.onPorts, listProfiles: api.listProfiles }

afterEach(() => {
  Object.assign(api, saved)
  dropProfile('a2-vm')
  refreshProfiles()
})

function makeProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'a2-vm', name: 'Dev Box', state: 'running', exit: 'socks5',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0, browserCap: 'ready', agentsEnabled: true, personaEnabled: false, vaultEnabled: false,
    device: {
      hostname: 'debian', user: 'dev', cpu: 'neoverse-n1', timezone: 'UTC', locale: 'en_US.UTF-8',
      mac: '52:54:00:3a:91:7e', machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d', diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: {
      maxCores: 8, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288,
      minDiskMib: 8192, comfortableDiskMib: 262144, maxDiskMib: 524288,
    },
    exitView: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false },
    exitPin: { mode: 'off' }, components: ['browser'], sshAlias: 'anclav-a2-vm', sshConfigEnabled: false,
    location: 'local', encrypted: false, hostBuildEnabled: false, hostBuildMode: 'off',
    stale: false, exitChanged: false, outdated: false, privacy: { presets: [], blocked: [] }, ports: [],
    ...overrides,
  }
}

/** The open popover of a top-bar fact, waited for. */
const shownPopover = (fact: string) => waitFor(() => {
  const el = document.querySelector(`[data-topbar-popover="${fact}"]`)
  assert.ok(el, `${fact} popover opens`)
  return el as HTMLElement
})

function liveApi(profile: ProfileDetail) {
  api.exitAddress = async () => ({ ip: '198.51.100.7', country: 'us' })
  api.usage = async () => ({ app: { memory: 1 }, total: { memory: 1 }, machines: { [profile.id]: { memory: Math.round(2.8 * 1024 ** 3), cpu: 5 } } })
  api.getProfile = async () => ({ ...profile, ports: [{ guestPort: 3000, hostPort: 3000, listening: true, pinned: false }] } as ProfileDetail)
  api.onPorts = () => noop
}

describe('Profile top bar A2', () => {
  it('words the exit as a short country code, never the country\'s full name, never an emoji', () => {
    const p = makeProfile()
    assert.equal(compactExitLabel(p, { country: 'us' }, true), 'US')
    assert.equal(compactExitLabel({ ...p, exit: 'tor' }, { country: 'DE' }, true), 'DE')
    assert.equal(compactExitLabel(p, { country: 'US' }, false), 'SOCKS5 proxy', 'stopped: the exit\'s kind')
    assert.equal(compactExitLabel({ ...p, exit: 'none' }, null, true), 'Offline')
    assert.equal(compactExitLabel({ ...p, runtimeMode: 'direct_host', serverName: 'vps-1' }, null, true), 'vps-1')
    assert.equal(compactExitLabel({ ...p, runtimeMode: 'direct_host', serverName: '203.0.113.7' }, null, false), 'Direct VPS', 'never show raw IPv4 in top bar')
    assert.equal(compactExitLabel({ ...p, runtimeMode: 'direct_host', serverName: '[2001:db8::1]:22' }, null, false), 'Direct VPS', 'never show raw IPv6 in top bar')
    assert.equal(compactExitLabel({ ...p, location: 'server', runtimeMode: 'direct_host', serverName: '203.0.113.7' }, { country: 'nl' }, true), 'NL', 'running Direct VPS shows country code')
  })

  it('shows server icon badge beside the country flag for remote profiles without raw IP', async () => {
    const p = makeProfile({
      id: 'a2-remote', location: 'server', runtimeMode: 'direct_host', serverName: '203.0.113.7', exit: 'system',
    })
    liveApi(p)
    const { container } = renderUi(h(ProfileTopBar, { profileId: p.id, profile: p, onOpenSettings: noop }))
    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    await waitFor(() => assert.equal(bar.querySelector('[data-profile-exit]')?.textContent, 'US'))
    assert.ok(bar.querySelector('[data-server-badge]'), 'remote profile top bar renders server icon badge')
    assert.equal(bar.textContent?.includes('203.0.113.7'), false, 'raw IP never appears in top bar')
  })

  it('lays out ● name ⋯ · facts · ⚙ · Explorer, Terminal, Browser · Connect app, the facts without an outline', async () => {
    const p = makeProfile()
    liveApi(p)
    let configured = 0
    const { container } = renderUi(h(ProfileTopBar, {
      profileId: p.id, profile: p, onFiles: noop, onTerminal: noop, onConfigure: () => { configured += 1 },
    }))
    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-ram]')))
    const ports = await screen.findByRole('button', { name: /^Forwarded ports: / })
    const byName = (name: string) => screen.getByRole('button', { name: new RegExp(`^${name}`) })
    const sequence = [
      bar.querySelector('[data-profile-name]'), byName('More for Dev Box'), bar.querySelector('[data-profile-exit]'),
      bar.querySelector('[data-profile-ram]'), ports, byName('Profile settings'), byName('Explorer'), byName('Terminal'),
      byName('Browser'), byName('Connect app'),
    ]
    for (let i = 1; i < sequence.length; i++) {
      assert.ok(sequence[i - 1]!.compareDocumentPosition(sequence[i]!) & Node.DOCUMENT_POSITION_FOLLOWING, `item ${i} follows item ${i - 1}`)
    }
    const all = [...bar.querySelectorAll('button')]
    assert.ok(all.at(-1) === byName('Connect app'), 'Connect app CTA is last at the far right, keeping ⚙ away from Windows controls')
    assert.ok(byName('Profile settings').innerHTML.includes('lucide-settings'))
    await userClick(byName('Profile settings'))
    assert.equal(configured, 1)
    assert.ok(!screen.queryByRole('button', { name: 'Configure' }), 'the old «Configure» button is gone')
    const spacers = [...bar.querySelectorAll(':scope > [data-tauri-drag-region]')]
    assert.deepEqual(spacers.map(el => el.className.includes('flex-[2]') ? 2 : 1), [1, 2], 'the group sits a third into the free space')

    await waitFor(() => assert.equal(bar.querySelector('[data-profile-exit]')?.textContent, 'US'))
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-ram]')?.textContent?.includes('2.8 GB')))
    assert.ok(ports.innerHTML.includes('lucide-cable'), 'ports use the cable icon')
    for (const el of [bar.querySelector('[data-profile-exit]'), bar.querySelector('[data-profile-ram]'), ports]) {
      assert.equal(el?.className.includes('border-input'), false, 'no outline, only a hover background')
      assert.ok(el?.className.includes('hover'))
    }
  })

  it('opens each fact\'s popover under it, closes it, and its button opens that settings section', async () => {
    const p = makeProfile()
    liveApi(p)
    const opened: ProfileView[] = []
    const { container } = renderUi(h(ProfileTopBar, {
      profileId: p.id, profile: p, onFiles: noop, onTerminal: noop, onOpenSettings: (v: ProfileView) => { opened.push(v) },
    }))
    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-ram]')))

    const cases: Array<[Element, string, string, ProfileView]> = [
      [bar.querySelector('[data-profile-exit]')!, 'exit', 'Open network settings', 'network'],
      [bar.querySelector('[data-profile-ram]')!, 'ram', 'Open system settings', 'system'],
      [await screen.findByRole('button', { name: /^Forwarded ports: / }), 'ports', 'Open ports settings', 'ports'],
    ]
    for (const [trigger, fact, button, view] of cases) {
      await userClick(trigger)
      const popup = await waitFor(() => {
        const el = document.querySelector(`[data-topbar-popover="${fact}"]`)
        assert.ok(el, `${fact} popover opens`)
        return el as HTMLElement
      })
      await waitFor(() => assert.ok(document.activeElement === popup, `${fact} popover opens with the focus on itself`))
      await act(async () => {
        popup.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
      })
      await waitFor(() => assert.ok(!document.querySelector(`[data-topbar-popover="${fact}"]`), `${fact} closes on one Esc`))

      assert.ok(trigger.isConnected, 'the item stays the same element when its hint steps aside and comes back')
      await userClick(trigger)
      const again = await shownPopover(fact)
      await userClick(within(again).getByRole('button', { name: button }))
      assert.equal(opened.at(-1), view)
      await waitFor(() => assert.ok(!document.querySelector(`[data-topbar-popover="${fact}"]`), `${fact} closes after its button`))
    }
    assert.deepEqual(opened, ['network', 'system', 'ports'])
  })

  it('fills the popovers: exit facts, the machine now with two live charts, open ports', async () => {
    const p = makeProfile({ check: { ok: true, checks: 12, at: Date.now() / 1000 - 120, findings: [] } } as Partial<ProfileDetail>)
    liveApi(p)
    api.getProfile = async () => ({
      ...p, exitView: { ...p.exitView, savedProxyName: 'us-east' },
      ports: [{ guestPort: 3000, hostPort: 3000, listening: true, pinned: false }],
    } as ProfileDetail)
    api.getProfileEntry = async () => ({ mode: 'inherit', effective: { kind: 'socks5', endpoint: '198.51.100.9:1080', hasPassword: false } })
    const { container } = renderUi(h(ProfileTopBar, { profileId: p.id, profile: p, onOpenSettings: noop }))
    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    await waitFor(() => assert.equal(bar.querySelector('[data-profile-exit]')?.textContent, 'US'))

    await userClick(bar.querySelector('[data-profile-exit]')!)
    const exit = await shownPopover('exit')
    // The «Exit» row is the exit itself: its name, whole, with no kind or quotes.
    await waitFor(() => assert.equal(exit.querySelector('[data-exit-name]')?.textContent, 'us-east'))
    assert.equal(exit.textContent?.includes('«'), false, 'no quotes around the name')
    const nameRow = exit.querySelector('[data-exit-name]') as HTMLElement
    assert.ok(nameRow.className.includes('break-words') && !nameRow.className.includes('truncate'), 'a long name wraps, never cut')
    for (const words of ['198.51.100.7', 'United States', 'SOCKS5 (198.51.100.9:1080)', 'No leaks', '2 min ago']) {
      assert.ok(exit.textContent?.includes(words), `exit popover says ${words}`)
    }
    await act(async () => { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })

    await waitFor(() => assert.ok(bar.querySelector('[data-profile-ram]')))
    await userClick(bar.querySelector('[data-profile-ram]')!)
    const ram = await shownPopover('ram')
    assert.ok(ram.textContent?.includes('2.8 GB') && ram.textContent.includes('of 4 GB'))
    assert.ok(ram.textContent?.includes('of 4 cores'))
    assert.ok(within(ram).getByRole('progressbar', { name: 'Memory in use' }))
    assert.ok(within(ram).getByRole('img', { name: 'Processor over the last 5 minutes' }))
    assert.ok(within(ram).getByRole('img', { name: 'Memory over the last 5 minutes' }))
    await act(async () => { document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })

    await userClick(await screen.findByRole('button', { name: /^Forwarded ports: / }))
    const ports = await shownPopover('ports')
    assert.ok(ports.textContent?.includes('Open ports') && ports.textContent.includes(':3000'))
    assert.ok(within(ports).getByRole('button', { name: 'Copy address' }))
    assert.ok(within(ports).getByRole('button', { name: 'Open' }))
  })

  it('names an exit without a name of its own by its kind alone', async () => {
    const p = makeProfile()
    liveApi(p)
    api.getProfile = async () => ({ ...p, exitView: { kind: 'socks5', endpoint: '1.2.3.4:1080', hasPassword: false } } as ProfileDetail)
    const { container } = renderUi(h(ProfileTopBar, { profileId: p.id, profile: p, onOpenSettings: noop }))
    const bar = container.querySelector('[data-profile-topbar]') as HTMLElement
    await waitFor(() => assert.ok(bar.querySelector('[data-profile-exit]')))
    await userClick(bar.querySelector('[data-profile-exit]')!)
    const exit = await shownPopover('exit')
    await waitFor(() => assert.equal(exit.querySelector('[data-exit-name]')?.textContent, 'SOCKS5 proxy'), 'the kind word, not the address')
  })

  it('closes the ports popover with one Esc pressed on its focused «Open», and keeps its hint away while open', async () => {
    const p = makeProfile()
    liveApi(p)
    renderUi(h(ProfileTopBar, { profileId: p.id, profile: p }))
    const trigger = await screen.findByRole('button', { name: /^Forwarded ports: :3000/ })
    await userClick(trigger)
    const popup = await shownPopover('ports')
    assert.ok(popup.closest('[role="dialog"]')?.getAttribute('aria-label') === 'Open ports', 'named for a screen reader')
    const open = within(popup).getByRole('button', { name: 'Open' })
    await act(async () => { open.focus() })
    await act(async () => {
      open.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    })
    await waitFor(() => assert.ok(!document.querySelector('[data-topbar-popover="ports"]'), 'one Esc closes it'))
  })

  it('names the facts with what they show', async () => {
    const p = makeProfile()
    liveApi(p)
    renderUi(h(ProfileTopBar, { profileId: p.id, profile: p }))
    assert.ok(await screen.findByRole('button', { name: 'Internet exit: US' }))
    assert.ok(await screen.findByRole('button', { name: 'Memory: 2.8 GB' }))
    assert.ok(await screen.findByRole('button', { name: 'Forwarded ports: :3000' }), 'the visible count or port is in the name')
  })

  it('makes the status dot and the name one target home, like a site\'s logo', async () => {
    const p = makeProfile()
    liveApi(p)
    let home = 0
    renderUi(h(ProfileTopBar, { profileId: p.id, profile: p, surface: 'hub', onReturnToHub: () => { home += 1 } }))
    const target = screen.getByRole('button', { name: /^Dev Box \((Running|Stopped)\): the profile's home page$/ })
    assert.equal(target.tagName, 'BUTTON', 'focusable, Enter and Space work')
    assert.ok(target.querySelector('[data-slot="dot"], [class*="rounded-full"]'), 'the status dot is part of it')
    assert.ok(target.className.includes('hover'), 'a hover background, no outline')
    assert.equal(target.className.includes('border-input'), false)
    await userClick(target)
    assert.equal(home, 1, 'home from the main page too')
  })

  it('opens the expanded settings right at the section, falling back to Network for one the profile lacks', async () => {
    const local = makeProfile()
    const server = makeProfile({ id: 'a2-srv', location: 'server' })
    api.listProfiles = async () => [local, server]
    refreshProfiles()
    const seen = () => document.querySelector('[data-seen]')?.getAttribute('data-seen')
    function Harness({ id }: { id: string }) {
      const [view, setView] = useState<ProfileView>('overview')
      const { settingsExpanded, openSettingsAt } = useProfileConfigure(id, view, 'files', false, (_id, next) => setView(next), noop)
      const known = useProfileSummary(id)
      if (!known) return null
      return h('button', {
        type: 'button', 'data-seen': `${view}:${settingsExpanded ? 'full' : 'drawer'}`, onClick: () => openSettingsAt(id, 'ports'),
      }, 'Go ports')
    }
    const first = renderUi(h(Harness, { id: local.id }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Go ports' })))
    await userClick(screen.getByRole('button', { name: 'Go ports' }))
    await waitFor(() => assert.equal(seen(), 'ports:full'))
    first.unmount()

    renderUi(h(Harness, { id: server.id }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Go ports' })))
    await userClick(screen.getByRole('button', { name: 'Go ports' }))
    await waitFor(() => assert.equal(seen(), 'network:full'), 'a server profile has no Ports section')
    dropProfile('a2-srv')
  })
})

describe('Words in every language', () => {
  it('names the files pane «Explorer» and the host bridge «Computer bridge» in all six languages', async () => {
    const { ru } = await import('../src/shared/i18n/ru.ts')
    const { es } = await import('../src/shared/i18n/es.ts')
    const { zh } = await import('../src/shared/i18n/zh.ts')
    const { ja } = await import('../src/shared/i18n/ja.ts')
    const { ko } = await import('../src/shared/i18n/ko.ts')
    assert.deepEqual([ru, es, zh, ja, ko].map(c => c.Explorer), ['Проводник', 'Explorador', '资源管理器', 'エクスプローラー', '탐색기'])
    for (const c of [ru, es, zh, ja, ko]) assert.equal('Files' in c, false, 'the old «Files» name is gone')
    assert.equal(ru['Computer bridge'], 'Мост к компьютеру')
    assert.equal(ru['An agent in the machine can run programs of this computer that Linux does not have'],
      'Агент в машине может запускать программы этого компьютера, которых нет в Linux')
    for (const c of [ru, es, zh, ja, ko]) {
      assert.ok(c['Computer bridge'], 'the bridge is named in every language')
      assert.equal('Host build' in c || 'Building Mac apps on this computer' in c, false, 'the old names are gone')
      const macWords = Object.values(c).filter(v => /\bMac\b|(^|[^а-яё])[Мм]ак([^а-яё]|$)/.test(v))
      assert.deepEqual(macWords, [], 'no «Mac» in the interface (a network MAC address is another thing)')
    }
  })

  it('says «this computer» or «the server», never «host», when it means one', async () => {
    const { ru } = await import('../src/shared/i18n/ru.ts')
    const hostAsComputer = /\bon the host\b|\bhost (RAM|leaks|builds?|Vault)\b|\bHost (access|Vault|MCP|hardware|name|Bridge)\b/
    assert.deepEqual(Object.keys(ru).filter(key => hostAsComputer.test(key)), [], 'no English text calls the computer «host»')
    // Russian keeps «хост» only for a network address (an SSH host, its key, host:port).
    const russianHost = Object.entries(ru).filter(([key, value]) => /[Хх]ост(?!инг)/.test(value) && !/host|ssh/i.test(key))
    assert.deepEqual(russianHost, [], 'no Russian text calls the computer «хост»')
    assert.equal(ru['Computer name'], 'Имя компьютера')
    assert.equal(ru['Computer bridge: unrestricted'], 'Мост к компьютеру: без ограничений')
  })
})
