/* The console's right-click menu — our own, instead of the system one
   («Look Up», «Translate», «Speech»…): each place has its own items.

   A place (the prompt field, a file, a diff, an answer) attaches an
   item provider to its element (`setContextItems`, in React —
   `useContextItems`): a right click looks for the nearest one along the
   event path (through the diff's shadow trees). No provider — the
   generic items (`genericItems`): input field, link, selected text.
   Nothing to offer — no menu at all.

   The look is `components/ContextMenuHost.tsx`. Here is the logic
   without React: `npm test` runs it. */
import { t } from '~/shared/i18n'
import { isWebPage } from '~/shared/lib/web-url'

export type MenuAction = {
  label: string
  /** Key caption (⌘C) — on the right. */
  shortcut?: string
  disabled?: boolean
  danger?: boolean
  /** What it does, when its words do not say it: shown to the side on hover. */
  hint?: string
  /** When set, reserves a trailing check slot and shows a check mark when true. */
  checked?: boolean
  run: () => void
}
export type MenuSubmenu = {
  label: string
  disabled?: boolean
  items: MenuEntry[]
}
export type MenuEntry = MenuAction | MenuSubmenu | 'sep'

/** Items for a click; null — this place has no menu (look further up). */
export type MenuProvider = (e: MouseEvent) => MenuEntry[] | null

const providers = new WeakMap<Element, MenuProvider>()

export function setContextItems(el: Element, provider: MenuProvider | null): void {
  if (provider) providers.set(el, provider)
  else providers.delete(el)
}

/** Providers without their own element (answer pieces — there are many,
 *  and they are drawn by someone other than whoever knows what to do with
 *  them): asked after the elements. */
const fallbacks = new Set<MenuProvider>()

export function addContextFallback(provider: MenuProvider): () => void {
  fallbacks.add(provider)
  return () => { fallbacks.delete(provider) }
}

/** Items of the nearest provider along the event path (innermost
 *  first), then those of the generic providers. */
export function itemsFromPath(path: EventTarget[], e: MouseEvent): MenuEntry[] | null {
  for (const node of path) {
    if (!(node instanceof Element)) continue
    const provider = providers.get(node)
    if (!provider) continue
    const items = provider(e)
    if (items && items.length) return items
  }
  for (const provider of fallbacks) {
    const items = provider(e)
    if (items && items.length) return items
  }
  return null
}

/** Separators — only between items: no doubles and none at the edges. */
export function tidy(entries: MenuEntry[]): MenuEntry[] {
  const out: MenuEntry[] = []
  for (const e of entries) {
    if (e === 'sep' && (!out.length || out[out.length - 1] === 'sep')) continue
    out.push(e)
  }
  while (out[out.length - 1] === 'sep') out.pop()
  return out
}

/** The key for the caption: ⌘ on Mac, Ctrl otherwise. */
export function keyLabel(key: string, mac: boolean): string {
  return mac ? `⌘${key}` : `Ctrl+${key}`
}

// ── editing text in fields
// ────────────────────────────────────────────────────

type Field = HTMLTextAreaElement | HTMLInputElement

const TEXT_INPUT = new Set(['text', 'search', 'url', 'email', 'tel', 'password', 'number', ''])

export function isTextField(el: Element | null): el is Field {
  if (el instanceof HTMLTextAreaElement) return true
  return el instanceof HTMLInputElement && TEXT_INPUT.has(el.type)
}

export function selectedIn(field: Field): string {
  const a = field.selectionStart ?? 0
  const b = field.selectionEnd ?? 0
  return field.value.slice(Math.min(a, b), Math.max(a, b))
}

/** Insert text in place of the selection as if it had been typed: React
 *  sees the edit (`onChange`), ⌘Z undoes it. */
export function typeInto(field: Field, text: string): void {
  field.focus()
  // `insertText` is the only path WebKit puts into the edit history.
  const done = typeof document.execCommand === 'function' && document.execCommand('insertText', false, text)
  if (done) return
  const a = field.selectionStart ?? field.value.length
  const b = field.selectionEnd ?? a
  field.setRangeText(text, a, b, 'end')
  field.dispatchEvent(new Event('input', { bubbles: true }))
}

/** Clipboard: writing — by the page; reading — by the app (`readClipboard`
 *  is passed by the caller: in the app window the page doesn't read the
 *  clipboard). */
export type Clipboard = { write: (text: string) => Promise<void>; read: () => Promise<string | null> }

/** Cut / Copy / Paste / Select all — for any field. */
export function fieldItems(field: Field, clip: Clipboard): MenuEntry[] {
  const chosen = selectedIn(field)
  const editable = !field.readOnly && !field.disabled
  const secret = field instanceof HTMLInputElement && field.type === 'password'
  return [
    ...(editable ? [{
      label: t('Cut'), disabled: !chosen || secret,
      run: () => { void clip.write(chosen).then(() => typeInto(field, ''), () => {}) },
    }] : []),
    { label: t('Copy', undefined, 'ru2'), disabled: !chosen || secret, run: () => { void clip.write(chosen).catch(() => {}) } },
    ...(editable ? [{
      label: t('Paste'),
      run: () => { void clip.read().then(text => { if (text) typeInto(field, text) }, () => {}) },
    }] : []),
    { label: t('Select all'), disabled: !field.value, run: () => { field.focus(); field.select() } },
  ]
}

/** The generic menu when the place has none of its own: field, link,
 *  selected text. */
export function genericItems(target: Element | null, clip: Clipboard,
  selection: string, openLink?: (url: string) => void): MenuEntry[] {
  const field = target?.closest('textarea, input')
  if (field && isTextField(field)) return fieldItems(field, clip)
  const link = target?.closest('a[href]') as HTMLAnchorElement | null
  const out: MenuEntry[] = []
  if (link && isWebPage(link.href)) {
    if (openLink) out.push({ label: t('Open the link'), run: () => openLink(link.href) })
    out.push({ label: t('Copy the link', undefined, 'ru2'), run: () => { void clip.write(link.href).catch(() => {}) } })
  }
  if (selection.trim()) {
    out.push('sep', { label: t('Copy', undefined, 'ru2'), run: () => { void clip.write(selection).catch(() => {}) } })
  }
  return tidy(out)
}
