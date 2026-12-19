/* The profile's «Browser» tab as the core serves it (apps/desktop/src/
   browser_settings.rs; ADR 0013); part of `api-types.ts`. */
import type {
  AddonPreview, AgentBrowserStatus, BrowserChange, BrowserIcon, BrowserSettingsView, BrowserTabs, BrowserWindowState,
  ClearKind,
  CommitCookieImportResult, CookieExportFormat, CookieExportPreview, CookieFormat, CookieImportPreview,
  DirectBrowserInstallResult,
  FontSystem, ImportedCookies, NativeHostStatus, OpenedBrowser, ShownWindow, TakenFonts, ViewEvent, ViewHandle, ViewWsInfo,
} from './browser-types'

export type BrowserSettingsApi = {
  /** The person's own action: opens the profile's standalone browser window, or raises
   *  the open one, with a page if given (detaches any embedded view first). */
  browserShow(id: string, url?: string): Promise<void>
  /** Starts the profile's browser (derived from window label in standalone windows;
   *  explicit `profileId` when called from `main`). */
  browserOpen(profileId?: string, url?: string): Promise<ShownWindow>
  /** Closes an embedded profile browser in the machine when its tab closes. */
  browserClose(profileId: string): Promise<void>
  /** Restarts the profile's browser in place (closes cleanly, then reopens). */
  browserRestart(id: string): Promise<void>
  /** Notifies the desktop core that an embedded browser pane was hidden or unmounted. */
  browserEmbeddedHidden(id: string): Promise<void>
  /** Installs browser dependencies and Camoufox in the background on a DirectHost VPS. */
  browserInstallVps(profileId: string): Promise<DirectBrowserInstallResult>
  /** Docks a standalone browser window back into the main window's work area (its «✕»). */
  browserDock(profileId?: string): Promise<void>
  /** Closes a standalone browser window while keeping the guest browser running. */
  browserHide(): Promise<void>
  /** The browser's open tabs; none while it is closed. Asked again when the
   *  profile's `browserTabs` moves. */
  browserTabs(id: string): Promise<BrowserTabs>
  /** The profile's browser state; changes come by `onBrowserState`. */
  browserState(profileId?: string): Promise<BrowserWindowState>
  /** On ⌘V in a browser view: the computer's clipboard text for its browser. */
  browserPaste(): Promise<string>
  /** Right after ⌘C or ⌘X in a browser view: copied text for the computer's clipboard. */
  browserCopy(text: string): Promise<void>
  /** Connects to the profile's browser screen; bytes come through `onEvent`. */
  openView(onEvent: (e: ViewEvent) => void, profileId?: string): Promise<ViewHandle>
  /** Opens a single-use loopback binary WebSocket bridged directly to `view.sock`. */
  openViewWs(profileId?: string): Promise<ViewWsInfo>
  /** Reads AI agent browser control state for this profile (enabled/active/paused). */
  browserAgentStatus(profileId?: string): Promise<AgentBrowserStatus>
  /** Immediately pauses (and optionally disables) AI agent browser control. */
  browserAgentStop(profileId?: string, disable?: boolean): Promise<AgentBrowserStatus>
  /** Resumes paused AI agent browser control for this profile. */
  browserAgentResume(profileId?: string): Promise<AgentBrowserStatus>
  /** Profile browser state updates (for standalone windows and embedded `main` panes). */
  onBrowserState(listener: (state: BrowserWindowState) => void): () => void
  /** In a standalone browser window: the person asked for a page in it. */
  onBrowserPage(listener: () => void): () => void
  /** In `main`: a profile's browser popped out into a standalone window. */
  onBrowserPoppedOut(listener: (payload: { id: string }) => void): () => void
  /** In `main`: a standalone browser window docked into the right panel. */
  onBrowserDock(listener: (payload: { id: string }) => void): () => void
  /** The «Browser» tab: the browser's settings and what they come to. */
  browserSettings(id: string): Promise<BrowserSettingsView>
  /** One setting; a value the machine cannot back is refused. Applies at the browser's next start. */
  changeBrowser(id: string, change: BrowserChange): Promise<BrowserSettingsView>
  newFingerprint(id: string): Promise<BrowserSettingsView>
  /** Resets browser overrides to Auto and aligns device timezone/locale with the exit. */
  matchBrowserDevice(id: string, alignExit: boolean): Promise<BrowserSettingsView>
  /** Asks for a cookie file (`title` on the panel); `null` when the person closed it. */
  importCookies(id: string, title: string): Promise<ImportedCookies | null>
  /** Asks where to save the cookies; how many, or `null` when the person closed it. */
  exportCookies(id: string, format: CookieFormat, title: string): Promise<number | null>
  /** Picks a cookie file or session bundle and previews it safely on the host. */
  previewCookieImport(id: string, title: string): Promise<CookieImportPreview | null>
  /** Commits a previewed cookie import with optional domain filtering & fingerprint alignment. */
  commitCookieImport(
    id: string,
    token: string,
    selectedDomains: string[] | null,
    excludedDomains: string[] | null,
    applyFingerprint: boolean,
    closeBrowserIfOpen: boolean,
  ): Promise<CommitCookieImportResult>
  /** Discards an opaque cookie import/export session token from host memory. */
  discardCookieSession(token: string): Promise<void>
  /** Loads live cookies (works while browser is open) and browser + device snapshot. */
  prepareCookieExport(id: string): Promise<CookieExportPreview>
  /** Saves a prepared cookie export to a user-chosen private file; `null` when cancelled. */
  saveCookieExport(
    id: string,
    token: string,
    format: CookieExportFormat,
    selectedDomains: string[] | null,
    excludedDomains: string[] | null,
    includeSnapshot: boolean,
    title: string,
  ): Promise<number | null>
  /** Copies browser & device snapshot (`token = null`, works while stopped) or cookie export. */
  copyBrowserExport(
    id: string,
    token: string | null,
    format: CookieExportFormat | null,
    selectedDomains: string[] | null,
    excludedDomains: string[] | null,
    includeSnapshot: boolean,
  ): Promise<number>
  clearBrowserData(id: string, kinds: ClearKind[], closeBrowserIfOpen?: boolean): Promise<void>
  /** Takes the fonts of a Windows or macOS persona from the person's own: this
   *  computer's (macOS), or a folder they pick (Windows; `title` on its panel).
   *  `null` when they closed the panel. */
  takeBrowserFonts(id: string, system: FontSystem, title: string): Promise<TakenFonts | null>
  /** Picks a local `.xpi` file and inspects its `manifest.json` on the host. */
  pickBrowserAddon(title: string): Promise<AddonPreview | null>
  /** Downloads an extension from Firefox Add-ons (URL or slug) and inspects its manifest. */
  fetchBrowserAddon(source: string): Promise<AddonPreview>
  /** Installs a previewed extension into the profile's guest machine (optionally closing an open browser first). */
  installBrowserAddon(id: string, token: string, closeBrowserIfOpen?: boolean): Promise<BrowserSettingsView>
  setBrowserAddonEnabled(id: string, addonId: string, enabled: boolean): Promise<BrowserSettingsView>
  removeBrowserAddon(id: string, addonId: string, closeBrowserIfOpen?: boolean): Promise<BrowserSettingsView>
  /** Native Messaging host status for 1-click browser session transfer. */
  nativeHostStatus(): Promise<NativeHostStatus>
  /** Installs or updates the Native Messaging host wrapper and browser manifests. */
  installNativeHost(chromeId: string | null, firefoxId: string | null): Promise<NativeHostStatus>
  /** Removes all installed Native Messaging manifests and the wrapper script. */
  uninstallNativeHost(): Promise<NativeHostStatus>
  /** Reveals the session-transfer extension's folder (brought up to date first) in Finder. */
  revealExtensionFolder(): Promise<void>
  /** Opens an installed browser (`chrome`, `brave`, `firefox`…) at its extensions page when it can be
   *  sent there, else only the browser; says which. */
  openBrowserExtensions(browser: string): Promise<OpenedBrowser>
  /** The own icons of the browsers installed here (one without an icon is left out). */
  browserIcons(): Promise<BrowserIcon[]>
}
