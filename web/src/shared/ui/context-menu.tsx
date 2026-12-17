/* The app's right-click menu is one for the whole window
   (`shared/lib/context-menu`, veil's `ContextMenuHost`): the system one («Look Up», «Translate», «Speech»…)
   is shown nowhere. Places provide items themselves (`useContextItems`);
   no own items — the common ones (field, link, selected text); nothing to
   offer — no menu at all. The look is as in the app's other menus
   (`ui/menu`), at the click point. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { Menu as MenuPrimitive } from '@base-ui/react/menu'
import {
  MenuCheckboxItem, MenuItem, MenuPopup, MenuSeparator, MenuShortcut, MenuSub, MenuSubPopup, MenuSubTrigger,
} from '~/shared/ui/menu'
import {
  genericItems, itemsFromPath, setContextItems, tidy, type Clipboard, type MenuEntry, type MenuProvider,
} from '~/shared/lib/context-menu'
import { api } from '~/shared/api'
import { desktopClipboardText } from '~/shared/lib/desktop'

export const clipboard: Clipboard = {
  write: text => api.clipboardWrite(text),
  read: desktopClipboardText,
}

/** Own right-click items at the `ref` element. */
export function useContextItems(ref: React.RefObject<Element | null>, provider: MenuProvider) {
  // The latest provider, read at click time; kept in an effect, not during
  // render (React's rule: refs are not read or written while rendering).
  const latest = useRef(provider)
  useEffect(() => {
    latest.current = provider
  })
  useEffect(() => {
    const el = ref.current
    if (!el) return
    setContextItems(el, e => latest.current(e))
    return () => setContextItems(el, null)
  })
}

type Open = { x: number; y: number; items: MenuEntry[] }

export function ContextMenuHost({ openLink }: { openLink?: (url: string) => void }) {
  const [open, setOpen] = useState<Open | null>(null)
  const linkRef = useRef(openLink)
  useEffect(() => {
    linkRef.current = openLink
  })

  const onContext = useCallback((e: MouseEvent) => {
    const path = e.composedPath()
    const target = path.find((n): n is Element => n instanceof Element) || null
    const own = itemsFromPath(path, e)
    const items = tidy(own || genericItems(target, clipboard,
      window.getSelection()?.toString() || '', linkRef.current))
    e.preventDefault()
    setOpen(items.length ? { x: e.clientX, y: e.clientY, items } : null)
  }, [])

  useEffect(() => {
    document.addEventListener('contextmenu', onContext, true)
    return () => document.removeEventListener('contextmenu', onContext, true)
  }, [onContext])

  const point = open ? { x: open.x, y: open.y } : null
  const anchor = point ? {
    getBoundingClientRect: () => DOMRect.fromRect({ x: point.x, y: point.y, width: 0, height: 0 }),
  } : undefined
  const renderEntries = (entries: MenuEntry[]) => entries.map((item, i) => {
    if (item === 'sep') return <MenuSeparator key={`s${i}`} />
    if ('items' in item) {
      return (
        <MenuSub key={`sub:${i}:${item.label}`}>
          <MenuSubTrigger disabled={item.disabled}>{item.label}</MenuSubTrigger>
          <MenuSubPopup>{renderEntries(tidy(item.items))}</MenuSubPopup>
        </MenuSub>
      )
    }
    if (item.checked !== undefined) {
      return (
        <MenuCheckboxItem key={`${i}:${item.label}`} checked={item.checked} disabled={item.disabled} hint={item.hint}
          onCheckedChange={() => { setOpen(null); item.run() }}>
          <span className="block truncate">{item.label}</span>
        </MenuCheckboxItem>
      )
    }
    return (
      <MenuItem key={`${i}:${item.label}`} disabled={item.disabled} hint={item.hint}
        variant={item.danger ? 'destructive' : 'default'}
        onClick={() => { setOpen(null); item.run() }}>
        <span className="min-w-0 flex-1 truncate">{item.label}</span>
        {item.shortcut ? <MenuShortcut>{item.shortcut}</MenuShortcut> : null}
      </MenuItem>
    )
  })
  return (
    <MenuPrimitive.Root open={Boolean(open)} onOpenChange={next => { if (!next) setOpen(null) }} modal={false}>
      <MenuPopup anchor={anchor} side="bottom" align="start" sideOffset={2} className="min-w-52" data-context-menu="">
        {renderEntries(open?.items || [])}
      </MenuPopup>
    </MenuPrimitive.Root>
  )
}
