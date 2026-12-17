/* Verifies that network exit labels resolve dynamically through `t(...)` at
   render time across all 6 locales (`en`, `ru`, `zh`, `ja`, `ko`, `es`), even
   though `profile-words.ts` is imported before `loadCatalog()` runs. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick } from './render.ts'
import { initLang, loadCatalog, type Lang } from '../src/shared/i18n/index.ts'
import { EXIT_KINDS, EXIT_WORD, exitLabel } from '../src/shared/profile-words.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import type { ProfileDetail } from '../src/shared/api-types.ts'

afterEach(async () => {
  initLang('en')
  await loadCatalog()
})

const EXPECTED: Record<Lang, Record<(typeof EXIT_KINDS)[number], string>> = {
  en: {
    none: 'Offline',
    tor: 'Tor',
    socks5: 'SOCKS5 proxy',
    http: 'HTTP proxy',
    ssh: 'SSH Proxy',
    wireguard: 'WireGuard',
    system: 'This computer',
  },
  ru: {
    none: 'Офлайн',
    tor: 'Tor',
    socks5: 'SOCKS5-прокси',
    http: 'HTTP-прокси',
    ssh: 'SSH-прокси',
    wireguard: 'WireGuard',
    system: 'Этот компьютер',
  },
  zh: {
    none: '离线',
    tor: 'Tor',
    socks5: 'SOCKS5 代理',
    http: 'HTTP 代理',
    ssh: 'SSH 代理',
    wireguard: 'WireGuard',
    system: '此电脑',
  },
  ja: {
    none: 'オフライン',
    tor: 'Tor',
    socks5: 'SOCKS5 プロキシ',
    http: 'HTTP プロキシ',
    ssh: 'SSH プロキシ',
    wireguard: 'WireGuard',
    system: 'このコンピュータ',
  },
  ko: {
    none: '오프라인',
    tor: 'Tor',
    socks5: 'SOCKS5 프록시',
    http: 'HTTP 프록시',
    ssh: 'SSH 프록시',
    wireguard: 'WireGuard',
    system: '이 컴퓨터',
  },
  es: {
    none: 'Sin conexión',
    tor: 'Tor',
    socks5: 'Proxy SOCKS5',
    http: 'Proxy HTTP',
    ssh: 'Proxy SSH',
    wireguard: 'WireGuard',
    system: 'Este equipo',
  },
}

function sampleProfile(): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'stopped',
    location: 'local',
    exit: 'none',
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { kind: 'off' },
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 },
    device: {
      hostname: 'dev',
      user: 'user',
      cpu: 'neoverse-n1',
      diskSerial: 'DISK1',
      mac: '52:54:00:00:00:01',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      machineId: '00000000000000000000000000000000',
    },
    revision: 1,
    stale: false,
    outdated: false,
    exitChanged: false,
    privacy: { presets: [], blocked: [] },
    components: [],
    browserCap: 'ready',
    projects: 0,
    sshConfigEnabled: false,
    sshAlias: 'anclav-work',
    encrypted: false,
    hostBuildMode: 'off',
    personaEnabled: false,
    agentsEnabled: true,
    pinnedPorts: [],
    journal: { on: false, keep: false },
  } as unknown as ProfileDetail
}

describe('dynamic exit label localization', () => {
  it('resolves all 7 exit labels dynamically in all 6 locales', async () => {
    for (const [lang, labels] of Object.entries(EXPECTED) as [Lang, Record<(typeof EXIT_KINDS)[number], string>][]) {
      initLang(lang)
      await loadCatalog()
      for (const kind of EXIT_KINDS) {
        assert.equal(exitLabel(kind), labels[kind], `exitLabel(${kind}) in ${lang}`)
        assert.equal(EXIT_WORD[kind], labels[kind], `EXIT_WORD[${kind}] in ${lang}`)
      }
    }
  })

  it('renders localized Russian exit dropdown options in ExitSection', async () => {
    initLang('ru')
    await loadCatalog()

    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    const trigger = screen.getByRole('combobox', { name: 'Выход' })
    assert.equal(trigger.textContent?.trim(), 'Офлайн')

    await userClick(trigger)
    // HTTP and SOCKS5 are one «Proxy» there, picked from the proxy list.
    const shown = Object.entries(EXPECTED.ru).filter(([kind]) => kind !== 'socks5' && kind !== 'http').map(([, word]) => word)
    for (const expected of [...shown, 'Прокси (HTTP / SOCKS5)']) {
      assert.ok(screen.getAllByText(expected).length >= 1, `dropdown should show ${expected}`)
    }
  })
})
