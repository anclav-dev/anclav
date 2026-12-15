/* Clipboard paste helpers for the Files explorer: strict focus guard so ⌘V
   never hijacks text inputs, terminals, embedded browsers, file previews, or
   dialogs, plus browser-preview `DataTransfer` extraction with timestamped
   names for raw pasted screenshots. */
import type { ClipboardFallbackFile } from '~/shared/api'
import { isMacPlatform } from '~/shared/lib/keybindings'

const EDITABLE_TAGS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])
const BLOCKED_ANCESTORS = [
  '[contenteditable=""]',
  '[contenteditable="true"]',
  '[contenteditable="plaintext-only"]',
  '[data-terminal-drawer]',
  '[data-terminal-host]',
  '.xterm',
  '[data-browser-surface]',
  '[data-files-editor-column]',
  '[role="dialog"]',
  '[role="alertdialog"]',
].join(', ')

function isBlockedElement(node: EventTarget | null): boolean {
  if (!node || typeof (node as { nodeType?: unknown }).nodeType !== 'number') return false
  const el = (node as Node).nodeType === 1
    ? (node as HTMLElement)
    : (node as Node).parentElement
  if (!el) return false
  if (EDITABLE_TAGS.has(el.tagName)) return true
  if (el.isContentEditable) return true
  return el.closest(BLOCKED_ANCESTORS) !== null
}

/** True only when a paste event / ⌘V press should upload into the Files tree,
 *  never while focus or target is in an input, terminal, browser, editor, or dialog. */
export function canHandleFilesPaste(
  eventTarget: EventTarget | null,
  activeElement: Element | null = typeof document !== 'undefined' ? document.activeElement : null,
): boolean {
  if (isBlockedElement(eventTarget) || isBlockedElement(activeElement)) return false
  return true
}

/** True for bare ⌘V (macOS) or Ctrl+V (Linux/Windows), without Alt or Shift. */
export function isPasteShortcut(
  e: Pick<KeyboardEvent, 'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey' | 'code' | 'key'>,
  isMac = isMacPlatform(),
): boolean {
  if (e.altKey || e.shiftKey) return false
  const mod = isMac ? (e.metaKey && !e.ctrlKey) : (e.ctrlKey && !e.metaKey)
  if (!mod) return false
  return e.code === 'KeyV' || e.key.toLowerCase() === 'v'
}

const pad2 = (n: number) => String(n).padStart(2, '0')

/** Formats `pasted-YYYYMMDD-HHMMSS.<ext>` (UTC, matching Rust `clipboard_files.rs`). */
export function formatPastedImageName(now: Date, ext = 'png'): string {
  const y = now.getUTCFullYear()
  const mo = pad2(now.getUTCMonth() + 1)
  const d = pad2(now.getUTCDate())
  const h = pad2(now.getUTCHours())
  const mi = pad2(now.getUTCMinutes())
  const s = pad2(now.getUTCSeconds())
  return `pasted-${y}${mo}${d}-${h}${mi}${s}.${ext}`
}

function extForMime(mime: string): string {
  if (mime === 'image/jpeg') return 'jpg'
  if (mime === 'image/webp') return 'webp'
  if (mime === 'image/gif') return 'gif'
  return 'png'
}

function isGenericImageName(name: string): boolean {
  const lower = name.trim().toLowerCase()
  return !lower || lower === 'image.png' || lower === 'image.jpg' || lower === 'image.jpeg' || lower === 'blob'
}

/** Extracts file metadata from a browser `ClipboardEvent.clipboardData` for the
 *  non-Tauri browser preview fallback. */
export function extractBrowserClipboardFiles(
  dt: DataTransfer | null | undefined,
  now: Date = new Date(),
): ClipboardFallbackFile[] {
  if (!dt) return []
  const raw: File[] = []
  if (dt.files && dt.files.length > 0) {
    for (let i = 0; i < dt.files.length; i += 1) {
      const f = dt.files[i]
      if (f) raw.push(f)
    }
  } else if (dt.items && dt.items.length > 0) {
    for (let i = 0; i < dt.items.length; i += 1) {
      const item = dt.items[i]
      if (item && item.kind === 'file') {
        const f = item.getAsFile()
        if (f) raw.push(f)
      }
    }
  }
  const out: ClipboardFallbackFile[] = []
  for (let i = 0; i < raw.length; i += 1) {
    const f = raw[i]
    let name = f.name
    if (f.type.startsWith('image/') && isGenericImageName(name)) {
      const base = formatPastedImageName(now, extForMime(f.type))
      name = i === 0 ? base : base.replace(/(\.[^.]+)$/, `-${i + 1}$1`)
    }
    if (name) out.push({ name, size: Math.max(1, f.size || 1024) })
  }
  return out
}
