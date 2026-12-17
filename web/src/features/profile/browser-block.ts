/* The words of the profile's «Browser» block (`ControlHubBrowserSection`):
   how the browser stands in plain words (it runs; it is closed, and why when
   not by the person: unused for a while, or an error; the machine is off;
   never «Ready»), and what a tab row shows of a tab. */
import type { BrowserSummary, BrowserTab, ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { STATE_WORD } from '~/shared/profile-words'
import type { DotTone } from '~/shared/ui/dot'

export type BrowserStanding = { word: string; tone: DotTone }

/** The browser as the profile's row tells it now, every field of it: one the
 *  row leaves out is false or none, never what an older view of the profile
 *  said (that one reloads only when the machine starts or stops). */
export function browserOf(row: ProfileSummary): Required<Omit<BrowserSummary, 'browserPage'>> & Pick<BrowserSummary, 'browserPage'> {
  return {
    browserOpen: row.browserOpen ?? false,
    browserClosedIdle: row.browserClosedIdle ?? null,
    browserFailed: row.browserFailed ?? false,
    browserTabs: row.browserTabs ?? 0,
    browserWaiting: row.browserWaiting ?? false,
    browserOpened: row.browserOpened ?? 0,
    browserPage: row.browserPage,
  }
}

/** How the browser stands; `running`: its machine runs. */
export function browserStanding(p: ProfileSummary, running: boolean): BrowserStanding {
  if (p.browserCap === 'onServer') return { word: t('Unavailable on server'), tone: 'off' }
  if (p.browserCap === 'noLayer') return { word: t('Needs Browser component'), tone: 'attention' }
  if (!(p.components ?? []).includes('browser')) return { word: t('Not installed'), tone: 'off' }
  if (p.state === 'starting' || p.state === 'stopping') return { word: STATE_WORD[p.state], tone: 'off' }
  if (!running) return { word: t('The machine is off'), tone: 'off' }
  if (p.browserCap === 'needsRestart') return { word: t('Restart to enable'), tone: 'attention' }
  if (p.browserOpen) return { word: t('Running', undefined, 'browser'), tone: 'ok' }
  if (p.browserFailed) return { word: t('Closed with an error', undefined, 'browser'), tone: 'broken' }
  if (p.browserClosedIdle != null) {
    const word = t('Closed after going unused', undefined, 'browser')
    const minutes = p.browserClosedIdle > 0 ? t('{n} min without use', { n: p.browserClosedIdle }) : ''
    return { word: minutes ? `${word} · ${minutes}` : word, tone: 'off' }
  }
  return { word: t('Closed', undefined, 'browser'), tone: 'off' }
}

/** Where a tab is: a web page's host (with its port), any other address as
 *  it is (`about:newtab`). */
export function tabPlace(url: string): string {
  try {
    const parsed = new URL(url)
    if (parsed.protocol === 'http:' || parsed.protocol === 'https:') return parsed.host
  } catch {
    // Not an address the page can read: shown as the browser gave it.
  }
  return url
}

/** A tab's title, or where it is when the page has none. */
export function tabTitle(tab: BrowserTab): string {
  return tab.title.trim() || tabPlace(tab.url)
}

/** The quiet word after a tab: the one its window shows, or asleep. */
export function tabMark(tab: BrowserTab): string | null {
  if (tab.active) return t('active', undefined, 'tab')
  if (tab.sleeping) return t('asleep', undefined, 'tab')
  return null
}

/** The icon the browser shows for a tab; only a picture it handed over. */
export function tabIcon(tab: BrowserTab): string | null {
  return tab.icon?.startsWith('data:image/') ? tab.icon : null
}
