/* The «Settings» side navigation: section search at the top (/ or ⌘F),
   sections in groups, an icon on each. As in T3: in a narrow window — a
   strip of icons, the search expands it over the page; the ↑/↓ arrows
   move through the results, Enter opens, Esc clears.

   Without account sign-in at the bottom (the app has none) and without
   searching individual lines: we search by sections and the words of what
   is in them (`../model`). */
import { useEffect, useRef, useState, useSyncExternalStore, type ComponentType, type KeyboardEvent } from 'react'
import {
  HardDriveIcon, KeyboardIcon, NetworkIcon, PaletteIcon, PlugIcon, SearchIcon,
  ShieldIcon, SlidersHorizontalIcon, TerminalIcon, XIcon,
} from 'lucide-react'

import { IconButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { SETTINGS_GROUPS, matchedWords, searchSections, sectionLabel, type SettingsSectionId } from '../model'
import { cn } from '~/shared/lib/cn'
import { isTyping } from '~/shared/lib/keybindings'
import { t } from '~/shared/i18n'
import { Hint } from '~/shared/ui/hint'

const ICONS: Record<SettingsSectionId, ComponentType<{ className?: string }>> = {
  general: SlidersHorizontalIcon,
  appearance: PaletteIcon,
  terminal: TerminalIcon,
  keyboard: KeyboardIcon,
  machines: HardDriveIcon,
  network: NetworkIcon,
  security: ShieldIcon,
  integrations: PlugIcon,
}

export function SettingsSectionIcon({ id, className }: { id: SettingsSectionId; className?: string }) {
  const Icon = ICONS[id]
  return <Icon className={cn('size-4 shrink-0 text-(--sidebar-icon-color)', className)} />
}

/** A narrow window (`narrow`, `<= 900px`): the navigation is a column of icons
 *  without captions, aligned with the app frame's narrow breakpoint so the
 *  icon column never overlaps the desktop collapsed-sidebar rescue toggle. */
const NARROW = '(max-width: 900px)'
function useNarrow(): boolean {
  return useSyncExternalStore(
    notify => {
      const query = window.matchMedia(NARROW)
      query.addEventListener('change', notify)
      return () => query.removeEventListener('change', notify)
    },
    () => window.matchMedia(NARROW).matches,
    () => false,
  )
}

export function SettingsSidebarNav({ active, onPick }: { // budget: veil's navigation and search, kept whole
  active: SettingsSectionId
  onPick: (id: SettingsSectionId) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  const [query, setQuery] = useState('')
  const [compactOpen, setCompactOpen] = useState(false)
  // A tooltip with the section name — only when the caption is not
  // visible.
  const iconsOnly = useNarrow() && !compactOpen
  const [current, setCurrent] = useState(0)
  const results = searchSections(query)
  const searching = query.trim().length > 0
  if (current > Math.max(results.length - 1, 0)) setCurrent(Math.max(results.length - 1, 0))

  // «/» and ⌘F — to the search, as in T3; in an input field «/» is just
  // a character.
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing) return
      const find = (e.metaKey || e.ctrlKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'f'
      const slash = e.key === '/' && !e.metaKey && !e.ctrlKey && !e.altKey
      if (!find && !slash) return
      const target = e.target
      if (target instanceof HTMLElement && ((slash && isTyping(target))
        || target.closest('[role="dialog"], [aria-modal="true"], [data-slot$="popup"], [data-keybinding-capture]'))) {
        return
      }
      e.preventDefault()
      setCompactOpen(true)
      input.current?.focus()
      input.current?.select()
    }
    window.addEventListener('keydown', onKey)
    return () => window.removeEventListener('keydown', onKey)
  }, [])

  const clear = () => { setQuery(''); setCurrent(0) }
  const pick = (id: SettingsSectionId) => { clear(); setCompactOpen(false); onPick(id) }

  const onSearchKey = (e: KeyboardEvent<HTMLInputElement>) => {
    if (e.nativeEvent.isComposing) return
    if (e.key === 'Escape' && query) { e.preventDefault(); e.stopPropagation(); clear(); return }
    if (!results.length) return
    if (e.key === 'ArrowDown') { e.preventDefault(); setCurrent(i => (i + 1) % results.length) }
    if (e.key === 'ArrowUp') { e.preventDefault(); setCurrent(i => (i - 1 + results.length) % results.length) }
    if (e.key === 'Enter') { e.preventDefault(); const hit = results[current]; if (hit) pick(hit.id) }
  }

  return (
    <nav aria-label={t('Settings sections')} data-app-sidebar data-settings-nav
      // Docked flush to the left edge from y = 0 to bottom (docs/DESIGN.md §17):
      // the top drag header stays pinned while only the section list scrolls.
      className={cn('flex h-full max-h-full w-60 shrink-0 flex-col overflow-hidden border-r border-border/60 text-sidebar-foreground narrow:w-14',
        compactOpen && 'narrow:absolute narrow:inset-y-0 narrow:start-0 narrow:z-raised narrow:w-60 narrow:bg-sidebar')}>
      <div data-settings-nav-drag data-tauri-drag-region aria-hidden
        className="hidden h-(--workspace-topbar-height) shrink-0 border-b border-border/60" />
      <div data-settings-nav-scroll
        className={cn('flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto overscroll-contain px-3 py-2 narrow:px-1.5', compactOpen && 'narrow:px-3')}>
        <div data-slot="settings-search" className={cn('flex h-8 items-center gap-2 rounded-md px-2 py-1.5 text-sm font-medium text-sidebar-muted-foreground hover:bg-sidebar-row-hover hover:text-sidebar-foreground has-[input:focus-visible]:ring-2 has-[input:focus-visible]:ring-inset has-[input:focus-visible]:ring-ring',
          !compactOpen && 'narrow:hidden')}>
          <SearchIcon aria-hidden className="size-4 shrink-0 text-sidebar-muted-foreground/80" />
          <Input variant="bare" ref={input} type="text" value={query} name="settings-search" autoComplete="off"
            onChange={e => { setQuery(e.currentTarget.value); setCurrent(0) }}
            onKeyDown={onSearchKey}
            onFocus={() => setCompactOpen(true)}
            onBlur={() => { if (!searching) setCompactOpen(false) }}
            placeholder={t('Search…')} aria-label={t('Search settings')} role="combobox"
            aria-autocomplete="list" aria-expanded={searching && results.length > 0}
            aria-controls={searching && results.length ? 'settings-search-results' : undefined}
            className="min-w-0 flex-1" />
          {searching ? (
            <IconButton size="icon-micro" variant="ghost-muted" className="shrink-0"
              label={t('Clear search')} onClick={() => { clear(); input.current?.focus() }}>
              <XIcon className="size-3" />
            </IconButton>
          ) : null}
        </div>
        {searching && !results.length ? (
          <p role="status" className="px-2 py-6 text-center text-xs text-sidebar-muted-foreground">{t('No such section')}</p>
        ) : null}
        {searching ? (
          <ul id={results.length ? 'settings-search-results' : undefined} role={results.length ? 'listbox' : undefined}
            aria-label={t('Sections found')} className="flex flex-col gap-0.5">
            {results.map((item, i) => (
              <li key={item.id} role="presentation">
                <SidebarMenuButton role="option" aria-selected={i === current} tabIndex={-1} isActive={i === current}
                  className="h-auto min-h-10 items-start py-1.5"
                  onMouseMove={() => setCurrent(i)} onClick={() => pick(item.id)}>
                  <SettingsSectionIcon id={item.id} className="mt-0.5" />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium text-sidebar-foreground">{item.label}</span>
                    {/* Why it was found — the matching words, not the whole
                        list of search words (it mixed languages). */}
                    {matchedWords(item, query).length ? (
                      <span className="block truncate text-2xs text-sidebar-muted-foreground/80">{matchedWords(item, query).join(', ')}</span>
                    ) : null}
                  </span>
                </SidebarMenuButton>
              </li>
            ))}
          </ul>
        ) : (
          <div className="flex flex-col gap-4">
            {compactOpen ? null : (
              <div className="hidden narrow:block">
                <SidebarMenuButton size="icon" aria-label={t('Search settings')} onClick={() => setCompactOpen(true)}>
                  <SearchIcon />
                </SidebarMenuButton>
              </div>
            )}
            {SETTINGS_GROUPS.map((group, index) => (
              <div key={group.heading}
                className="flex flex-col gap-1 narrow:border-t narrow:border-sidebar-border narrow:pt-4 narrow:first:border-t-0 narrow:first:pt-0">
                <h3 id={`settings-nav-group-${index}`}
                  className={cn('px-2 text-xs font-medium text-sidebar-muted-foreground/80', !compactOpen && 'narrow:sr-only')}>
                  {group.heading}
                </h3>
                <div role="group" aria-labelledby={`settings-nav-group-${index}`} className="flex flex-col gap-0.5">
                  {group.items.map(item => {
                    const on = item.id === active
                    return (
                      <Hint key={item.id} side="right" text={iconsOnly ? sectionLabel(item.id) : ''}>
                        <SidebarMenuButton data-settings-section={item.id}
                          aria-current={on ? 'page' : undefined} isActive={on} onClick={() => pick(item.id)}>
                          <SettingsSectionIcon id={item.id} />
                          <span className={cn('truncate', !compactOpen && 'narrow:sr-only')}>{item.label}</span>
                        </SidebarMenuButton>
                      </Hint>
                    )
                  })}
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </nav>
  )
}
