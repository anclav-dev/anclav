/* Whether this window's page is on screen. WebKit marks a page hidden while its
   window is minimized, hidden with the app or fully covered, and while the
   screen is locked; work that only matters to someone looking (a live screen,
   a fast poll) follows this instead of the component's lifetime. */
import { useSyncExternalStore } from 'react'

function subscribe(changed: () => void): () => void {
  document.addEventListener('visibilitychange', changed)
  return () => document.removeEventListener('visibilitychange', changed)
}

function onScreen(): boolean {
  return !document.hidden
}

export function usePageVisible(): boolean {
  return useSyncExternalStore(subscribe, onScreen, onScreen)
}
