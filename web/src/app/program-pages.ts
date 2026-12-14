/* Pages programs in a machine asked for while its browser was closed (ADR 0010):
   the main window asks the person, one page at a time, whether to open it in the
   profile's browser. Kept apart from the modal so the queue and the Enter guard
   are tested alone. */
import type { ProfileSummary } from '~/shared/api'

/** A page waiting for the person's answer. */
export type PageAsk = { profileId: string; name: string; url: string; opened: number; manual?: boolean }

/** For this long after it shows, the modal's «Open» does nothing: keys and
 *  clicks meant for what was in front a moment ago must not confirm it. */
export const ARM_MS = 1000

/** The pages to ask about, oldest profile first: a profile whose machine asked
 *  for a page since the person last answered it (`answered`: its count then). */
export function pagesToAsk(profiles: readonly ProfileSummary[], answered: ReadonlyMap<string, number>): PageAsk[] {
  return profiles.flatMap(p => {
    const opened = p.browserOpened ?? 0
    const last = answered.get(p.id)
    if (!p.browserPage || (last !== undefined && opened <= last)) return []
    return [{ profileId: p.id, name: p.name, url: p.browserPage, opened }]
  })
}

/** What the open modal shows: the page it was opened with, however many came
 *  from that machine since (`more`); never a second modal. */
export function asking(shown: PageAsk | null, pages: readonly PageAsk[]): { ask: PageAsk; more: number } | null {
  if (shown) {
    const now = pages.find(p => p.profileId === shown.profileId)
    return { ask: shown, more: shown.manual ? 0 : Math.max(0, (now?.opened ?? shown.opened) - shown.opened) }
  }
  const next = pages[0]
  return next ? { ask: next, more: 0 } : null
}

/** Whether «Open» acts yet. */
export function armed(shownAt: number, now: number, armMs = ARM_MS): boolean {
  return now - shownAt >= armMs
}

/** The page's host, shown large: what the person decides on. */
export function hostOf(url: string): string {
  try {
    return new URL(url).host
  } catch {
    return url
  }
}

const LOOPBACK_HOSTS = new Set(['localhost', '127.0.0.1', '[::1]', '::1'])

/** If `url` carries an OAuth `redirect_uri` or `redirect_url` targeting loopback
 *  inside the machine, returns its port (`'80'`/`'443'` when default); else null. */
export function localhostCallbackPort(url: string): string | null {
  try {
    const parsed = new URL(url)
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null
    const redirect = parsed.searchParams.get('redirect_uri') || parsed.searchParams.get('redirect_url')
    if (!redirect) return null
    const target = new URL(redirect)
    if (target.protocol !== 'http:' && target.protocol !== 'https:') return null
    if (!LOOPBACK_HOSTS.has(target.hostname.toLowerCase())) return null
    return target.port || (target.protocol === 'https:' ? '443' : '80')
  } catch {
    return null
  }
}

/** SSH-safe headless login commands to suggest when a profile has no browser ready. */
export function headlessLoginHints(url: string): readonly string[] {
  const host = hostOf(url).toLowerCase()
  if (host === 'auth.openai.com' || host === 'chatgpt.com' || host.endsWith('.openai.com')) {
    return ['codex login --device-auth']
  }
  return ['codex login --device-auth', 'opencode auth login --standalone']
}
