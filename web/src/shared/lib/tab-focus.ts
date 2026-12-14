/* Tab-only focus ring: pressing `Tab` (or `Shift+Tab`) sets
   `data-tab-focus="on"` on `<html>`, switching `--ring` from `transparent` to
   the subtle theme-adaptive neutral `--ring-tab` through pure CSS with zero
   React re-renders. Any pointer interaction (`pointerdown`) or window `blur`
   clears it so clicks and programmatic `autoFocus` on dialog open (`⌘K`, New
   Profile, Settings) never show a focus outline. */

const DATA_ATTR = 'tabFocus'

export type TabFocusOptions = {
  /** Window to observe keyboard, pointer and blur events on. */
  target?: Window
  /** Document whose root element receives `data-tab-focus="on"`. */
  doc?: Document
}

/** Installs global Tab-focus listeners and returns a cleanup callback. */
export function installTabFocus({
  target = window,
  doc = document,
}: TabFocusOptions = {}): () => void {
  const enable = () => {
    if (doc.documentElement.dataset[DATA_ATTR] !== 'on') {
      doc.documentElement.dataset[DATA_ATTR] = 'on'
    }
  }

  const disable = () => {
    if (doc.documentElement.dataset[DATA_ATTR] !== undefined) {
      delete doc.documentElement.dataset[DATA_ATTR]
    }
  }

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.isComposing) return
    if (e.key !== 'Tab' || e.metaKey || e.ctrlKey || e.altKey) return
    const el = e.target instanceof Element ? e.target : null
    if (el?.closest('.xterm') || el?.tagName === 'CANVAS') return
    enable()
  }

  const onPointerDown = () => disable()
  const onBlur = () => disable()
  const onVisibility = () => {
    if (doc.hidden) disable()
  }

  target.addEventListener('keydown', onKeyDown, true)
  target.addEventListener('pointerdown', onPointerDown, true)
  target.addEventListener('blur', onBlur)
  doc.addEventListener('visibilitychange', onVisibility)

  return () => {
    target.removeEventListener('keydown', onKeyDown, true)
    target.removeEventListener('pointerdown', onPointerDown, true)
    target.removeEventListener('blur', onBlur)
    doc.removeEventListener('visibilitychange', onVisibility)
    disable()
  }
}
