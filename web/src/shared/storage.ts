/* Browser storage of the app: the one module that touches
   `localStorage` and `sessionStorage` (web/README.md).

   - Every key is declared once, in `STORAGE_KEYS`, with its area: `local`
     survives restarts, `session` lives with the tab.
   - Nothing here throws. Storage can be closed (private mode, a webview
     without storage, a blocked site) or full; then a read gives `null` and a
     write gives `false`, and the console carries on with its defaults until
     reload.
   - Code that takes a storage object for its tests (a `StorageLike`) gets
     the real one from `storageArea()` and passes it as the last argument. */

export type StorageArea = 'local' | 'session'

/** The part of the Web Storage API the console uses. */
export type StorageLike = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

declare const declared: unique symbol

/** A key from `STORAGE_KEYS`; other code cannot make one. */
export type StoredKey = {
  readonly area: StorageArea
  readonly name: string
  readonly [declared]: true
}

const local = (name: string) => ({ area: 'local', name }) as StoredKey
const session = (name: string) => ({ area: 'session', name }) as StoredKey

/** Every key the app keeps in the browser: view preferences only, never
 *  work state. */
export const STORAGE_KEYS = {
  // Language and keys: kept by the core now (`settings.json`); read once to
  // move them there (`shared/ui-settings.ts`).
  legacyLang: local('anclav.lang'),
  legacyKeybindings: local('anclav.keybindings'),

  // Layout.
  sidebarCollapsed: local('anclav.sidebar.collapsed'),
  /** Collapsed sidebar folder ids (JSON string[]). */
  sidebarCollapsedFolders: local('anclav.sidebar.folders.collapsed'),
  /** The view last open on each profile's page: `{ [profile id]: view }`. */
  profileViews: local('anclav.profile.views'),
  /** Each profile's workspace layout (`app/workspace-mode-model.ts`): open
   *  terminal slots and file tab paths, never file content or browser URLs. */
  workAreas: local('anclav.panels'),
  /** Resizable bottom `TerminalDrawer` height in pixels. */
  terminalHeight: local('anclav.terminal.height'),
  sidebarWidth: local('anclav.sidebar.width'),
  toolsPanelWidth: local('anclav.tools-panel.width'),
  /** «Files»: dot names listed (`1`) or not (`0`). */
  filesHidden: local('anclav.files.hidden'),
  /** «Files»: a file's long lines wrapped (`1`) or not (`0`). */
  filesWrap: local('anclav.files.wrap'),
  /** Diff view layout preference (`unified` | `split`). */
  diffLayout: local('anclav.diff.layout'),
  /** Diff view whitespace filter (`1` | `0`). */
  diffIgnoreWhitespace: local('anclav.diff.ignoreWhitespace'),
  /** Overview machines list sort order (`activity` | `name` | `running`, legacy). */
  overviewSort: local('anclav.overview.sort'),
  /** Profile organization grouping (`folders` | `status` | `location` | `none`). */
  profileGroupBy: local('anclav.profiles.groupBy'),
  /** Profile organization sort order (`name` | `recent` | `status` | `disk`). */
  profileSortBy: local('anclav.profiles.sortBy'),
  /** Pinned profile ids floated to the top of their group (JSON string[]). */
  pinnedProfiles: local('anclav.profiles.pinned'),
  /** Settings → Appearance (colours, fonts, motion, contrast, pop-ups). */
  appearance: local('anclav.appearance'),
  /** Settings → Integrations: show Remote Servers (`1` | `0`). */
  labsRemoteServers: local('anclav.labs.remoteServers'),
  /** Last direct-remote external editor launched from `ProfileTopBar` (`cursor`, `vscode`, …). */
  lastExternalEditor: local('anclav.external.lastEditor'),
  /** Per-profile Control Hub block visibility overrides (`shared/hub-layout-store.ts`). */
  hubLayout: local('anclav.hub.layout'),
  /** App version dismissed from the sidebar update pill (`shared/app-update-store.ts`). */
  dismissedUpdateVersion: local('anclav.update.dismissed'),
  /** Guest image id dismissed from the sidebar image update pill (`shared/image-update-store.ts`). */
  imageUpdateDismissed: local('anclav.imageUpdate.dismissed'),
  /** Automatic background app update check and download (`1` | `0`, default on). */
  autoUpdate: local('anclav.update.auto'),
  /** Skip the third-party reputation notice before on-demand IP quality checks (`1`). */
  ipQualityConsent: local('anclav.ipQuality.skipNotice'),
  /** Last selected format in the Proxy Library Export modal. */
  proxyExportFormat: local('anclav.proxy.exportFormat'),
  /** Successful non-running -> running profile starts counted toward the one-time GitHub star prompt. */
  starPromptStarts: local('anclav.starPrompt.starts'),
  /** Permanent one-time dismissal flag for the GitHub star prompt (`1`). */
  starPromptDismissed: local('anclav.starPrompt.dismissed'),
  /** Total app launch sessions counted toward calm, earned non-intrusive prompts. */
  appLaunches: local('anclav.app.launches'),
  /** Timestamp (ms since epoch) when the user was first seen for the GitHub star prompt. */
  starPromptFirstSeen: local('anclav.starPrompt.firstSeen'),
  /** Timestamp (ms since epoch) until which the GitHub star prompt is snoozed. */
  starPromptSnoozedUntil: local('anclav.starPrompt.snoozedUntil'),
  /** Number of times the user snoozed the GitHub star prompt (`Later` / `×` / `Escape`). */
  starPromptSnoozeCount: local('anclav.starPrompt.snoozeCount'),
  /** Dismissed host resource pressure notices (`shared/host-pressure.ts`). */
  hostPressureDismissed: local('anclav.hostPressure.dismissed'),
  /** «Processes»: each view's columns, their order, widths and sort
   *  (`features/profile/process-layout.ts`). */
  processColumns: local('anclav.processes.columns'),
  /** «Processes»: the view last shown (`cpu` | `memory` | `disk` | `network`). */
  processTab: local('anclav.processes.tab'),
  /** «Processes»: where the charts are hidden, `panel:<profile id>` or
   *  `window:<profile id>` (JSON string[]). */
  processChartsHidden: local('anclav.processes.chartsHidden'),
  /** Profile home page 3-card metrics block collapsed (`1` | `0`, default expanded). */
  profileMetricsCollapsed: local('anclav.profile.metrics.collapsed'),
  /** Profile home page Browser block collapsed (`1` | `0`, default expanded). */
  profileBrowserCollapsed: local('anclav.profile.browser.collapsed'),
  /** Profile home page Projects block collapsed (`1` | `0`, default expanded). */
  profileProjectsCollapsed: local('anclav.profile.projects.collapsed'),
  /** Profile home page Connected modules block collapsed (`1` | `0`, default expanded). */
  profileModulesCollapsed: local('anclav.profile.modules.collapsed'),
  /** Profile ids whose current automatic-stop notice was dismissed (`shared/stop-notice-store.ts`). */
  dismissedStopNotices: local('anclav.profile.stopNotice.dismissed'),
  /** Transient cross-window toast action signal (`shared/failure-toast.ts`), immediately removed after dispatch. */
  crossWindowToastAction: local('anclav.toast.action'),
  /** First-run 3-step onboarding completed or skipped (`1`). */
  onboardingDone: local('anclav.onboarding.done'),
  /** Last release version shown in the one-time «What's new» dialog (`0.4.0`). */
  seenReleaseHighlights: local('anclav.releaseHighlights.seen'),

  // The preview's stand-in for the core's settings (`api-preview.ts`): it
  // outlives the reload a language change makes.
  previewUi: session('anclav.preview.ui'),
  /** First-run guest-image setup screen dismissed for this app session (`1`). */
  imageGateDismissed: session('anclav.image-gate-dismissed'),
  /** Active step and mode preserved across onboarding language-switch reloads. */
  onboardingDraft: session('anclav.onboarding.draft'),
  /** Marker (`1`) ensuring page reloads within the same app session do not double-count `appLaunches`. */
  appLaunchRecorded: session('anclav.app.launchRecorded'),
} as const

/** The real storage of an area, or `null` when it is closed or there is no
 *  browser (tests, server rendering). */
export function storageArea(area: StorageArea): Storage | null {
  try {
    if (typeof window === 'undefined') return null
    return (area === 'local' ? window.localStorage : window.sessionStorage) ?? null
  } catch {
    // The browser refuses access (private mode, a blocked site).
    return null
  }
}

export function readStored(key: StoredKey, store: StorageLike | null = storageArea(key.area)): string | null {
  try {
    return store?.getItem(key.name) ?? null
  } catch {
    // Closed between the access and the read: as if nothing were kept.
    return null
  }
}

/** `false` when the value was not kept (storage closed or full). */
export function writeStored(key: StoredKey, value: string, store: StorageLike | null = storageArea(key.area)): boolean {
  if (!store) return false
  try {
    store.setItem(key.name, value)
    return true
  } catch {
    // Full or closed: the value lives in the page until reload.
    return false
  }
}

/** `writeStored` of `JSON.stringify(value)`; `false` also when the value
 *  cannot be written as JSON. */
export function writeStoredJson(key: StoredKey, value: unknown, store: StorageLike | null = storageArea(key.area)): boolean {
  let text: string
  try {
    text = JSON.stringify(value)
  } catch {
    // A cycle or a BigInt: nothing sensible to keep.
    return false
  }
  return writeStored(key, text, store)
}

export function removeStored(key: StoredKey, store: StorageLike | null = storageArea(key.area)): boolean {
  if (!store) return false
  try {
    store.removeItem(key.name)
    return true
  } catch {
    // Closed: the record stays; it is read again on the next start.
    return false
  }
}

/** Names kept in an area that start with `prefix`. */
export function storedNames(area: StorageArea, prefix = ''): string[] {
  const store = storageArea(area)
  if (!store) return []
  try {
    return Object.keys(store).filter(name => name.startsWith(prefix))
  } catch {
    // Closed while listing: nothing to report.
    return []
  }
}

/** Removes every record of an area whose name starts with `prefix`. */
export function removeStoredPrefix(area: StorageArea, prefix: string): void {
  const store = storageArea(area)
  for (const name of storedNames(area, prefix)) {
    try { store?.removeItem(name) } catch { /* closed: the rest stays until reload */ }
  }
}
