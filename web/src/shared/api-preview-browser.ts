/* The browser preview's settings (ADR 0013): one persona per profile, kept in
   memory, resolved roughly as the core does it. */
import type {
  AddonPreview, BrowserChange, BrowserFinding, BrowserSettingsView, CoreApi, FontStatus, FontSystem,
  NativeHostStatus, TakenFonts,
} from './api-types'
import { CoreError } from './core-errors'

const kept = new Map<string, BrowserSettingsView>()
const agentPaused = new Map<string, boolean>()
const pending = new Map<string, AddonPreview>()
const DEFAULT_EXTENSION_ID = 'cldmgddemipohbgefdbgjdemdgcoedcc'
const DEFAULT_FIREFOX_ID = 'transfer@anclav.dev'

let nativeHost: NativeHostStatus = {
  cliReady: true,
  wrapperInstalled: false,
  extensionAvailable: true,
  extensionDisplayPath: '~/anclav/extensions/session-transfer',
  defaultExtensionId: DEFAULT_EXTENSION_ID,
  defaultFirefoxId: DEFAULT_FIREFOX_ID,
  browsers: [
    { id: 'chrome', label: 'Google Chrome', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
    { id: 'brave', label: 'Brave', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
    { id: 'chromium', label: 'Chromium', kind: 'chrome', installed: false, validWrapper: false, allowedId: null },
    { id: 'firefox', label: 'Firefox', kind: 'firefox', installed: false, validWrapper: false, allowedId: null },
  ],
}

function of(id: string): BrowserSettingsView {
  let v = kept.get(id)
  if (!v) {
    v = {
      settings: {
        width: 1920, height: 1080, os: 'auto', languages: 'auto', timezone: 'auto', geolocation: 'auto',
        auto_geo: true, webrtc: 'auto', noise: { canvas: true, audio: true, text: true }, webgl: 'auto',
        fonts: 'auto', cores: 'auto', media: 'auto', voices: 'auto', dnt: false, start_pages: [],
        restore_session: true, theme: 'dark', ublock_enabled: false, agent_control: false, addons: [],
      },
      resolved: {
        languages: ['de-DE', 'de'], timezone: 'Europe/Berlin', cores: 4, fonts: 287, mics: 1, cams: 0, speakers: 1,
        webgl: null, voices: 0, webrtcIp: '198.51.100.42', geoLat: 52.52, geoLon: 13.405,
      },
      findings: [],
      stale: false,
      machineRunning: true,
      browserRunning: true,
      fonts: null,
      choices: {
        screens: [[1920, 1080], [1366, 768], [1536, 864], [1440, 900], [1600, 900], [2560, 1440]],
        fontGroups: ['libreoffice', 'distro-i18n', 'meslo', 'dev', 'web'],
        webglPairs: [{ vendor: 'Mesa', renderer: 'llvmpipe, or similar' }],
        machineCores: 4,
        mediaMax: 4,
      },
    }
    kept.set(id, v)
  }
  return v
}

function change(id: string, c: BrowserChange): BrowserSettingsView {
  const v = of(id)
  const s = { ...v.settings }
  switch (c.setting) {
    case 'screen': [s.width, s.height] = c.value; break
    case 'noisePreset': {
      const on = c.value === 'standard'
      s.noise = { canvas: on, audio: on, text: on }
      break
    }
    case 'canvas': case 'audio': case 'text': s.noise = { ...s.noise, [c.setting]: c.value }; break
    case 'autoGeo': s.auto_geo = c.value; break
    case 'webRtc': s.webrtc = c.value; break
    case 'webGl': s.webgl = c.value; break
    case 'startPages': s.start_pages = c.value; break
    case 'restoreSession': s.restore_session = c.value; break
    case 'ublock': s.ublock_enabled = c.value; break
    case 'agentControl': s.agent_control = c.value; break
    default: Object.assign(s, { [c.setting]: c.value })
  }
  const os = s.os === 'auto' ? 'linux' : s.os.custom
  const findings: BrowserFinding[] = typeof s.cores === 'object' && s.cores.custom > v.choices.machineCores
    ? [{ setting: 'cores', level: 'block', code: 'coresAboveMachine', machine: v.choices.machineCores }]
    : []
  if (os !== 'linux') findings.push({ setting: 'system', level: 'warn', code: 'claimedSystem', os })
  const fonts = os === 'linux' ? null : v.fonts?.os === os ? v.fonts : notTaken(os)
  const next = { ...v, settings: s, findings, fonts, stale: true }
  kept.set(id, next)
  return next
}

function notTaken(os: FontSystem): FontStatus {
  const markers = os === 'windows' ? ['Segoe UI', 'Tahoma', 'Cambria Math', 'Nirmala UI'] : ['Helvetica Neue']
  return { os, taken: false, families: 0, base: os === 'windows' ? 124 : 368, baseFound: 0, missing: markers }
}

function take(id: string, system: FontSystem): TakenFonts {
  const v = of(id)
  const fonts: FontStatus = { ...notTaken(system), taken: true, families: 290, baseFound: notTaken(system).base - 2,
    missing: ['Apple Braille', 'Zapfino'] }
  const next = { ...v, fonts }
  kept.set(id, next)
  return { noneFound: false, view: next }
}

function samplePreview(name: string): AddonPreview {
  const token = `preview-${Date.now()}`
  const preview: AddonPreview = {
    token, id: name.toLowerCase().replace(/[^a-z0-9]+/g, '-'), name, version: '1.0.0',
    permissions: ['storage', 'tabs'], hostPermissions: ['<all_urls>'], size: 128 * 1024,
  }
  pending.set(token, preview)
  return preview
}

function sampleCookieImportPreview(id: string) {
  return {
    token: `cookie-import-${Date.now()}`,
    fileName: 'browser-session.json',
    format: 'session_bundle' as const,
    totalCookies: 14,
    droppedEntries: 1,
    expiredCount: 2,
    domains: [
      { domain: 'github.com', count: 8 },
      { domain: 'claude.ai', count: 6 },
    ],
    omittedDomains: 0,
    fingerprint: {
      os: 'linux',
      userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:135.0) Gecko/20100101 Firefox/135.0',
      screen: [1920, 1080] as [number, number],
      timezone: 'Europe/Berlin',
      locale: 'de-DE',
      cores: 4,
      webglVendor: null,
      webglRenderer: null,
      exitCountry: 'DE',
    },
    browserRunning: of(id).browserRunning,
  }
}

function sampleCookieExportPreview(id: string) {
  const v = of(id)
  return {
    token: `cookie-export-${Date.now()}`,
    totalCookies: 14,
    domains: [
      { domain: 'github.com', count: 8 },
      { domain: 'claude.ai', count: 6 },
    ],
    omittedDomains: 0,
    snapshot: {
      os: v.settings.os === 'auto' ? 'linux' : v.settings.os.custom,
      userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:135.0) Gecko/20100101 Firefox/135.0',
      screen: [v.settings.width, v.settings.height] as [number, number],
      availScreen: [v.settings.width, v.settings.height - 40] as [number, number],
      timezone: v.resolved.timezone,
      locale: v.resolved.languages[0] ?? 'en-US',
      languages: v.resolved.languages,
      cores: v.resolved.cores,
      webglVendor: null,
      webglRenderer: v.resolved.webgl,
      hostname: 'node-de-01',
      arch: 'x86_64',
      exitCountry: 'DE',
    },
  }
}

export function previewBrowserApi(later: <T>(value: T) => Promise<T>): Pick<CoreApi,
  'browserSettings' | 'changeBrowser' | 'newFingerprint' | 'matchBrowserDevice' | 'importCookies' | 'exportCookies'
  | 'previewCookieImport' | 'commitCookieImport' | 'discardCookieSession' | 'prepareCookieExport'
  | 'saveCookieExport' | 'copyBrowserExport' | 'clearBrowserData' | 'takeBrowserFonts' | 'pickBrowserAddon'
  | 'fetchBrowserAddon' | 'installBrowserAddon' | 'setBrowserAddonEnabled' | 'removeBrowserAddon'
  | 'nativeHostStatus' | 'installNativeHost' | 'uninstallNativeHost' | 'revealExtensionFolder'
  | 'openViewWs' | 'browserAgentStatus' | 'browserAgentStop' | 'browserAgentResume'> {
  return {
    openViewWs: () => Promise.reject(new CoreError({ kind: 'notRunning', code: 'notRunning' })),
    browserAgentStatus: id => {
      const pid = id ?? 'work'
      const enabled = of(pid).settings.agent_control
      const paused = agentPaused.get(pid) ?? false
      return later({ enabled, active: false, paused })
    },
    browserAgentStop: (id, disable) => {
      const pid = id ?? 'work'
      agentPaused.set(pid, true)
      if (disable) change(pid, { setting: 'agentControl', value: false })
      return later({ enabled: of(pid).settings.agent_control, active: false, paused: true })
    },
    browserAgentResume: id => {
      const pid = id ?? 'work'
      agentPaused.set(pid, false)
      return later({ enabled: of(pid).settings.agent_control, active: false, paused: false })
    },
    takeBrowserFonts: (id, system) => later(take(id, system)),
    browserSettings: id => later(of(id)),
    changeBrowser: (id, c) => later(change(id, c)),
    newFingerprint: id => later(of(id)),
    matchBrowserDevice: id => {
      kept.delete(id)
      return later(of(id))
    },
    importCookies: () => later({ cookies: 12, dropped: 1 }),
    exportCookies: () => later(12),
    previewCookieImport: id => later(sampleCookieImportPreview(id)),
    commitCookieImport: (id, _token, selectedDomains, _excludedDomains, applyFingerprint) => later({
      cookies: selectedDomains ? selectedDomains.length * 6 : 14,
      dropped: 1,
      alignedFields: applyFingerprint ? ['timezone', 'locale'] : [],
      view: of(id),
    }),
    discardCookieSession: () => later(undefined),
    prepareCookieExport: id => later(sampleCookieExportPreview(id)),
    saveCookieExport: (_id, _token, _format, selectedDomains) =>
      later(selectedDomains ? selectedDomains.length * 6 : 14),
    copyBrowserExport: (_id, token, _format, selectedDomains) =>
      later(token ? (selectedDomains ? selectedDomains.length * 6 : 14) : 0),
    clearBrowserData: () => later(undefined),
    pickBrowserAddon: () => later(samplePreview('Sample Extension')),
    fetchBrowserAddon: source => later(samplePreview(source.split('/').filter(Boolean).pop() ?? 'Extension')),
    installBrowserAddon: (id, token) => {
      const v = of(id)
      const p = pending.get(token)
      const next = p ? {
        ...v,
        stale: true,
        settings: {
          ...v.settings,
          addons: [...v.settings.addons, { id: p.id, name: p.name, version: p.version, sha256: '0'.repeat(64), enabled: true }],
        },
      } : v
      kept.set(id, next)
      return later(next)
    },
    setBrowserAddonEnabled: (id, addonId, enabled) => {
      const v = of(id)
      const next = {
        ...v,
        stale: true,
        settings: { ...v.settings, addons: v.settings.addons.map(a => (a.id === addonId ? { ...a, enabled } : a)) },
      }
      kept.set(id, next)
      return later(next)
    },
    removeBrowserAddon: (id, addonId) => {
      const v = of(id)
      const next = {
        ...v,
        stale: true,
        settings: { ...v.settings, addons: v.settings.addons.filter(a => a.id !== addonId) },
      }
      kept.set(id, next)
      return later(next)
    },
    nativeHostStatus: () => later({ ...nativeHost, browsers: nativeHost.browsers.map(b => ({ ...b })) }),
    installNativeHost: (chromeId, firefoxId) => {
      const cid = chromeId?.trim() || null
      const fid = firefoxId?.trim() || DEFAULT_FIREFOX_ID
      if (cid !== null && !/^[a-p]{32}$/.test(cid)) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'nativeHostValue', params: { why: 'chromeId' } }))
      }
      nativeHost = {
        ...nativeHost,
        wrapperInstalled: true,
        browsers: nativeHost.browsers.map(b => (b.kind === 'firefox'
          ? { ...b, installed: true, validWrapper: true, allowedId: fid }
          : cid
            ? { ...b, installed: true, validWrapper: true, allowedId: cid }
            : { ...b })),
      }
      return later({ ...nativeHost, browsers: nativeHost.browsers.map(b => ({ ...b })) })
    },
    uninstallNativeHost: () => {
      nativeHost = {
        ...nativeHost,
        wrapperInstalled: false,
        browsers: nativeHost.browsers.map(b => ({ ...b, installed: false, validWrapper: false, allowedId: null })),
      }
      return later({ ...nativeHost, browsers: nativeHost.browsers.map(b => ({ ...b })) })
    },
    revealExtensionFolder: () => later(undefined),
  }
}
