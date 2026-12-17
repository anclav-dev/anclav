/* Pure form helpers for entry hop settings (`shared/entry-fields.tsx`, ADR 0029). */
import type { EntryKind, EntryRouteInput, EntryRouteView } from './api'
import { t } from './i18n'
import type { SelectOption } from './ui/option-select'

export const DEFAULT_TOR_PORT = 9050
const MAX_PORT = 65535

export function parseTorPort(raw: string): number | null {
  const trimmed = raw.trim()
  if (!/^\d+$/.test(trimmed)) return null
  const port = Number(trimmed)
  return Number.isInteger(port) && port >= 1 && port <= MAX_PORT ? port : null
}

/** An entry hop as the page picks it: HTTP and SOCKS5 are one «Proxy», picked
 *  from the proxy list (`shared/proxy-pick.tsx`). */
export type EntryDraftKind = Exclude<EntryKind, 'http' | 'socks5'> | 'proxy'

export type EntryDraft = {
  kind: EntryDraftKind
  /** The kept hop's address (a typed-in proxy shows as such). */
  endpoint: string
  port: string
  serverId: string
  /** The proxy picked from the list; empty until one is. */
  proxyId: string
}

export function draftOf(view?: EntryRouteView): EntryDraft {
  const kind = view?.kind ?? 'off'
  return {
    kind: kind === 'http' || kind === 'socks5' ? 'proxy' : kind,
    endpoint: view?.endpoint ?? '',
    port: String(view?.port ?? DEFAULT_TOR_PORT),
    serverId: view?.serverId ?? '',
    proxyId: '',
  }
}

export function entrySummary(view: EntryRouteView): string {
  if (view.kind === 'off') return t('Off')
  if (view.kind === 'tor') return t('Tor (127.0.0.1:{port})', { port: view.port ?? DEFAULT_TOR_PORT })
  if (view.kind === 'wireguard') return view.endpoint ? t('WireGuard ({endpoint})', { endpoint: view.endpoint }) : t('WireGuard')
  if (view.kind === 'sshServer') return t('SSH server')
  const scheme = view.kind === 'http' ? 'HTTP' : 'SOCKS5'
  return view.endpoint ? `${scheme} (${view.endpoint})` : scheme
}

export function toEntryInput(draft: EntryDraft): EntryRouteInput | null {
  if (draft.kind === 'wireguard') return null
  if (draft.kind === 'off') return { kind: 'off' }
  if (draft.kind === 'tor') {
    const port = parseTorPort(draft.port)
    return port === null ? null : { kind: 'tor', port }
  }
  if (draft.kind === 'sshServer') return { kind: 'sshServer', serverId: draft.serverId }
  return draft.proxyId ? { kind: 'saved', proxyId: draft.proxyId } : null
}

/** Whether the draft can be saved as it is. */
export function entryDraftReady(draft: EntryDraft): boolean {
  if (draft.kind === 'tor') return parseTorPort(draft.port) !== null
  if (draft.kind === 'sshServer') return Boolean(draft.serverId)
  if (draft.kind === 'proxy') return Boolean(draft.proxyId)
  return true
}

export function entryKindOptions(includeOff: boolean, includeSshServer = true): SelectOption<EntryDraftKind>[] {
  const opts: SelectOption<EntryDraftKind>[] = [
    { value: 'wireguard', label: t('WireGuard'), tip: t('First through a WireGuard VPN, then to the exit') },
    ...(includeSshServer ? [{ value: 'sshServer' as const, label: t('SSH server'), tip: t('First through one of your servers, then to the exit') }] : []),
    { value: 'proxy', label: t('Proxy (HTTP / SOCKS5)'), tip: t('First through a proxy of your list, then to the exit') },
    { value: 'tor', label: t('Tor'), tip: t('First through Tor, then to the exit; slower') },
  ]
  return includeOff ? [{ value: 'off', label: t('Off'), tip: t('Connect to the exit directly, with no first hop') }, ...opts] : opts
}
