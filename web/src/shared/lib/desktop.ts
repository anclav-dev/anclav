/* The desktop app window. In the app the root gets `data-desktop="mac"` or `"linux"`:
   on macOS the window has no title bar and the page keeps a strip for the
   window buttons (`styles/desktop.css`); on Linux the system frame stays. The
   app itself sets `data-fullscreen` (apps/desktop/src/window.rs). In a
   browser nothing is marked. */
import { isTauri } from '@tauri-apps/api/core'

import { api } from '~/shared/api'

export type DesktopPlatform = 'mac' | 'linux'

export function desktopPlatform(userAgent: string = navigator.userAgent): DesktopPlatform {
  return /\bLinux\b|\bX11\b/.test(userAgent) && !/Android|Macintosh|Mac OS/.test(userAgent) ? 'linux' : 'mac'
}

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
    if (!isReloadKey(e)) return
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
