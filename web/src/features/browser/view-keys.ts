/* The person's keys and clipboard on the browser's screen (ADR 0009). Keys
   reach the machine translated (`keys.ts`), ahead of noVNC's own handling.
   The clipboard passes only when the person asks: ⌘V sends the computer's
   text first; what the machine copies reaches the computer only once right
   after the person pressed ⌘C or ⌘X or clicked on the page (a page's own
   «Copy» button), never at any other time (a program in the machine could
   swap what the person copied). */
import type RFB from '@novnc/novnc'

import { api } from '~/shared/api'

import { CLICK_COPY_WINDOW_MS, CopyGate, type Key, type KeyIn, KeyTranslator, PASTE_DWELL_MS } from './keys'

const read = (e: KeyboardEvent): KeyIn =>
  ({ key: e.key, code: e.code, meta: e.metaKey, alt: e.altKey, ctrl: e.ctrlKey, shift: e.shiftKey })

/** Takes the keys on `screen` (noVNC's canvas inside it) for `view`; returns
 *  how to stop. In `embedded` mode, main-window shell shortcuts pass through
 *  and leaving `screen` focus immediately releases any held modifiers. */
export function keysFor(
  view: RFB,
  screen: HTMLElement,
  opts?: { embedded?: boolean; copy?: CopyGate },
): () => void {
  const keys = new KeyTranslator(opts?.embedded === true)
  const copy = opts?.copy ?? new CopyGate()
  const send = (list: readonly Key[]) => { for (const k of list) view.sendKey(k.keysym, k.code ?? '', k.down) }
  const sendDwell = (list: readonly Key[]) => {
    const downs = list.filter(k => k.down)
    const ups = list.filter(k => !k.down)
    send(downs)
    if (ups.length > 0) setTimeout(() => send(ups), PASTE_DWELL_MS)
  }
  const handle = (e: KeyboardEvent, down: boolean) => {
    if (!screen.contains(e.target as Node | null)) return
    const out = down ? keys.down(read(e)) : keys.up(read(e))
    if (out.pass) {
      // Stop propagation so noVNC's canvas listener never eats passed-through
      // window/OS/IME events; leave preventDefault uncalled so OS/IME handles them.
      e.stopPropagation()
      if (e.key !== 'Dead') send(keys.releaseAll())
      return
    }
    e.preventDefault()
    e.stopPropagation()
    if (out.copy) copy.ask(performance.now())
    if (!out.paste) {
      send(out.keys)
      return
    }
    api.browserPaste().then(text => {
      view.clipboardPasteFrom(text)
      sendDwell(keys.pasteKeys())
    }, () => {})
  }
  const onDown = (e: KeyboardEvent) => handle(e, true)
  const onUp = (e: KeyboardEvent) => handle(e, false)
  const onBlur = () => {
    copy.clear()
    send(keys.releaseAll())
  }
  const onFocusOut = (e: FocusEvent) => {
    if (!screen.contains(e.relatedTarget as Node | null)) {
      copy.clear()
      send(keys.releaseAll())
    }
  }
  // A page's own «Copy» button: a primary press opens a one-shot window, and
  // the rest of the same click (release, click) keeps a still-unused one open
  // (captured before noVNC stops propagation or prevents click). A copy that
  // already passed is never followed by another one of the same click.
  const onPress = (e: MouseEvent) => {
    if (e.button === 0) copy.ask(performance.now(), CLICK_COPY_WINDOW_MS)
  }
  const onRelease = (e: MouseEvent) => {
    if (e.button === 0) copy.extend(performance.now(), CLICK_COPY_WINDOW_MS)
  }
  const onCopied = (e: Event) => {
    const text = (e as CustomEvent<{ text: string }>).detail.text
    // Never let an empty X11 selection clear burn the gate before real text arrives.
    if (!text) return
    if (copy.take(performance.now())) api.browserCopy(text).catch(() => {})
  }
  // Before noVNC's own listeners on its canvas.
  screen.addEventListener('keydown', onDown, true)
  screen.addEventListener('keyup', onUp, true)
  screen.addEventListener('pointerdown', onPress, true)
  screen.addEventListener('mousedown', onPress, true)
  screen.addEventListener('pointerup', onRelease, true)
  screen.addEventListener('mouseup', onRelease, true)
  screen.addEventListener('click', onRelease, true)
  screen.addEventListener('focusout', onFocusOut)
  window.addEventListener('blur', onBlur)
  view.addEventListener('clipboard', onCopied)
  return () => {
    screen.removeEventListener('keydown', onDown, true)
    screen.removeEventListener('keyup', onUp, true)
    screen.removeEventListener('pointerdown', onPress, true)
    screen.removeEventListener('mousedown', onPress, true)
    screen.removeEventListener('pointerup', onRelease, true)
    screen.removeEventListener('mouseup', onRelease, true)
    screen.removeEventListener('click', onRelease, true)
    screen.removeEventListener('focusout', onFocusOut)
    window.removeEventListener('blur', onBlur)
    view.removeEventListener('clipboard', onCopied)
  }
}
