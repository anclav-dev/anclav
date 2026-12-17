/* Host-level app settings, MCP, doctor, secrets, and event subscriptions for
   `coreApi` (`api.ts`), taking `call` and `subscribe` so Tauri's `invoke` stays
   strictly confined to `api.ts`. */
import type { CoreApi } from './api-types'

type CallFn = <T>(command: string, args?: Record<string, unknown>) => Promise<T>
type SubscribeFn = <T>(event: string, listener: (payload: T) => void) => () => void

type HostApiKeys =
  | 'appSettings' | 'usage' | 'usageHistory' | 'setShownProfile' | 'diskUse' | 'overview' | 'uiSettings' | 'setLanguage' | 'setKeybindings'
  | 'setUiSize' | 'onUiSize' | 'onLanguage' | 'setLogDays' | 'clearLogs' | 'setStripUploadMetadata' | 'setSshConfig'
  | 'setMcpEnabled' | 'listMcpClients' | 'installMcpClient' | 'uninstallMcpClient' | 'runDoctor'
  | 'importImage' | 'importImageFrom' | 'removeOldImages' | 'setRemoveOldImages'
  | 'harnessCacheStatus' | 'clearHarnessCache' | 'setIdle' | 'setUpdateHarnesses'
  | 'copyDiagnostics' | 'checkAppUpdate' | 'appUpdateStatus' | 'downloadAppUpdate'
  | 'cancelAppUpdate' | 'installAppUpdate' | 'onAppUpdate' | 'openAppReleaseUrl' | 'openGithubRepo' | 'clipboardText' | 'clipboardWrite'
  | 'secretStore' | 'setMasterKeyBackend' | 'unlockSecretStore' | 'secretsToMove' | 'moveSecrets'
  | 'exportVaultRecoveryKey' | 'copyVaultRecoveryKey' | 'restoreVaultRecoveryKey' | 'panicLockAll'
  | 'onSecretsMove' | 'onProfiles' | 'onFolders' | 'onMachineError' | 'onProjects' | 'onPorts'
  | 'onHarnesses' | 'onConnections' | 'onMachineEvents' | 'onExitReach' | 'onBrowserState'
  | 'onBrowserPage' | 'onBrowserPoppedOut' | 'onBrowserDock' | 'onTerminalSettings'
  | 'onTerminalMoved' | 'onTerminalEnded' | 'onClosePane' | 'onMenuAction' | 'onSwipePhase'

export function coreHostApi(call: CallFn, subscribe: SubscribeFn): Pick<CoreApi, HostApiKeys> {
  return {
    appSettings: () => call('app_settings'),
    usage: () => call('usage'),
    usageHistory: id => call('usage_history', { id }),
    setShownProfile: id => call('set_shown_profile', { id }),
    diskUse: id => call('disk_use', { id }),
    overview: from => call('overview', { from }),
    uiSettings: () => call('ui_settings'),
    setLanguage: language => call('set_language', { language }),
    setKeybindings: keybindings => call('set_keybindings', { keybindings }),
    setUiSize: uiSize => call('set_ui_size', { uiSize }),
    onUiSize: listener => subscribe<number>('ui-size', listener),
    onLanguage: listener => subscribe<null>('language', () => listener()),
    setLogDays: days => call('set_log_days', { days }),
    clearLogs: () => call('clear_logs'),
    setStripUploadMetadata: on => call('set_strip_upload_metadata', { on }),
    setSshConfig: on => call('set_ssh_config', { on }),
    setMcpEnabled: on => call('set_mcp_enabled', { on }),
    listMcpClients: () => call('list_mcp_clients'),
    installMcpClient: clientId => call('install_mcp_client', { clientId }),
    uninstallMcpClient: clientId => call('uninstall_mcp_client', { clientId }),
    runDoctor: () => call('run_doctor'),
    importImage: () => call('import_image'),
    importImageFrom: path => call('import_image_from', { path }),
    removeOldImages: () => call('remove_old_images'),
    setRemoveOldImages: on => call('set_remove_old_images', { on }),
    harnessCacheStatus: () => call('harness_cache_status'),
    clearHarnessCache: () => call('clear_harness_cache'),
    setIdle: value => call('set_idle', { value }),
    setUpdateHarnesses: on => call('set_update_harnesses', { on }),
    copyDiagnostics: () => call('copy_diagnostics'),
    checkAppUpdate: () => call('check_app_update'),
    appUpdateStatus: () => call('app_update_status'),
    downloadAppUpdate: () => call('download_app_update'),
    cancelAppUpdate: () => call('cancel_app_update'),
    installAppUpdate: () => call('install_app_update'),
    onAppUpdate: listener => subscribe('app-update', listener),
    openAppReleaseUrl: url => call('open_app_release_url', { url }),
    openGithubRepo: () => call('open_github_repo'),
    clipboardText: () => call('clipboard_text'),
    clipboardWrite: text => call('clipboard_write', { text }),
    secretStore: () => call('secret_store'),
    setMasterKeyBackend: backend => call('set_master_key_backend', { backend }),
    unlockSecretStore: (kind, password) => call('unlock_secret_store', { kind, password }),
    secretsToMove: () => call('secrets_to_move_list'),
    moveSecrets: to => call('move_secrets_to', { to }),
    exportVaultRecoveryKey: () => call('export_vault_recovery_key'),
    copyVaultRecoveryKey: () => call('copy_vault_recovery_key'),
    restoreVaultRecoveryKey: key => call('restore_vault_recovery_key', { key }),
    panicLockAll: () => call('panic_lock_all'),
    onSecretsMove: listener => subscribe('secrets-move', listener),
    onProfiles: listener => subscribe('profiles', listener),
    onFolders: listener => subscribe('folders', listener),
    onMachineError: listener => subscribe('machine-error', listener),
    onProjects: listener => subscribe('projects', listener),
    onPorts: listener => subscribe('ports', listener),
    onHarnesses: listener => subscribe('harnesses', listener),
    onConnections: listener => subscribe<{ id: string }>('connections', change => listener(change.id)),
    onMachineEvents: listener => subscribe<{ id: string }>('machine-events', change => listener(change.id)),
    onExitReach: listener => subscribe('exit-reach', listener),
    onBrowserState: listener => subscribe('browser-state', listener),
    onBrowserPage: listener => subscribe('browser-page', () => listener()),
    onBrowserPoppedOut: listener => subscribe('browser:popped-out', listener),
    onBrowserDock: listener => subscribe('browser:dock', listener),
    onTerminalSettings: listener => subscribe('terminal-settings', listener),
    onTerminalMoved: listener => subscribe('terminal-moved', listener),
    onTerminalEnded: listener => subscribe('terminal-ended', listener),
    onClosePane: listener => subscribe('close-pane', listener),
    onMenuAction: listener => subscribe('menu-action', listener),
    onSwipePhase: listener => subscribe('swipe-phase', listener),
  }
}
