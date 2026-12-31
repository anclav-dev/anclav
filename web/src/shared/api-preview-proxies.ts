/* Sample saved proxies and live check simulation for browser preview
   (`npm run dev` / `VITE_PREVIEW=1`). Never shipped in release builds. */
import type {
  BulkEntryView, BulkInvalidView, BulkParseView, EntryRouteInput, EntryRouteView, ProbeProxyProtocolResult,
  ProfileDetail, ProxiesApi, ProxyCheckEvent, ProxyCheckView, ProxyExportFormat, ProxyKind, SavedProxyView,
} from './api-types'
import { CoreError } from './core-errors'
import { formatProxyPreview } from './proxy-export-format'

const FLAG_COUNTRIES = ['DE', 'NL', 'GB', 'US', 'SG', 'JP'] as const
const CHECK_STEP_MS = 180

const checkListeners = new Set<(event: ProxyCheckEvent) => void>()

/** A sample library proxy, for a server route picked from the library. */
export function previewSavedProxy(id: string): SavedProxyView | undefined {
  return savedProxies.find(p => p.id === id)
}

let savedProxies: SavedProxyView[] = [
  {
    id: 'a1b2c3d4e501',
    name: 'Frankfurt Residential',
    kind: 'socks5',
    endpoint: 'de-fra.proxy.example:1080',
    user: 'u81273',
    hasPassword: true,
    names: 'proxy',
    lastCheck: { ip: '185.220.101.4', country: 'DE', rttMs: 38, ok: true, checkedAt: Date.now() / 1000 - 180 },
    profileCount: 1,
    profiles: ['Client A'],
  },
  {
    id: 'a1b2c3d4e502',
    name: 'Amsterdam HTTP',
    kind: 'http',
    endpoint: 'nl-ams.proxy.example:8080',
    user: 'proxy02',
    hasPassword: true,
    names: 'proxy',
    lastCheck: { ip: '203.0.113.7', country: 'NL', rttMs: 54, ok: true, checkedAt: Date.now() / 1000 - 900 },
    profileCount: 0,
    profiles: [],
  },
  {
    id: 'a1b2c3d4e503',
    kind: 'socks5',
    endpoint: 'sg-01.proxy.example:1080',
    hasPassword: false,
    names: 'proxy',
    lastCheck: { rttMs: 412, ok: false, why: 'proxyUnreachable', checkedAt: Date.now() / 1000 - 3600 },
    profileCount: 0,
    profiles: [],
  },
]

let nextId = 4

function parsePreviewLines(text: string, defaultKind: ProxyKind): BulkParseView {
  const seen = new Set<string>()
  const existing = new Set(savedProxies.map(p => `${p.kind}|${p.endpoint.toLowerCase()}|${p.user ?? ''}`))
  const entries: BulkEntryView[] = []
  const invalid: BulkInvalidView[] = []
  let duplicates = 0
  let existingDuplicates = 0
  let truncated = 0
  let processed = 0
  const lines = text.split(/\r?\n/)
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i]?.trim() ?? ''
    if (!raw || raw.startsWith('#')) continue
    if (processed >= 200) { truncated++; continue }
    processed++
    const schemeMatch = /^(http|socks5h?|socks):\/\/(.*)$/i.exec(raw)
    const kind: ProxyKind = schemeMatch
      ? (schemeMatch[1].toLowerCase() === 'http' ? 'http' : 'socks5')
      : defaultKind
    const rest = (schemeMatch ? schemeMatch[2] : raw).replace(/\/.*$/, '')
    const at = rest.lastIndexOf('@')
    let hostPort = rest
    let user: string | undefined
    let hasPassword = false
    if (at >= 0) {
      const login = rest.slice(0, at)
      hostPort = rest.slice(at + 1)
      const colon = login.indexOf(':')
      user = colon >= 0 ? login.slice(0, colon) : login
      hasPassword = colon >= 0
    } else if (rest.split(':').length >= 4) {
      const parts = rest.split(':')
      hostPort = `${parts[0]}:${parts[1]}`
      user = parts[2]
      hasPassword = true
    }
    const valid = /^[^:\s]+:\d+$/.test(hostPort)
    if (!valid) {
      invalid.push({ lineNumber: i + 1, error: { kind: 'invalid', code: 'proxyLine', params: { why: 'shape' } } })
      continue
    }
    const key = `${kind}|${hostPort.toLowerCase()}|${user ?? ''}`
    if (seen.has(key)) { duplicates++; continue }
    seen.add(key)
    const alreadySaved = existing.has(key)
    if (alreadySaved) existingDuplicates++
    entries.push({ key, lineNumber: i + 1, kind, endpoint: hostPort.toLowerCase(), user, hasPassword, alreadySaved })
  }
  return { entries, duplicates, existingDuplicates, invalid, truncated }
}

function fakeCheck(index: number): ProxyCheckView {
  const ok = index % 4 !== 3
  return ok
    ? {
        ip: `203.0.113.${10 + (index % 200)}`,
        country: FLAG_COUNTRIES[index % FLAG_COUNTRIES.length],
        rttMs: 28 + ((index * 23) % 140),
        ok: true,
        checkedAt: Math.floor(Date.now() / 1000),
      }
    : {
        rttMs: 420,
        ok: false,
        why: 'proxyTimedOut',
        checkedAt: Math.floor(Date.now() / 1000),
      }
}

async function copyPreviewText(text: string): Promise<void> {
  try {
    await navigator.clipboard?.writeText(text)
  } catch {
    // Preview environments without clipboard permission still succeed.
  }
}

function probePreviewProxyProtocol(line: string): ProbeProxyProtocolResult {
  const trimmed = line.trim()
  const scheme = /^(http|socks5h?|socks):\/\//i.exec(trimmed)
  if (scheme) {
    return { result: scheme[1].toLowerCase() === 'http' ? 'http' : 'socks5', fromScheme: true }
  }
  const lower = trimmed.toLowerCase()
  if (lower.includes('dead') || lower.includes('fail')) {
    return { result: 'unreachable', why: 'proxyUnreachable', fromScheme: false }
  }
  if (lower.includes('http') || /:(8080|3128|8000|8888)(?:$|:)/.test(lower)) {
    return { result: 'http', fromScheme: false }
  }
  return { result: 'socks5', fromScheme: false }
}

export function previewProxiesApi(
  later: <T>(value: T) => Promise<T>,
  bindOnProfile: (profileId: string, proxy: SavedProxyView) => Promise<ProfileDetail>,
): ProxiesApi & { bindSavedProxy(profileId: string, proxyId: string): Promise<ProfileDetail> } {
  return {
    listProxies: () => later([...savedProxies]),
    saveProxy(input) {
      const existing = input.id ? savedProxies.find(p => p.id === input.id) : undefined
      const updated: SavedProxyView = existing
        ? {
            ...existing,
            name: input.name?.trim() || undefined,
            kind: input.kind,
            endpoint: input.endpoint.trim(),
            user: input.user?.trim() || undefined,
            hasPassword: Boolean(input.user?.trim()),
            names: input.names ?? existing.names,
          }
        : {
            id: `a1b2c3d4e5${String(nextId++).padStart(2, '0')}`,
            name: input.name?.trim() || undefined,
            kind: input.kind,
            endpoint: input.endpoint.trim(),
            user: input.user?.trim() || undefined,
            hasPassword: Boolean(input.user?.trim()),
            names: input.names ?? 'proxy',
            profileCount: 0,
            profiles: [],
          }
      savedProxies = existing
        ? savedProxies.map(p => (p.id === updated.id ? updated : p))
        : [...savedProxies, updated]
      return later(updated)
    },
    deleteProxy(id) {
      savedProxies = savedProxies.filter(p => p.id !== id)
      return later(undefined)
    },
    bindSavedProxy(profileId, proxyId) {
      const found = savedProxies.find(p => p.id === proxyId) ?? savedProxies[0]
      return bindOnProfile(profileId, found)
    },
    async checkProxies(ids) {
      const updated: SavedProxyView[] = []
      for (let i = 0; i < ids.length; i++) {
        await new Promise(resolve => setTimeout(resolve, CHECK_STEP_MS))
        const check = fakeCheck(i)
        const id = ids[i]
        savedProxies = savedProxies.map(p => (p.id === id ? { ...p, lastCheck: check } : p))
        const found = savedProxies.find(p => p.id === id)
        if (found) updated.push(found)
        for (const l of checkListeners) l({ id, check })
      }
      return updated
    },
    probeProxyProtocol: line => later(probePreviewProxyProtocol(line)),
    detectLocalProxies: () => later([]),
    parseProxyList: (text, defaultKind) => later(parsePreviewLines(text, defaultKind)),
    async checkProxyList(text, defaultKind, runId) {
      const parsed = parsePreviewLines(text, defaultKind)
      const events: ProxyCheckEvent[] = []
      for (let i = 0; i < parsed.entries.length; i++) {
        await new Promise(resolve => setTimeout(resolve, CHECK_STEP_MS))
        const check = fakeCheck(i)
        const event = { id: parsed.entries[i].key, check, runId }
        events.push(event)
        for (const l of checkListeners) l(event)
      }
      return events
    },
    importProxyList,
    async copyProxyExport(id, format: ProxyExportFormat) {
      const found = savedProxies.find(p => p.id === id)
      if (!found) throw new CoreError({ kind: 'notFound', code: 'proxyNotFound', params: { id } })
      await copyPreviewText(formatProxyPreview(found, format, 'sample-pass'))
      return later({ ephemeral: found.hasPassword })
    },
    async copyProxyPassword(target) {
      if (target.kind === 'savedProxy') {
        const found = savedProxies.find(p => p.id === target.proxyId)
        if (!found?.hasPassword) throw new CoreError({ kind: 'notFound', code: 'proxyNotFound', params: { id: target.proxyId } })
      }
      await copyPreviewText('sample-pass-42')
      return later(undefined)
    },
    onProxyCheck(listener) {
      checkListeners.add(listener)
      return () => { checkListeners.delete(listener) }
    },
  }
}

/** An entry hop as the core keeps it: a proxy of the list is copied in. */
export function previewEntryViewOf(entry: EntryRouteInput): EntryRouteView {
  if (entry.kind === 'saved') {
    const saved = previewSavedProxy(entry.proxyId ?? '')
    if (!saved) throw new CoreError({ kind: 'notFound', code: 'proxyNotFound', params: {} })
    return { kind: saved.kind, endpoint: saved.endpoint, user: saved.user, hasPassword: saved.hasPassword }
  }
  return {
    kind: entry.kind, endpoint: entry.endpoint, user: entry.user, hasPassword: Boolean(entry.password),
    port: entry.port, serverId: entry.serverId,
  }
}

const importProxyList: ProxiesApi['importProxyList'] = (text, defaultKind, onlyKeys, checks, replacePasswords) => {
  const parsed = parsePreviewLines(text, defaultKind)
  const filter = onlyKeys ? new Set(onlyKeys) : null
  const added: SavedProxyView[] = []
  const updated: SavedProxyView[] = []
  let skippedDuplicates = 0
  for (const entry of parsed.entries) {
    if (filter && !filter.has(entry.key)) continue
    if (replacePasswords) {
      const saved = savedProxies.find(p => p.kind === entry.kind && p.endpoint === entry.endpoint && p.user === entry.user)
      if (saved && entry.hasPassword) {
        saved.lastCheck = saved.names === 'proxy' ? checks?.[entry.key] : undefined
        updated.push(saved)
      }
      continue
    }
    if (entry.alreadySaved) { skippedDuplicates++; continue }
    const item: SavedProxyView = {
      id: `a1b2c3d4e5${String(nextId++).padStart(2, '0')}`,
      kind: entry.kind,
      endpoint: entry.endpoint,
      user: entry.user,
      hasPassword: entry.hasPassword,
      names: 'proxy',
      lastCheck: checks?.[entry.key],
      profileCount: 0,
      profiles: [],
    }
    savedProxies = [...savedProxies, item]
    added.push(item)
  }
  return Promise.resolve({ added, updated, skippedDuplicates })
}
