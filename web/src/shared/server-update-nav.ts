/* Navigation & inline toast action for opening Settings → Integrations → Remote servers
   and focusing a specific server row when a server-part update is needed. */
import { CoreError } from './core-errors'
import { t } from './i18n'
import { requestSpotlight } from './lib/spotlight'

type ServerSettingsHandler = (serverNameOrId?: string | null) => void

let pendingServerFocus: string | null = null
let externalHandler: ServerSettingsHandler | null = null

/** Overrides `openServerSettings` for secondary windows (such as `TrayWindow`)
 *  that must route Settings navigation to the main window. */
export function setServerSettingsHandler(handler: ServerSettingsHandler | null): () => void {
  externalHandler = handler
  return () => { if (externalHandler === handler) externalHandler = null }
}

/** Opens Settings → Integrations → Remote servers and spotlights the servers section,
 *  optionally pre-selecting a server row by id or name. */
export function openServerSettings(serverNameOrId?: string | null): void {
  if (externalHandler) {
    externalHandler(serverNameOrId)
    return
  }
  const target = serverNameOrId?.trim() || null
  pendingServerFocus = target
  requestSpotlight('settings:servers')
  window.location.hash = '#settings/integrations'
}

/** Consumes any pending server focus hint once `ServerSettings` mounts with servers. */
export function consumeServerFocus(): string | null {
  const current = pendingServerFocus
  pendingServerFocus = null
  return current
}

/** Returns the pending server focus hint without clearing it (tests). */
export function peekServerFocus(): string | null {
  return pendingServerFocus
}

/** Inline toast action for `serverPartSkew` errors when the server's part is older than this app. */
export function serverPartSkewAction(error: unknown): { label: string; onClick: () => void } | undefined {
  if (!(error instanceof CoreError) || error.code !== 'serverPartSkew') return undefined
  if (error.params.newer === 'true') return undefined
  return {
    label: t('Update server'),
    onClick: () => openServerSettings(error.params.name),
  }
}
