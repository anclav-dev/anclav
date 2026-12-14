/* The journal's rows in words: tokens, durations, how a request went, why one
   was not read, and the filters over them. */
import type { JournalNote, JournalOutcome, JournalRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

/** 1 234 → «1.2k», 2 300 000 → «2.3M». */
export function tokens(n: number): string {
  if (n < 1000) return String(n)
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`
  return `${(n / 1_000_000).toFixed(1)}M`
}

export function duration(ms: number): string {
  if (ms < 1000) return `${ms} ms`
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`
  return `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`
}

export function clock(atMs: number): string {
  return new Date(atMs).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit', hour12: false })
}

/** The row's status as the list filters it. */
export type StatusFilter = 'all' | 'ok' | 'failed' | 'unread'

export function statusOf(r: JournalRow): Exclude<StatusFilter, 'all'> {
  if (r.outcome === 'passed' || r.outcome === 'refused') return 'unread'
  if (r.outcome === 'broken' || (r.status !== null && r.status >= 400)) return 'failed'
  return 'ok'
}

export function tone(r: JournalRow): DotTone {
  const s = statusOf(r)
  return s === 'ok' ? 'ok' : s === 'failed' ? 'broken' : 'off'
}

const OUTCOME: Record<JournalOutcome, string> = {
  done: t('Done'),
  broken: t('Cut off'),
  upgraded: t('WebSocket'),
  passed: t('Not read'),
  refused: t('Tool refused the check'),
}

const NOTE: Record<JournalNote, string> = {
  listed: t('Passed unread: this service checks the TLS client'),
  'not-trusted': t('Passed unread: the machine does not trust the reader yet'),
  protocol: t('Passed unread: not HTTP/1.1'),
  refused: t('Passed unread: this tool refused the check before'),
  browser: t('Passed unread: a browser, which keeps its own certificates'),
  private: t('Passed unread: the host’s certificate is not a public one'),
  unverified: t('The host’s certificate is not a public one: its next connections pass unread'),
  failed: t('The connection to the host failed'),
}

/** «200», «429», «Cut off», or why it was not read. */
export function statusWord(r: JournalRow): string {
  if (r.note) return NOTE[r.note]
  if (r.outcome === 'done' && r.status !== null) return String(r.status)
  return OUTCOME[r.outcome]
}

/** «12 in · 48k cache · 1.8k out», only what the provider counted. */
export function tokenWords(r: JournalRow): string | null {
  const parts: string[] = []
  if (r.input !== null) parts.push(t('{n} in', { n: tokens(r.input) }))
  const cache = (r.cacheRead ?? 0) + (r.cacheWrite ?? 0)
  if (cache > 0) parts.push(t('{n} cache', { n: tokens(cache) }))
  if (r.output !== null) parts.push(t('{n} out', { n: tokens(r.output) }))
  return parts.length ? parts.join(' · ') : null
}

/** A row matches the search when any of its words has the text. */
export function matches(r: JournalRow, text: string): boolean {
  const q = text.trim().toLowerCase()
  if (!q) return true
  return [r.tool, r.provider, r.host, r.path, r.model ?? '', r.stop ?? '', String(r.status ?? '')]
    .some(w => w.toLowerCase().includes(q))
}
