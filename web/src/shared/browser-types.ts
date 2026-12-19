/* The profile browser's settings and data as the core hands them (ADR 0013;
   apps/desktop/src/browser_settings.rs, the domain's `BrowserPersona`,
   `BrowserChange` and `BrowserFinding`). */
import type { CoreErrorData } from './core-error-types'

/** Whether a profile can open a page in its own browser right now (`views.rs` `BrowserCap`). */
export type BrowserCap = 'ready' | 'needsRestart' | 'notInstalled' | 'noLayer' | 'onServer'

/** «Auto» (follows the machine) or a value the person chose. */
export type Setting<T> = 'auto' | { custom: T }

export type BrowserMedia = { mics: number; cams: number; speakers: number }

/** How the browser looks, its own frame and what pages are told. */
export type BrowserTheme = 'dark' | 'light'

/** The system the browser claims; «Auto» is Linux, what the machine is. */
export type BrowserOs = 'linux' | 'windows' | 'macos'
/** A system whose fonts come from the person's own. */
export type FontSystem = 'windows' | 'macos'
/** High-level noise mode for canvas, audio and text metrics. */
export type NoisePreset = 'standard' | 'off'

export type WebGlPairChoice = { vendor: string; renderer: string }

/** An extension installed in the profile's browser. */
export type BrowserAddon = {
  id: string
  name: string
  version: string
  sha256: string
  enabled: boolean
}

/** Host-side manifest preview before installing an extension into the guest. */
export type AddonPreview = {
  token: string
  id: string
  name: string
  version: string
  permissions: string[]
  hostPermissions: string[]
  size: number
}

/** What the person's fonts of a system hold of its set (the domain's `FontStatus`). */
export type FontStatus = {
  os: FontSystem
  taken: boolean
  families: number
  base: number
  baseFound: number
  /** Of the base, what is missing: the families pages look for first. */
  missing: string[]
}

/** Fonts taken: `noneFound` when the folder had none of the system's. */
export type TakenFonts = { noneFound: boolean; view: BrowserSettingsView }

/** The persona as it is kept (the domain's field names). */
export type BrowserSettings = {
  width: number
  height: number
  os: Setting<BrowserOs>
  languages: Setting<string[]>
  timezone: Setting<string>
  geolocation: Setting<{ lat: number; lon: number }>
  auto_geo: boolean
  webrtc: 'auto' | 'off'
  noise: { canvas: boolean; audio: boolean; text: boolean }
  webgl: Setting<{ vendor: string; renderer: string }>
  fonts: Setting<string[]>
  cores: Setting<number>
  media: Setting<BrowserMedia>
  voices: Setting<'speech_dispatcher'>
  dnt: boolean
  start_pages: string[]
  restore_session: boolean
  theme: BrowserTheme
  ublock_enabled: boolean
  agent_control: boolean
  addons: BrowserAddon[]
}

/** One setting changed. */
export type BrowserChange =
  | { setting: 'os'; value: Setting<BrowserOs> }
  | { setting: 'screen'; value: [number, number] }
  | { setting: 'languages'; value: Setting<string[]> }
  | { setting: 'timezone'; value: Setting<string> }
  | { setting: 'geolocation'; value: Setting<{ lat: number; lon: number }> }
  | { setting: 'autoGeo'; value: boolean }
  | { setting: 'webRtc'; value: 'auto' | 'off' }
  | { setting: 'noisePreset'; value: NoisePreset }
  | { setting: 'canvas' | 'audio' | 'text' | 'dnt' | 'restoreSession' | 'ublock' | 'agentControl'; value: boolean }
  | { setting: 'fonts'; value: Setting<string[]> }
  | { setting: 'webGl'; value: Setting<{ vendor: string; renderer: string }> }
  | { setting: 'cores'; value: Setting<number> }
  | { setting: 'media'; value: Setting<BrowserMedia> }
  | { setting: 'voices'; value: Setting<'speech_dispatcher'> }
  | { setting: 'startPages'; value: string[] }
  | { setting: 'theme'; value: BrowserTheme }

export type BrowserFindingRow =
  | 'system' | 'webGl' | 'fonts' | 'voices' | 'cores' | 'languages' | 'geolocation' | 'webRtc' | 'canvas' | 'audio'
  | 'text'

/** A broken rule: `block` is refused (and «Auto» is used), `warn` is shown on its row. */
export type BrowserFinding = { setting: BrowserFindingRow; level: 'block' | 'warn' } & (
  | { code: 'claimedSystem'; os: BrowserOs }
  | { code: 'otherSystem' }
  | { code: 'coresAboveMachine'; machine: number }
  | { code: 'coresUncommon'; cores: number }
  | { code: 'languageZone' | 'geoZone'; zone: string; country: string }
  | { code: 'webRtcOff' | 'noiseOff' }
)

export type BrowserSettingsView = {
  settings: BrowserSettings
  /** What «Auto» and the choices come to on the machine. */
  resolved: {
    languages: string[]
    timezone: string
    cores: number
    fonts: number
    mics: number
    cams: number
    speakers: number
    /** The renderer the browser names; `null`: its own, software. */
    webgl: string | null
    voices: number
    /** Public exit IP exposed via WebRTC when on Auto; `null` when unknown. */
    webrtcIp: string | null
    /** Auto-derived geolocation coordinates when Auto + autoGeo + exit country. */
    geoLat: number | null
    geoLon: number | null
  }
  findings: BrowserFinding[]
  /** The browser runs with settings from before a change. */
  stale: boolean
  machineRunning: boolean
  browserRunning: boolean
  /** The claimed system's screens, WebGL pairs and font groups. */
  choices: {
    screens: [number, number][]
    fontGroups: string[]
    webglPairs: WebGlPairChoice[]
    machineCores: number
    mediaMax: number
  }
  /** Windows or macOS: what the person's fonts of it hold. */
  fonts: FontStatus | null
}

export type CookieFormat = 'json' | 'netscape'
export type CookieExportFormat = 'json' | 'netscape' | 'bundle'
export type CookieImportFormat = 'json' | 'netscape' | 'session_bundle'
export type ClearKind = 'cookies' | 'cache' | 'site_data' | 'history'
export type ImportedCookies = { cookies: number; dropped: number }

export type CookieDomainCount = { domain: string; count: number }

export type BrowserDeviceSnapshot = {
  os: string
  userAgent: string
  screen: [number, number]
  availScreen: [number, number]
  timezone: string
  locale: string
  languages: string[]
  cores: number
  webglVendor: string | null
  webglRenderer: string | null
  hostname: string
  arch: string
  exitCountry: string | null
}

export type ImportedFingerprint = {
  os: string | null
  userAgent: string | null
  screen: [number, number] | null
  timezone: string | null
  locale: string | null
  cores: number | null
  webglVendor: string | null
  webglRenderer: string | null
  exitCountry: string | null
}

export type CookieImportPreview = {
  token: string
  fileName: string
  format: CookieImportFormat
  totalCookies: number
  droppedEntries: number
  expiredCount: number
  domains: CookieDomainCount[]
  omittedDomains: number
  fingerprint: ImportedFingerprint | null
  browserRunning: boolean
}

export type CommitCookieImportResult = {
  cookies: number
  dropped: number
  alignedFields: string[]
  view: BrowserSettingsView
}

export type CookieExportPreview = {
  token: string
  totalCookies: number
  domains: CookieDomainCount[]
  omittedDomains: number
  snapshot: BrowserDeviceSnapshot
}

/** The browser's virtual screen limits and initial window geometry: live VNC
 *  resizing is strictly clamped to `<= avail` so `inner <= outer <= avail <= screen`. */
export type ShownWindow = {
  screen: [number, number]
  avail: [number, number]
  window: [number, number, number, number]
}

/** A browser view's profile, as its window or embedded pane shows it. */
export type BrowserWindowState = {
  /** Profile id (present on events from the desktop core; lets `main` route updates). */
  id?: string
  name: string
  /** The start of the browser that runs and takes pages, if one does: a new
   *  one has a screen of its own. */
  run: number | null
  /** Why the browser did not start, as the machine last said; a failure from
   *  before the window asked is forgotten as it asks. */
  failed: CoreErrorData | null
  /** The profile's «Restore the last session», on the page's own request only
   *  (not on state events): off means closing loses its tabs. */
  restoreSession?: boolean
  /** Minutes unused before the machine closed the browser automatically. */
  closedIdle?: number
}

/** What the browser's screen view receives, in order. */
export type ViewEvent = { kind: 'data'; data: ArrayBuffer } | { kind: 'closed' }

/** A browser screen opened by `openView`: bytes to it (raw), and closing it. */
export type ViewHandle = {
  write(data: Uint8Array): Promise<void>
  close(): Promise<void>
}

/** Single-use loopback binary WebSocket endpoint for zero-base64 VNC streaming. */
export type ViewWsInfo = {
  url: string
  local: boolean
}

/** Runtime status of AI agent control for a profile's running browser (ADR 0031). */
export type AgentBrowserStatus = {
  enabled: boolean
  active: boolean
  paused: boolean
  lastActionAtMs?: number
  lastAction?: string
}

/** Registration status of one desktop browser's Native Messaging host (`browser_transfer.rs`). */
export type BrowserHostStatus = {
  id: string
  label: string
  kind: 'chrome' | 'firefox'
  installed: boolean
  validWrapper: boolean
  allowedId: string | null
  /** The browser is installed on this computer. */
  present: boolean
  /** What the extension last said to anclav from this browser: its version,
   *  whether it talked within the last day (not: the browser was not open
   *  since, or it was removed), and whether it is `silent`: the browser runs
   *  and it has not talked when due (removed); `null`: never. */
  seen: { version: string; lately: boolean; silent: boolean } | null
  /** Its extensions page (`chrome://extensions`, `edge://extensions`, `about:debugging#…`). */
  extensionsPage: string
}

/** How far `openBrowserExtensions` opened a browser (`browser_page.rs`): at its
 *  extensions page, or only the browser (it cannot be sent there). */
export type OpenedBrowser = 'page' | 'browser'

/** An installed browser's own icon (`browser_apps.rs`). */
export type BrowserIcon = { id: string; iconDataUrl: string }

/** Native Messaging host installation status and bundled extension location (`browser_transfer.rs`). */
export type NativeHostStatus = {
  cliReady: boolean
  wrapperInstalled: boolean
  extensionAvailable: boolean
  extensionDisplayPath: string | null
  /** The extension's folder in full, for Chromium browsers' folder picker. */
  extensionPath: string | null
  /** The extension's Firefox manifest in full, for Firefox's file picker. */
  firefoxManifestPath: string | null
  /** The version of the extension the app keeps now (null: not made yet). */
  extensionVersion: string | null
  browsers: BrowserHostStatus[]
  defaultExtensionId?: string
  defaultFirefoxId: string
  /** Every extension id the browsers let reach anclav, Chrome's first. */
  allowedIds: AllowedExtensionId[]
}

/** One extension id a browser lets reach anclav; `own`: anclav's own copy carries it, so it stays. */
export type AllowedExtensionId = { id: string; kind: 'chrome' | 'firefox'; own: boolean }

/** How a profile's browser stands, as its row in the list says (ADR 0009). */
export type BrowserSummary = {
  /** A program in the machine asked for a page while its browser was closed. */
  browserWaiting?: boolean
  /** The page that waits, and how many pages programs in the machine asked for since boot. */
  browserPage?: string
  browserOpened?: number
  /** The browser runs in the machine. */
  browserOpen?: boolean
  /** The machine closed it, not the person, after nothing used it for this
   *  many minutes; null when it did not. */
  browserClosedIdle?: number | null
  /** It ended with an error (or did not start), until it is opened again. */
  browserFailed?: boolean
  /** How many times its open tabs changed; `browserTabs` is asked again when it moves. */
  browserTabs?: number
}

/** One of the browser's open tabs: its icon is the one the browser shows for
 *  it (a small `data:` picture), none when the page has none. */
export type BrowserTab = {
  title: string
  url: string
  icon?: string
  active: boolean
  sleeping: boolean
}

/** The browser's open tabs in its order; `total` counts them all, those
 *  past the list's cap included. */
export type BrowserTabs = {
  tabs: BrowserTab[]
  total: number
}

/** Result of one-click background browser installation on a DirectHost VPS. */
export type DirectBrowserInstallResult =
  | { status: 'installed' }
  | { status: 'needsSudo'; command: string }
