/* The desktop app window. In the app the root gets `data-desktop="mac"`,
   `"linux"`, or `"windows"`: on macOS the window has an overlay title bar with
   traffic-light clearance (`styles/desktop.css`), on Windows it uses a
   frameless window with integrated caption controls (`app/WinWindowControls.tsx`,
   `styles/desktop.css`), and on Linux the system frame stays. Fullscreen sets
   `data-fullscreen` (`apps/desktop/src/window.rs` on macOS, `WinWindowControls`
   on Windows). In a browser nothing is marked. */
import { isTauri } from '@tauri-apps/api/core'

import { api } from '~/shared/api'
import { desktopPlatform } from './platform'

export { desktopPlatform, type DesktopPlatform } from './platform'

/** ⌘R / ⇧⌘R (Ctrl+R outside a Mac): reload, as in a browser; the window has
 *  no menu item for it. The physical key, whatever letter the layout puts on it. */
export function isReloadKey(e: { code: string; metaKey: boolean; ctrlKey: boolean; altKey: boolean }): boolean {
  return e.code === 'KeyR' && (e.metaKey || e.ctrlKey) && !e.altKey
}

/** Marks the root when the page runs inside the desktop app. */
export function markDesktop(root: HTMLElement = document.documentElement): boolean {
  if (!isTauri()) return false
  root.dataset.desktop = desktopPlatform()
  window.addEventListener('keydown', e => {
    if (e.defaultPrevented || !isReloadKey(e)) return
    e.preventDefault()
    window.location.reload()
  })
  return true
}

/** Clipboard text for «Paste» in our own right-click menu
 *  (`shared/ui/context-menu`), read by the app (a web view may refuse the page
 *  a read of its own; `apps/desktop/src/clipboard.rs`), by the page in a
 *  browser. Empty, not text or refused — `null`. */
export async function desktopClipboardText(): Promise<string | null> {
  try {
    return await api.clipboardText()
  } catch {
    // The clipboard is empty, not text, or reading is forbidden.
    return null
  }
}
