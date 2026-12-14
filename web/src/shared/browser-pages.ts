/* The person asks for a profile's own browser (ADR 0010): «Browser» on its
   page, a link in its terminal. The app shell opens or raises that profile's
   browser window with the page (`features/browser`). Nothing here, or anywhere
   in the app, opens a page on the computer. */

type Listener = (profileId: string, url: string | undefined) => void
type ProgramPageListener = (profileId: string, url: string) => void

const listeners = new Set<Listener>()
const windowListeners = new Set<Listener>()
const programPageListeners = new Set<ProgramPageListener>()
/** Highest `browserOpened` count already answered per profile across dialog and sidebar. */
const answeredCounts = new Map<string, number>()

export function markPageAnswered(profileId: string, opened: number) {
  const prev = answeredCounts.get(profileId) ?? -1
  if (opened > prev) answeredCounts.set(profileId, opened)
}

export function isPageAnswered(profileId: string, opened: number): boolean {
  const last = answeredCounts.get(profileId)
  return last !== undefined && opened <= last
}

export function answeredPagesSnapshot(): ReadonlyMap<string, number> {
  return new Map(answeredCounts)
}

/** For tests: clears shared answered page counts between cases. */
export function resetAnsweredPages() {
  answeredCounts.clear()
}

/** Opens the profile's browser in its embedded right-panel tab, with `url` when
 *  given: only http and https pages, as the machine's opener takes them. */
export function showInProfileBrowser(profileId: string, url?: string) {
  if (url !== undefined && !isWebPage(url)) return
  for (const l of listeners) l(profileId, url)
}

/** Opens the profile's browser directly in a standalone window (1-click pop-out). */
export function showInBrowserWindow(profileId: string, url?: string) {
  if (url !== undefined && !isWebPage(url)) return
  for (const l of windowListeners) l(profileId, url)
}

export function onProfileBrowserWindow(listener: Listener): () => void {
  windowListeners.add(listener)
  return () => {
    windowListeners.delete(listener)
  }
}

/** Opens the adaptive program-page dialog for a profile whose browser cannot
 *  open the page directly (not installed, needs restart, no layer, on server). */
export function requestProgramPage(profileId: string, url: string) {
  if (!isWebPage(url)) return
  for (const l of programPageListeners) l(profileId, url)
}

export function onProgramPageRequest(listener: ProgramPageListener): () => void {
  programPageListeners.add(listener)
  return () => {
    programPageListeners.delete(listener)
  }
}

/** How the core names the browser's check page (`domain::BrowserPage`). */
const CHECK_PAGE = 'check'

/** Opens the profile's browser on its check page: what pages see of it beside
 *  its persona. */
export function showCheckInProfileBrowser(profileId: string) {
  for (const l of listeners) l(profileId, CHECK_PAGE)
}

export function onProfileBrowserPage(listener: Listener): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function isWebPage(url: string): boolean {
  try {
    const { protocol } = new URL(url)
    return protocol === 'http:' || protocol === 'https:'
  } catch {
    return false
  }
}
