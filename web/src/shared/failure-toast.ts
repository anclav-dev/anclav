/* A failed command told with a toast. One that needs a (new) guest image offers
   setup in Settings → Machines & Storage; a locked secret store, «Unlock»; one
   nobody can act on offers its detail to copy, as `showError` does. Secondary
   windows (such as `TrayWindow`) forward navigation & unlock actions to the
   main window so clicking a toast action never silently no-ops. */
import { api, errorDetail, errorKind } from './api'
import type { StoreKind } from './api-types-secrets'
import { t } from './i18n'
import { requestSpotlight } from './lib/spotlight'
import { askUnlock, onUnlockAsked, storeAction } from './secret-unlock'
import { openServerSettings, serverPartSkewAction, setServerSettingsHandler } from './server-update-nav'
import { removeStored, STORAGE_KEYS, writeStoredJson } from './storage'
import { clipboard } from './ui/context-menu'
import { showToast } from './ui/toast'

type CrossWindowAction =
  | { type: 'noImage' }
  | { type: 'serverUpdate'; server: string | null }
  | { type: 'unlock'; kind: StoreKind }

export type CrossWindowToastHandlers = {
  onNoImage?: () => void
  onServerUpdate?: (server: string | null) => void
  onUnlock?: (kind: StoreKind) => void
}

let noImageHandler: (() => void) | null = null
let actionSeq = 0

function isStoreKind(value: unknown): value is StoreKind {
  return value === 'keychain' || value === '1password' || value === 'bitwarden'
}

/** Overrides the «Finish setup» (`noImage`) toast action for secondary windows
 *  that must hand Settings navigation to the main window. */
export function setNoImageActionHandler(handler: (() => void) | null): () => void {
  noImageHandler = handler
  return () => { if (noImageHandler === handler) noImageHandler = null }
}

/** Registers the app-level setup screen opener (`ImageGate` / `NoImageScreen`)
 *  so «Finish setup» in error toasts opens setup directly instead of dumping
 *  the user into Settings → Machines. */
export function onRequestImageSetup(handler: () => void): () => void {
  return setNoImageActionHandler(handler)
}

/** Opens the registered setup screen (or Settings → Machines & Storage with
 *  guest-image spotlight as fallback). */
export function openGuestImageSetup(): void {
  if (noImageHandler) {
    noImageHandler()
    return
  }
  requestSpotlight('settings:guest-image')
  window.location.hash = '#settings/machines'
}

/** Toast action for `noImage` errors, shared by `showFailure` and `showError`. */
export function noImageAction(error: unknown): { label: string; onClick: () => void } | undefined {
  return errorKind(error) === 'noImage'
    ? { label: t('Finish setup'), onClick: openGuestImageSetup }
    : undefined
}

function postCrossWindowAction(msg: CrossWindowAction): boolean {
  actionSeq += 1
  const nonce = `${Date.now()}-${actionSeq}`
  const wrote = writeStoredJson(STORAGE_KEYS.crossWindowToastAction, { ...msg, nonce })
  if (!wrote) return false
  // Immediately clear so no transient server name or action remains persisted.
  removeStored(STORAGE_KEYS.crossWindowToastAction)
  return true
}

/** Routes secondary-window toast actions to the main window via the cross-window
 *  `storage` event instead of mutating a secondary window's own hash. */
export function installSecondaryToastActions(opts: { routeUnlock: boolean; focusMain: boolean }): () => void {
  const stopNoImage = setNoImageActionHandler(() => {
    postCrossWindowAction({ type: 'noImage' })
    if (opts.focusMain) void api.trayOpenSettings().catch(() => {})
  })
  const stopServer = setServerSettingsHandler(server => {
    postCrossWindowAction({ type: 'serverUpdate', server: server?.trim() || null })
    if (opts.focusMain) void api.trayOpenSettings().catch(() => {})
  })
  const stopUnlock = opts.routeUnlock
    ? onUnlockAsked(ask => {
        const sent = postCrossWindowAction({ type: 'unlock', kind: ask.kind })
        if (opts.focusMain) void (sent ? api.trayOpenMain() : api.trayOpenSettings()).catch(() => {})
      })
    : () => {}
  return () => {
    stopNoImage()
    stopServer()
    stopUnlock()
  }
}

/** Routes `TrayWindow` toast actions («Finish setup», «Update server», «Unlock»)
 *  to the main window and brings the main window to the front. */
export function installTrayToastActions(): () => void {
  return installSecondaryToastActions({ routeUnlock: true, focusMain: true })
}

/** Routes `BrowserWindow` Settings toast actions («Finish setup», «Update server»)
 *  to the main window while leaving «Unlock» to the local `UnlockStoreHost`. */
export function installBrowserToastActions(): () => void {
  return installSecondaryToastActions({ routeUnlock: false, focusMain: false })
}

/** Listens in the main window for toast actions forwarded from secondary windows. */
export function listenCrossWindowToastActions(handlers?: CrossWindowToastHandlers): () => void {
  if (typeof window === 'undefined') return () => {}
  let lastNonce: string | null = null
  const onStorage = (event: StorageEvent) => {
    if (event.key !== STORAGE_KEYS.crossWindowToastAction.name || !event.newValue) return
    let parsed: unknown
    try {
      parsed = JSON.parse(event.newValue)
    } catch {
      return
    }
    if (!parsed || typeof parsed !== 'object') return
    const msg = parsed as Record<string, unknown>
    if (typeof msg.nonce === 'string') {
      if (msg.nonce === lastNonce) return
      lastNonce = msg.nonce
    }
    if (msg.type === 'noImage') {
      const run = handlers?.onNoImage ?? openGuestImageSetup
      run()
    } else if (msg.type === 'serverUpdate') {
      const run = handlers?.onServerUpdate ?? openServerSettings
      run(typeof msg.server === 'string' ? msg.server : null)
    } else if (msg.type === 'unlock' && isStoreKind(msg.kind)) {
      const run = handlers?.onUnlock ?? ((kind: StoreKind) => askUnlock({ kind }))
      run(msg.kind)
    }
  }
  window.addEventListener('storage', onStorage)
  return () => { window.removeEventListener('storage', onStorage) }
}
/** `retry`: runs what failed again (offered for a secret store's failure). */
export function showFailure(title: string, error: unknown, retry?: () => void) {
  const detail = errorDetail(error)
  const action = noImageAction(error)
    ?? serverPartSkewAction(error)
    ?? storeAction(error, retry)
    ?? (detail === null
      ? undefined
      : { label: t('Copy details'), onClick: () => { void clipboard.write(detail).catch(() => {}) } })
  showToast(title, 'error', action)
}
