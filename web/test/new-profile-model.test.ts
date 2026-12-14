/* Pure model unit tests for «New profile» (`features/profiles/new-profile-model.ts`):
   specifically `draftFromProfile` and `isBrowserMatchedToDevice` so copying a
   profile only sets `browserMatchDevice = true` when the source browser actually
   uses Auto Linux + `auto_geo` without custom identity/place/noise/screen overrides. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { draftFromProfile, draftFromTemplate, isBrowserMatchedToDevice } from '../src/features/profiles/new-profile-model.ts'
import type { BrowserSettings, BrowserSettingsView, ProfileDetail, ProfileTemplateView, Sizes } from '../src/shared/api.ts'

const SIZES: Sizes = {
  maxCores: 8,
  minMemoryMib: 512,
  maxMemoryMib: 16384,
  comfortableMemoryMib: 12288,
  minDiskMib: 8192,
  comfortableDiskMib: 262144,
  maxDiskMib: 524288,
}

function sampleDetail(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'src-1',
    name: 'Source',
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'ready',
    personaEnabled: true,
    device: {
      hostname: 'debian-4f1c',
      user: 'sam',
      cpu: 'cortex-a76',
      timezone: 'Europe/Berlin',
      locale: 'de_DE.UTF-8',
      mac: '52:54:00:3a:91:7e',
      machineId: '6f1d2a9c3b7e4f0a8c5d1e2f3a4b5c6d',
      diskSerial: 'a3f9c2d17e5b40c8961f',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    sizes: SIZES,
    exitView: { kind: 'none', hasPassword: false },
    exitPin: { mode: 'off' },
    components: ['browser'],
    sshAlias: 'anclav-src-1',
    sshConfigEnabled: false,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    hostBuildMode: 'off',
    stale: false,
    exitChanged: false,
    outdated: false,
    privacy: { presets: [], blocked: [] },
    ...overrides,
  }
}

function sampleBrowser(
  settingsOverrides: Partial<BrowserSettings> = {},
  screens: [number, number][] = [[1920, 1080], [1440, 900]],
): BrowserSettingsView {
  return {
    settings: {
      width: 1920,
      height: 1080,
      os: 'auto',
      languages: 'auto',
      timezone: 'auto',
      geolocation: 'auto',
      auto_geo: true,
      webrtc: 'auto',
      noise: { canvas: true, audio: true, text: true },
      webgl: 'auto',
      fonts: 'auto',
      cores: 'auto',
      media: 'auto',
      voices: 'auto',
      dnt: false,
      start_pages: [],
      restore_session: true,
      theme: 'dark',
      ublock_enabled: false,
      addons: [],
      ...settingsOverrides,
    },
    resolved: {
      languages: ['de-DE', 'de'],
      timezone: 'Europe/Berlin',
      cores: 4,
      fonts: 80,
      mics: 1,
      cams: 0,
      speakers: 1,
      webgl: null,
      voices: 0,
      webrtcIp: null,
      geoLat: null,
      geoLon: null,
    },
    findings: [],
    stale: false,
    machineRunning: false,
    choices: { screens, fontGroups: ['latin'], webglPairs: [], machineCores: 4, mediaMax: 2 },
    fonts: null,
  }
}

describe('draftFromProfile browserMatchDevice detection', () => {
  it('sets browserMatchDevice = true when source uses Auto Linux + auto_geo without custom overrides', () => {
    const draft = draftFromProfile(sampleDetail(), sampleBrowser(), [], [], SIZES)
    assert.equal(draft.browserEnabled, true)
    assert.equal(draft.browserOs, 'linux')
    assert.equal(draft.browserMatchDevice, true)
  })

  it('sets browserMatchDevice = false when source uses custom Windows or macOS OS despite auto_geo = true', () => {
    const winDraft = draftFromProfile(
      sampleDetail(),
      sampleBrowser({ os: { custom: 'windows' }, auto_geo: true }),
      [],
      [],
      SIZES,
    )
    assert.equal(winDraft.browserOs, 'windows')
    assert.equal(winDraft.browserMatchDevice, false)

    const macDraft = draftFromProfile(
      sampleDetail(),
      sampleBrowser({ os: { custom: 'macos' }, auto_geo: true }),
      [],
      [],
      SIZES,
    )
    assert.equal(macDraft.browserOs, 'macos')
    assert.equal(macDraft.browserMatchDevice, false)
  })

  it('sets browserMatchDevice = false when source has custom timezone, languages, cores, noise, screen, or auto_geo off', () => {
    const cases: Partial<BrowserSettings>[] = [
      { auto_geo: false },
      { timezone: { custom: 'America/New_York' } },
      { languages: { custom: ['en-US', 'en'] } },
      { geolocation: { custom: { lat: 40.7, lon: -74.0 } } },
      { cores: { custom: 2 } },
      { webrtc: 'off' },
      { noise: { canvas: false, audio: false, text: false } },
      { width: 2560, height: 1440 },
    ]
    for (const override of cases) {
      const view = sampleBrowser(override)
      assert.equal(isBrowserMatchedToDevice(view), false, `expected false for ${JSON.stringify(override)}`)
      const draft = draftFromProfile(sampleDetail(), view, [], [], SIZES)
      assert.equal(draft.browserMatchDevice, false, `draft must not set browserMatchDevice for ${JSON.stringify(override)}`)
    }
  })

  it('sets browserMatchDevice = false when browser component is absent or browser settings failed to load', () => {
    const noBrowser = draftFromProfile(sampleDetail({ components: [] }), null, [], [], SIZES)
    assert.equal(noBrowser.browserEnabled, false)
    assert.equal(noBrowser.browserMatchDevice, false)

    const missingView = draftFromProfile(sampleDetail({ components: ['browser'] }), null, [], [], SIZES)
    assert.equal(missingView.browserEnabled, true)
    assert.equal(missingView.browserMatchDevice, false)
  })

  it('preserves agentsEnabled from source profile and saved template', () => {
    const offDraft = draftFromProfile(sampleDetail({ agentsEnabled: false }), null, [], [], SIZES)
    assert.equal(offDraft.agentsEnabled, false)

    const defaultOn = draftFromProfile(sampleDetail({ agentsEnabled: undefined }), null, [], [], SIZES)
    assert.equal(defaultOn.agentsEnabled, true)

    const tpl: ProfileTemplateView = {
      id: 'tpl000000001',
      name: 'Safe account',
      encrypted: false,
      exitKind: 'none',
      resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
      browserEnabled: true,
      browserOs: 'linux',
      browserMatchDevice: true,
      personaEnabled: true,
      agentsEnabled: false,
    }
    const tplDraft = draftFromTemplate(tpl, [], [], SIZES)
    assert.equal(tplDraft.agentsEnabled, false)
    assert.equal(tplDraft.browserEnabled, true)
    assert.equal(tplDraft.personaEnabled, true)
  })

  it('preserves encryptDisk = true when copying an encrypted local profile', () => {
    const draft = draftFromProfile(sampleDetail({ location: 'local', encrypted: true }), null, [], [], SIZES)
    assert.equal(draft.place, 'here')
    assert.equal(draft.encryptDisk, true)
  })
})
