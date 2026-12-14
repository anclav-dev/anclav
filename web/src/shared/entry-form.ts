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

export type EntryDraft = {
  kind: EntryKind
  endpoint: string
  user: string
  password: string
  port: string
  serverId: string
}

export function draftOf(view?: EntryRouteView): EntryDraft {
  return {
    kind: view?.kind ?? 'off',
    endpoint: view?.endpoint ?? '',
    user: view?.user ?? '',
    password: '',
    port: String(view?.port ?? DEFAULT_TOR_PORT),
    serverId: view?.serverId ?? '',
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
  return {
    kind: draft.kind,
    endpoint: draft.endpoint.trim(),
    user: draft.user.trim() || undefined,
    password: draft.password || undefined,
  }
}

export function entryKindOptions(includeOff: boolean, includeSshServer = true): SelectOption<EntryKind>[] {
  const opts: SelectOption<EntryKind>[] = [
    { value: 'wireguard', label: t('WireGuard') },
    ...(includeSshServer ? [{ value: 'sshServer' as const, label: t('SSH server') }] : []),
    { value: 'socks5', label: t('SOCKS5 proxy') },
    { value: 'http', label: t('HTTP proxy') },
    { value: 'tor', label: t('Tor') },
  ]
  return includeOff ? [{ value: 'off', label: t('Off') }, ...opts] : opts
}
