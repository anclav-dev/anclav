/* Hold-Meta keyboard shortcut hints: pressing and holding Meta alone for
   `SHORTCUT_HINT_DELAY_MS` sets `data-shortcut-hints="on"` on `<html>`, so
   every `<ShortcutHint>` fades and scales in through pure CSS with zero React
   re-renders. Fast chords (`⌘C`, `⌘K`, `⌘B`) or Meta combined with Ctrl/Alt/
   Shift cancel the timer before it fires and never flash. */
import { useEffect } from 'react'

/** Hold duration before floating shortcut hints appear (fast chords never flash). */
export const SHORTCUT_HINT_DELAY_MS = 260

const DATA_ATTR = 'shortcutHints'
const MODIFIER_KEYS = new Set(['Meta', 'Shift', 'Control', 'Alt'])

export type ShortcutHintsOptions = {
  /** Hold threshold in milliseconds before showing hints. */
  delayMs?: number
  /** Window to observe keyboard and blur events on. */
  target?: Window
  /** Document whose root element receives `data-shortcut-hints="on"`. */
  doc?: Document
}

/** Installs global hold-Meta listeners and returns a cleanup callback. */
export function installShortcutHints({
  delayMs = SHORTCUT_HINT_DELAY_MS,
  target = window,
  doc = document,
}: ShortcutHintsOptions = {}): () => void {
  let timer: ReturnType<typeof setTimeout> | null = null
  let shown = false

  const cancelTimer = () => {
    if (timer === null) return
    clearTimeout(timer)
    timer = null
  }

  const show = () => {
    timer = null
    shown = true
    doc.documentElement.dataset[DATA_ATTR] = 'on'
  }

  const hide = () => {
    cancelTimer()
    if (!shown && doc.documentElement.dataset[DATA_ATTR] === undefined) return
    shown = false
    delete doc.documentElement.dataset[DATA_ATTR]
  }

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === 'Meta') {
      if (e.repeat) return
      if (e.ctrlKey || e.altKey || e.shiftKey) {
        cancelTimer()
        return
      }
      if (shown || timer !== null) return
      timer = setTimeout(show, delayMs)
      return
    }
    // Self-heal if WKWebView dropped the Meta keyup (e.g. OS gesture / focus handoff).
    if (shown && !e.metaKey) {
      hide()
      return
    }
    // Pressing a non-modifier chord key while hints are visible executes a shortcut
    // (e.g. ⌘K, ⌘N, ⌘B); dismiss immediately so hints never linger over a new dialog.
    if (shown) {
      if (!MODIFIER_KEYS.has(e.key)) hide()
      return
    }
    // Any other key pressed before the hold threshold cancels the pending reveal
    // so normal fast chords (⌘K, ⌘B, ⌘C, …) never flash.
    cancelTimer()
  }

  const onKeyUp = (e: KeyboardEvent) => {
    if (e.key === 'Meta' || (shown && !e.metaKey)) hide()
  }

  const onPointerDown = (e: PointerEvent) => {
    if (shown && !e.metaKey) hide()
  }

  const onBlur = () => hide()
  const onVisibilityChange = () => hide()

  target.addEventListener('keydown', onKeyDown, true)
  target.addEventListener('keyup', onKeyUp, true)
  target.addEventListener('pointerdown', onPointerDown, true)
  target.addEventListener('blur', onBlur)
  doc.addEventListener('visibilitychange', onVisibilityChange)

  return () => {
    target.removeEventListener('keydown', onKeyDown, true)
    target.removeEventListener('keyup', onKeyUp, true)
    target.removeEventListener('pointerdown', onPointerDown, true)
    target.removeEventListener('blur', onBlur)
    doc.removeEventListener('visibilitychange', onVisibilityChange)
    hide()
  }
}

/** Mounts the global hold-Meta listener once at the app root. */
export function useShortcutHints(): void {
  useEffect(() => installShortcutHints(), [])
}
