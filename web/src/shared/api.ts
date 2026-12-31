/* The one way the UI reaches the core: typed wrappers over the desktop app's
   Tauri commands (`apps/desktop/src`) and events. Outside Tauri (`VITE_PREVIEW=1`)
   sample data (`api-preview.ts`) answers instead; release builds omit samples. */
import { Channel, invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { CoreApi, CoreErrorData, CoreErrorKind, ProcessEvent, TerminalEvent, TransferEvent, ViewEvent } from './api-types'
import { coreHostApi } from './api-core-host'
import { coreToolsApi } from './api-core-tools'
import { CoreError, errorDetail } from './core-errors'
import { isWindowsDesktop, routeWindowsCommand } from './win-bridge'
import { winTransferCall, winWatchProcesses } from './win-stream-bridge'

export type * from './api-types'
export { CoreError, errorDetail, errorField } from './core-errors'

/** The kind of any error a call rejected with; `failed` for one the core did not type. */
export function errorKind(error: unknown): CoreErrorKind {
  return error instanceof CoreError ? error.kind : 'failed'
}

export function errorMessage(error: unknown): string {
  return error instanceof Error ? error.message : String(error)
}

const LOG_COMMAND = 'log_error'

/** A command; bytes (a `Uint8Array`) go as its raw request body, with what
 *  else it needs in `headers`. */
async function call<T>(command: string, args?: Record<string, unknown> | Uint8Array, headers?: Record<string, string>): Promise<T> {
  try {
    const routed = isWindowsDesktop() ? routeWindowsCommand(command, args, headers) : { command, args, headers }
    return await invoke<T>(routed.command, routed.args, routed.headers && { headers: routed.headers })
  } catch (e: unknown) {
    const raw = e as Partial<CoreErrorData> | string
    const error = typeof raw === 'object' && raw && raw.kind && raw.code
      ? new CoreError(raw as CoreErrorData)
      : new CoreError({ kind: 'failed', code: 'internal', params: { detail: errorMessage(e) } })
    const detail = errorDetail(error)
    if (detail !== null) {
      invoke(LOG_COMMAND, { command, detail }).catch(() => { console.error(`anclav: ${command}:`, detail) })
    }
    throw error
  }
}

function subscribe<T>(event: string, listener: (payload: T) => void): () => void {
  let stop: (() => void) | null = null
  let stopped = false
  void listen<T>(event, e => listener(e.payload)).then(unlisten => {
    if (stopped) unlisten()
    else stop = unlisten
  })
  return () => {
    stopped = true
    stop?.()
  }
}

/** A stream from the core: raw bytes come as `ArrayBuffer`s (`bridge::send_bytes`),
 *  its other events as objects, all in the order they were sent. */
function byteStream<E extends object>(onBytes: (bytes: ArrayBuffer) => void, onEvent: (e: E) => void): Channel<ArrayBuffer | E> {
  const events = new Channel<ArrayBuffer | E>()
  events.onmessage = m => { if (m instanceof ArrayBuffer) onBytes(m); else onEvent(m) }
  return events
}

function progress(onProgress: (e: TransferEvent) => void): Channel<TransferEvent> {
  const events = new Channel<TransferEvent>()
  events.onmessage = onProgress
  return events
}

const coreApi: CoreApi = {
  listProfiles: () => call('list_profiles'),
  listFolders: () => call('list_folders'),
  createFolder: (name, color) => call('create_folder', { name, color }),
  updateFolder: (id, name, color) => call('update_folder', { id, name, color }),
  deleteFolder: id => call('delete_folder', { id }),
  setProfileFolder: (profileId, folderId) => call('set_profile_folder', { profileId, folderId }),
  listTemplates: () => call('list_templates'),
  saveTemplate: template => call('save_template', { template }),
  deleteTemplate: id => call('delete_template', { id }),
  getProfile: id => call('get_profile', { id }),
  cpuModels: () => call('cpu_models'),
  deviceChoices: () => call('device_choices'),
  drawDevice: () => call('draw_device'),
  createProfile: (name, device, resources, exit, server, folder = null, encrypted = false, personaEnabled = false, agentsEnabled = true, wireguardToken = null, vaultEnabled = false, runtimeMode = null) =>
    call('create_profile', { name, device, resources, exit, server, runtimeMode, folder, encrypted, personaEnabled, agentsEnabled, vaultEnabled, wireguardToken }),
  setPersonaEnabled: (id, enabled) => call('set_persona_enabled', { id, enabled }),
  setAgentsEnabled: (id, enabled) => call('set_agents_enabled', { id, enabled }),
  setVaultEnabled: (id, enabled) => call('set_vault_enabled', { id, enabled }),
  listVaultEntries: id => call('list_vault_entries', { id }),
  revealVaultEntry: (id, entryId) => call('reveal_vault_entry', { id, entryId }),
  addVaultEntry: (id, input) => call('add_vault_entry', { id, input }),
  updateVaultEntry: (id, entryId, input) => call('update_vault_entry', { id, entryId, input }),
  deleteVaultEntry: (id, entryId) => call('delete_vault_entry', { id, entryId }),
  vaultTotpCode: (id, entryId) => call('vault_totp_code', { id, entryId }),
  copyVaultField: (id, entryId, field) => call('copy_vault_field', { id, entryId, field }),
  pasteVaultFieldToBrowser: (profileId, entryId, field) => call('paste_vault_field_to_browser', { profileId, entryId, field }),
  listBrowserLogins: id => call('list_browser_logins', { id }),
  revealBrowserLogin: (id, loginId) => call('reveal_browser_login', { id, loginId }),
  copyBrowserLogin: (id, loginId, field) => call('copy_browser_login', { id, loginId, field }),
  saveBrowserLoginToVault: (id, loginId) => call('save_browser_login_to_vault', { id, loginId }),
  importAllBrowserLoginsToVault: id => call('import_all_browser_logins_to_vault', { id }),
  listServers: () => call('list_servers'),
  discoverSshServers: () => call('discover_ssh_servers'),
  ownKeys: () => call('own_keys'),
  ownKeyInfos: () => call('own_key_infos'),
  addServer: server => call('add_server', { server }),
  updateServer: (id, server) => call('update_server', { id, server }),
  checkServer: id => call('check_server', { id }),
  confirmServerHostKey: (id, fingerprint) => call('confirm_server_host_key', { id, fingerprint }),
  addServerKey: (id, way) => call('add_server_key', {
    id, password: 'password' in way ? way.password : null, key: 'key' in way ? way.key : null,
  }),
  removeServer: id => call('remove_server', { id }),
  setServerAutoStart: (id, on) => call('set_server_auto_start', { id, on }),
  setServerRoute: (id, route) => call('set_server_route', { id, route }),
  pickServerWireguard: () => call('pick_server_wireguard'),
  parseWireguardText: text => call('parse_wireguard_text', { text }),
  chooseServerWireguard: id => call('choose_server_wireguard', { id }),
  installServer: id => call('install_server', { id }),
  uninstallServer: id => call('uninstall_server', { id }),
  setupServerUser: id => call('setup_server_user', { id }),
  turnOffServerSwap: id => call('turn_off_server_swap', { id }),
  onServerInstall: listener => subscribe('server-install', listener),
  serverRestarts: () => call('server_restarts'),
  startServerWanted: serverId => call('start_server_wanted', { serverId }),
  dismissServerRestart: serverId => call('dismiss_server_restart', { serverId }),
  onServerRestarts: listener => subscribe('server-restarts', listener),
  renameProfile: (id, name) => call('rename_profile', { id, name }),
  setProfileAppearance: (id, icon, color) => call('set_profile_appearance', { id, icon, color }),
  setProfileMeta: (id, notes, tags) => call('set_profile_meta', { id, notes, tags }),
  cloneProfile: (id, name = null, accounts = false) => call('clone_profile', { id, name, accounts }),
  updateDevice: (id, change) => call('update_device', { id, change }),
  updateResources: (id, resources) => call('update_resources', { id, resources }),
  encryptProfile: id => call('encrypt_profile', { id }),
  listSnapshots: id => call('list_snapshots', { id }),
  createSnapshot: (id, name = null) => call('create_snapshot', { id, name }),
  restoreSnapshot: (id, snapshotId, withBackup = false) => call('restore_snapshot', { id, snapshotId, withBackup }),
  deleteSnapshot: (id, snapshotId) => call('delete_snapshot', { id, snapshotId }),
  newDevice: id => call('new_device', { id }),
  setExit: (id, exit) => call('set_exit', { id, exit }),
  setExitPin: (profileId, pin) => call('set_exit_pin', { profileId, pin }),
  newTorCircuit: id => call('new_tor_circuit', { id }),
  listProxies: () => call('list_proxies'),
  saveProxy: input => call('save_proxy', { input }),
  deleteProxy: (id, detach) => call('delete_proxy', { id, detach }),
  bindSavedProxy: (profileId, proxyId) => call('bind_saved_proxy', { profileId, proxyId }),
  checkProxies: (ids, profileId) => call('check_proxies', { ids, profileId: profileId ?? null }),
  probeProxyProtocol: (line, profileId) => call('probe_proxy_protocol', { line, profileId: profileId ?? null }),
  parseProxyList: (text, defaultKind) => call('parse_proxy_list', { text, defaultKind }),
  checkProxyList: (text, defaultKind, runId) => call('check_proxy_list', { text, defaultKind, runId: runId ?? null }),
  importProxyList: (text, defaultKind, onlyKeys, checks, replacePasswords = false) =>
    call('import_proxy_list', { text, defaultKind, replacePasswords, onlyKeys: onlyKeys ?? null, checks: checks ?? null }),
  copyProxyExport: (id, format) => call('copy_proxy_export', { id, format }),
  copyProxyPassword: target => call('copy_proxy_password', { target }),
  onProxyCheck: listener => subscribe('proxy-check', listener),
  getDefaultEntry: () => call('get_default_entry'),
  setDefaultEntry: entry => call('set_default_entry', { entry }),
  chooseDefaultEntryWireguard: () => call('choose_default_entry_wireguard'),
  setDefaultEntryWireguardText: text => call('set_default_entry_wireguard_text', { text }),
  getProfileEntry: id => call('get_profile_entry', { id }),
  setProfileEntry: (id, entry) => call('set_profile_entry', { id, entry }),
  chooseProfileEntryWireguard: id => call('choose_profile_entry_wireguard', { id }),
  setProfileEntryWireguardText: (id, text) => call('set_profile_entry_wireguard_text', { id, text }),
  parseProxyLine: line => call('parse_proxy_line', { line }),
  chooseWireguard: id => call('choose_wireguard', { id }),
  setWireguardExitText: (id, text) => call('set_wireguard_exit_text', { id, text }),
  probeSshExitHostKey: (host, port, from) => call('probe_ssh_exit_host_key', {
    host, port, jump: from?.jump ?? null, suppliedKey: from?.suppliedKey ?? null, profileId: from?.profileId ?? null, serverId: from?.serverId ?? null,
  }),
  pickSshExitKeyFile: () => call('pick_ssh_exit_key_file'),
  serverSshExitPrefill: serverId => call('server_ssh_exit_prefill', { serverId }),
  deleteProfile: id => call('delete_profile', { id }),
  profileBundleInfo: id => call('profile_bundle_info', { id }),
  chooseExportBundlePath: id => call('choose_export_bundle_path', { id }),
  chooseImportBundlePath: () => call('choose_import_bundle_path'),
  exportProfileBundle: (id, pathToken, passphrase, includeSecrets, includeDisk, legacyFormat = false, diskMode) =>
    call('export_profile_bundle', { id, pathToken, passphrase, includeSecrets, includeDisk, legacyFormat, diskMode: diskMode ?? null }),
  revealBundleFile: token => call('reveal_bundle_file', { token }),
  inspectProfileBundle: (pathToken, passphrase) => call('inspect_profile_bundle', { pathToken, passphrase }),
  importProfileBundle: (pathToken, passphrase, name = null, approvedDiskBytes) =>
    call('import_profile_bundle', { pathToken, passphrase, name, approvedDiskBytes }),
  changePresets: (id, changes) => call('change_presets', { id, changes }),
  browserShow: (id, url) => call('browser_show', { id, url: url ?? null }),
  browserOpen: (profileId, url) => call('browser_open', { profileId: profileId ?? null, url: url ?? null }),
  browserClose: profileId => call('browser_close', { profileId }),
  browserRestart: id => call('browser_restart', { id }),
  browserEmbeddedHidden: id => call('browser_embedded_hidden', { id }),
  browserInstallVps: profileId => call('browser_install_vps', { profileId }),
  browserDock: profileId => call('browser_dock', { profileId: profileId ?? null }),
  browserHide: () => call('browser_hide'),
  setBrowserInstalled: (id, on, forgetData) => call('set_browser_installed', { id, on, forgetData }),
  setHostBuildEnabled: (id, enabled) => call('set_host_build_enabled', { id, enabled }),
  setHostBuildMode: (id, mode, restart) => call('set_host_build_mode', { id, mode, restart: restart ?? null }),
  setProfileKeepAwake: (id, keepAwake) => call('set_profile_keep_awake', { id, keepAwake }),
  snoozeProfileIdle: (id, minutes) => call('snooze_profile_idle', { id, minutes }),
  hostBuildStatus: id => call('host_build_status', { id }),
  hostBuildLast: id => call('host_build_last', { id }),
  hostPressure: () => call('host_pressure'),
  approveHostBuild: (id, project, digest) => call('approve_host_build', { id, project, digest }),
  revokeHostBuild: (id, project) => call('revoke_host_build', { id, project }),
  browserSettings: id => call('browser_settings', { id }),
  changeBrowser: (id, change) => call('change_browser', { id, change }),
  newFingerprint: id => call('new_fingerprint', { id }),
  matchBrowserDevice: (id, alignExit) => call('match_browser_device', { id, alignExit }),
  importCookies: (id, title) => call('import_cookies', { id, title }),
  exportCookies: (id, format, title) => call('export_cookies', { id, format, title }),
  previewCookieImport: (id, title) => call('preview_cookie_import', { id, title }),
  commitCookieImport: (id, token, selectedDomains, excludedDomains, applyFingerprint, closeBrowserIfOpen) =>
    call('commit_cookie_import', { id, token, selectedDomains, excludedDomains, applyFingerprint, closeBrowserIfOpen }),
  discardCookieSession: token => call('discard_cookie_session', { token }),
  prepareCookieExport: id => call('prepare_cookie_export', { id }),
  saveCookieExport: (id, token, format, selectedDomains, excludedDomains, includeSnapshot, title) =>
    call('save_cookie_export', { id, token, format, selectedDomains, excludedDomains, includeSnapshot, title }),
  copyBrowserExport: (id, token, format, selectedDomains, excludedDomains, includeSnapshot) =>
    call('copy_browser_export', { id, token, format, selectedDomains, excludedDomains, includeSnapshot }),
  clearBrowserData: (id, kinds, closeBrowserIfOpen) =>
    call('clear_browser_data', { id, kinds, closeBrowserIfOpen: closeBrowserIfOpen ?? false }),
  takeBrowserFonts: (id, system, title) => call('take_browser_fonts', { id, system, title }),
  pickBrowserAddon: title => call('pick_browser_addon', { title }),
  fetchBrowserAddon: source => call('fetch_browser_addon', { source }),
  installBrowserAddon: (id, token, closeBrowserIfOpen) =>
    call('install_browser_addon', { id, token, closeBrowserIfOpen: closeBrowserIfOpen ?? false }),
  setBrowserAddonEnabled: (id, addonId, enabled) => call('set_browser_addon_enabled', { id, addonId, enabled }),
  removeBrowserAddon: (id, addonId, closeBrowserIfOpen) =>
    call('remove_browser_addon', { id, addonId, closeBrowserIfOpen: closeBrowserIfOpen ?? false }),
  browserState: profileId => call('browser_state', { profileId: profileId ?? null }),
  browserTabs: id => call('browser_tabs', { id }),
  browserPaste: () => call('browser_paste'),
  browserCopy: text => call('browser_copy', { text }),
  async openView(onEvent, profileId) {
    const events = byteStream<ViewEvent>(data => onEvent({ kind: 'data', data }), onEvent)
    const id = profileId ?? null
    const view = await call<number>('view_open', { events, profileId: id })
    const headers = { 'anclav-view': String(view), ...(id ? { 'anclav-profile': id } : {}) }
    return {
      write: data => call('view_write', data, headers),
      close: () => call('view_close', { view, profileId: id }),
    }
  },
  openViewWs: profileId => call('view_ws_open', { profileId: profileId ?? null }),
  browserAgentStatus: profileId => call('browser_agent_status', { profileId: profileId ?? null }),
  browserAgentStop: (profileId, disable) =>
    call('browser_agent_stop', { profileId: profileId ?? null, disable: disable ?? null }),
  browserAgentResume: profileId => call('browser_agent_resume', { profileId: profileId ?? null }),
  harnesses: id => call('harnesses', { id }),
  changeHarness: (id, harness, action) => call('change_harness', { id, harness, action }),
  setHarnessPermissionMode: (id, harness, mode) => call('set_harness_permission_mode', { id, harness, mode }),
  setProviderKey: (id, provider, key) => call('set_provider_key', { id, provider, key }),
  copyProviderSecret: (id, target) => call('copy_provider_secret', { id, target }),
  harnessAccounts: id => call('harness_accounts', { id }),
  harnessSignOut: (id, harness) => call('harness_sign_out', { id, harness }),
  changeHarnessAccounts: (id, harness, change) => call('harness_accounts_change', { id, harness, change }),
  addEndpoint: (id, e) => call('add_endpoint', {
    id, name: e.name, kind: e.kind, url: e.url, models: e.models, key: e.key, headers: e.headers ?? [],
  }),
  removeEndpoint: (id, name) => call('remove_endpoint', { id, name }),
  setEndpointKey: (id, name, key) => call('set_endpoint_key', { id, name, key }),
  setEndpointModels: (id, name, models) => call('set_endpoint_models', { id, name, models }),
  fetchModels: (id, e) => call('fetch_models', 'kind' in e
    ? { id, name: e.name, kind: e.kind, url: e.url, key: e.key, headers: e.headers ?? [], kept: false }
    : { id, name: e.name, kind: '', url: '', key: null, headers: [], kept: true }),
  setClaudeCodeEndpoint: (id, name) => call('set_claude_code_endpoint', { id, name }),
  setVariable: (id, name, value) => call('set_variable', { id, name, value }),
  discoverHostProviderConfigs: harness => call('discover_host_provider_configs', harness ? { harness } : undefined),
  importHostProviderConfigs: (id, selectedIds) => call('import_host_provider_configs', { id, selectedIds }),
  listProjects: id => call('list_projects', { id }),
  listHostDirs: (path = null, showHidden = false) => call('list_host_dirs', { path, showHidden }),
  chooseHostDir: (id, path) => call('choose_host_dir', { id, path }),
  chooseProjectFolder: id => call('choose_project_folder', { id }),
  addProject: (id, folder, name, ignore) => call('add_project', { id, folder, name, ignore }),
  removeProject: (id, name) => call('remove_project', { id, name }),
  revealProject: (id, name, file) => call('reveal_project', { id, name, file: file ?? null }),
  projectFiles: (id, name) => call('project_files', { id, name }),
  machineFolders: id => call('machine_folders', { id }),
  planMachineProject: (id, path) => call('plan_machine_project', { id, path }),
  saveMachineProject: (id, path, parent) => call('save_machine_project', { id, path, parent }),
  projectReview: (id, name, path) => call('project_review', { id, name, path }),
  projectAccept: (id, name, path, hash) => call('project_accept', { id, name, path, hash }),
  checkStartResources: id => call('check_start_resources', { id }),
  startMachine: id => call('start_machine', { id }),
  stopMachine: id => call('stop_machine', { id }),
  restartMachine: id => call('restart_machine', { id }),
  checkExit: id => call('check_exit', { id }),
  listConnections: (id, limit, refused) => call('list_connections', { id, limit, refused }),
  blockedSince: (id, since) => call('blocked_since', { id, since }),
  machineEvents: (id, limit) => call('machine_events', { id, limit }),
  imageOffer: () => call('image_offer'),
  imageDownload: () => call('image_download'),
  imageDownloadCancel: () => call('image_download_cancel'),
  onImageDownload: listener => subscribe('image-download', listener),
  findLocalImage: () => call('find_local_image'),
  checkBrowserUpdate: () => call('check_browser_update'),
  downloadBrowserUpdate: expectedTag =>
    call('download_browser_update', expectedTag ? { expectedTag } : undefined),
  cancelBrowserUpdate: () => call('cancel_browser_update'),
  browserUpdateStatus: () => call('browser_update_status'),
  onBrowserUpdateProgress: listener => subscribe('browser-update-progress', listener),
  nativeHostStatus: () => call('native_host_status'),
  installNativeHost: (chromeId, firefoxId) => call('install_native_host', { chromeId, firefoxId }),
  uninstallNativeHost: () => call('uninstall_native_host'),
  revealExtensionFolder: () => call('reveal_extension_folder'),
  openBrowserExtensions: browser => call('open_browser_extensions', { browser }),
  browserIcons: () => call('browser_icons'),
  listPendingTransfers: () => call('list_pending_transfers'),
  getPendingTransfer: id => call('get_pending_transfer', { id }),
  discardPendingTransfer: id => call('discard_pending_transfer', { id }),
  applyPendingTransfer: (id, profileId, selectedDomains, alignFingerprint) =>
    call('apply_pending_transfer', { id, profileId, selectedDomains, alignFingerprint }),
  createProfileFromTransfer: (id, name, proxyId, selectedDomains) =>
    call('create_profile_from_transfer', { id, name, proxyId, selectedDomains }),
  onTransferStaged: listener => subscribe<{ id: string }>('transfer:staged', event => listener(event.id)),
  onPendingTransfersChanged: listener => subscribe('transfer:list-changed', listener),
  exitAddress: (id, again) => call('exit_address', { id, again }),
  journalRows: (id, after) => call('journal_rows', { id, after }),
  journalEntry: (id, row) => call('journal_entry', { id, row }),
  journalClear: id => call('journal_clear', { id }),
  setJournal: (id, settings) => call('journal_settings', { id, settings }),
  exitReach: (id, again) => call('exit_reach', { id, again }),
  checkProfileIpQuality: id => call('check_profile_ip_quality', { id }),
  checkSavedProxyIpQuality: proxyId => call('check_saved_proxy_ip_quality', { proxyId }),
  ipQualityKeysStatus: () => call('ip_quality_keys_status'),
  setIpQualityKey: (provider, key) => call('set_ip_quality_key', { provider, key }),
  filesHome: id => call('files_home', { id }),
  filesList: (id, path, root) => call('files_list', root ? { id, path, root } : { id, path }),
  filesPreview: (id, path, offset, root) => call('files_preview', root ? { id, path, offset, root } : { id, path, offset }),
  filesMakeFolder: (id, folder, name, root) => call('files_make_folder', root ? { id, folder, name, root } : { id, folder, name }),
  filesRename: (id, path, name, root) => call('files_rename', root ? { id, path, name, root } : { id, path, name }),
  filesDelete: (id, path, root) => call('files_delete', root ? { id, path, root } : { id, path }),
  filesDownload: (id, path, folder, title, transfer, onProgress) => isWindowsDesktop()
    ? winTransferCall(call, subscribe, 'files_download', { id, path, folder, title }, transfer, onProgress)
    : call('files_download', { id, path, folder, title, transfer, events: progress(onProgress) }),
  filesPickUploads: title => call('files_pick_uploads', { title }),
  filesPasteClipboard: () => call('files_paste_clipboard'),
  filesDiscardUploads: tokens => call('files_discard_uploads', { tokens }),
  filesUpload: (id, folder, token, overwrite, transfer, onProgress) => isWindowsDesktop()
    ? winTransferCall(call, subscribe, 'files_upload', { id, folder, token, overwrite }, transfer, onProgress)
    : call('files_upload', { id, folder, token, overwrite, transfer, events: progress(onProgress) }),
  filesCancel: transfer => call('files_cancel', { transfer }),
  async watchProcesses(id, details, onEvent) {
    if (isWindowsDesktop()) return winWatchProcesses(call, subscribe, id, details, onEvent)
    const events = new Channel<ProcessEvent>()
    events.onmessage = onEvent
    const watch = await call<number>('processes_watch', { id, details, events })
    return { close: () => call('processes_unwatch', { watch }) }
  },
  processWindowShow: id => call('process_window_show', { id }),
  processWindowProfile: () => call('process_window_profile'),
  processWindowClose: () => call('process_window_close'),
  signalProcess: (id, pid, started, force) => call('process_signal', { id, pid, started, force }),
  portOpen: (id, guestPort) => call('port_open', { id, guestPort }),
  openForwardedPort: (id, guestPort) => call('open_forwarded_port', { id, guestPort }),
  portClose: (id, guestPort) => call('port_close', { id, guestPort }),
  setPortPinned: (id, guestPort, pinned) => call('set_port_pinned', { id, guestPort, pinned }),
  trayFit: height => call('tray_fit', { height }),
  trayClose: () => call('tray_close'),
  trayOpenMain: () => call('tray_open_main'),
  trayOpenSettings: () => call('tray_open_settings'),
  trayOpenProfile: id => call('tray_open_profile', { id }),
  trayQuit: stopMachines => call('tray_quit', stopMachines ? { stopMachines } : undefined),
  onOpenProfile: listener => subscribe('open-profile', listener),
  onOpenSettings: listener => subscribe('open-settings', () => listener()),
  setMenuBarIcon: on => call('set_menu_bar_icon', { on }),
  runCheck: id => call('run_check', { id }),
  profileReadyCheck: id => call('profile_ready_check', { id }),
  sshCommand: id => call('ssh_command', { id }),
  openInTerminal: id => call('open_in_terminal', { id }),
  listExternalApps: () => call('list_external_apps'),
  connectExternalApp: (profileId, appId, guestPath = null) => call('connect_external_app', { profileId, appId, guestPath }),
  async openTerminal(id, cols, rows, onEvent, slot) {
    const events = byteStream<TerminalEvent>(data => onEvent({ kind: 'output', data: new Uint8Array(data) }), onEvent)
    const { terminal, away } = await call<{ terminal: number; away: boolean }>('terminal_open', { id, slot, cols, rows, events })
    const handle = {
      write: (data: string) => call<void>('terminal_write', { terminal, data }),
      drawn: (bytes: number) => call<void>('terminal_drawn', { terminal, bytes }),
      resize: (cols: number, rows: number) => call<void>('terminal_resize', { terminal, cols, rows }),
      close: () => call<void>('terminal_close', { terminal }),
    }
    return { away, handle }
  },
  terminalType: (id, text) => call('terminal_type', { id, text }),
  terminalGreeting: (id, text, slot) => call('terminal_greeting', { id, slot, text }),
  terminalWindowShow: id => call('terminal_window_show', { id }),
  terminalWindowClose: (id, end) => call('terminal_window_close', end === undefined ? { id } : { id, end }),
  terminalProfile: () => call('terminal_profile'),
  terminalSettings: () => call('terminal_settings'),
  setTerminalSettings: settings => call('set_terminal_settings', { settings }),
  terminalFonts: () => call('terminal_fonts'),
  ...coreHostApi(call, subscribe),
  ...coreToolsApi(call, subscribe),
}

const SAMPLES = import.meta.env.DEV || import.meta.env.VITE_PREVIEW === '1'
const USE_CORE = !SAMPLES || (isTauri() && import.meta.env.VITE_PREVIEW !== '1')
const OWN_WINDOW: Partial<CoreApi> = isTauri() ? { trayFit: coreApi.trayFit, trayClose: coreApi.trayClose } : {}
/** True when running inside the real Tauri desktop app (not browser preview). */
export const isDesktopCore = USE_CORE
export const api: CoreApi = USE_CORE ? coreApi : { ...(await import('./api-preview')).previewApi, ...OWN_WINDOW }
