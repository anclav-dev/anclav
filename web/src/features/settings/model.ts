/* «Settings» sections (veil's `lib/settingsNav.ts`, our sections): one table
   from which the side navigation, the breadcrumb and the address
   (`#settings/<section>`) are drawn, and the section search looks by the
   section's name and words. As in T3: sections in groups, each with an icon
   and a short name. Pure rules, no React. */
import { t } from '~/shared/i18n'

export type SettingsSectionId =
  | 'general'
  | 'appearance'
  | 'keyboard'
  | 'machines'
  | 'network'
  | 'integrations'

export type AppearanceTab = 'appearance' | 'terminal'

/** Legacy `#settings/<section>` aliases kept for bookmarks, tests, and deep links. */
const LEGACY_SECTION_ALIASES: Record<string, SettingsSectionId> = {
  about: 'general',
  terminal: 'appearance',
  image: 'machines',
  storage: 'machines',
  proxies: 'network',
  entry: 'network',
  secrets: 'network',
  privacy: 'network',
  servers: 'integrations',
  ssh: 'integrations',
  mcp: 'integrations',
  extension: 'integrations',
}

export type SettingsNavItem = {
  id: SettingsSectionId
  label: string
  /** Words for the section search: what is in it. */
  words: string
}

export type SettingsNavGroup = { heading: string; items: SettingsNavItem[] }

export const SETTINGS_GROUPS: SettingsNavGroup[] = [
  {
    heading: t('Workspace'),
    items: [
      { id: 'general', label: t('General'), words: t('language english russian menu bar version build about updates diagnostics') },
      { id: 'appearance', label: t('Appearance & Terminal'), words: t('appearance colours palette background surface sidebar panels foreground accent theme code syntax font typography motion contrast popups terminal shell size line cursor scrollback copy paste option meta bell window greeting welcome logo') },
      { id: 'keyboard', label: t('Keyboard'), words: t('shortcuts keys hotkeys sidebar settings new profile') },
    ],
  },
  {
    heading: t('Environment'),
    items: [
      { id: 'machines', label: t('Machines & Storage'), words: t('idle unused stop memory minutes sleep agents update automatically vm runtime image kernel debian import build version storage cache installers binary disk space clear') },
      { id: 'network', label: t('Network & Security'), words: t('proxy socks5 http exit library import bulk check ping country entry hop hide proxy ip tor wireguard ssh tunnel secrets secret store passwords keys keychain 1password bitwarden password manager vault folder collection unlock move recovery panic lock connection log days size clear logs history privacy metadata exif gps upload strip') },
      { id: 'integrations', label: t('Integrations & Labs'), words: t('ssh config host include agent cursor zed claude code claude desktop orca t3 opencode herdr terminal mcp model context protocol stdio tools extension preview cookies session transfer chrome brave firefox labs remote servers beta linux kvm route around the clock') },
    ],
  },
]

export const SETTINGS_ITEMS: SettingsNavItem[] = SETTINGS_GROUPS.flatMap(g => g.items)

export const DEFAULT_SECTION: SettingsSectionId = 'general'

export function isSettingsSection(value: string): value is SettingsSectionId {
  return SETTINGS_ITEMS.some(i => i.id === value)
}

/** Resolves a canonical section id or legacy alias, or `null` if unknown. */
export function resolveSettingsSection(value: string): SettingsSectionId | null {
  if (isSettingsSection(value)) return value
  return LEGACY_SECTION_ALIASES[value] ?? null
}

export function sectionLabel(id: SettingsSectionId): string {
  return SETTINGS_ITEMS.find(i => i.id === id)?.label || t('Settings')
}

/** The section from the `#settings/<section>` address; legacy ids remap cleanly,
 *  missing or foreign falls back to the first. */
export function sectionFromHash(hash: string): SettingsSectionId {
  const [tab, section = ''] = hash.replace(/^#/, '').split('/')
  if (tab !== 'settings') return DEFAULT_SECTION
  return resolveSettingsSection(section) ?? DEFAULT_SECTION
}

/** When `#settings/terminal` or `#settings/appearance` is visited, returns the
 *  corresponding inner tab of «Appearance & Terminal», or `null` otherwise. */
export function appearanceTabFromHash(hash: string): AppearanceTab | null {
  const [tab, section = ''] = hash.replace(/^#/, '').split('/')
  if (tab !== 'settings') return null
  if (section === 'terminal') return 'terminal'
  if (section === 'appearance') return 'appearance'
  return null
}

export function hashOfSection(id: SettingsSectionId): string {
  return `#settings/${id}`
}

/** Lower case; the Russian «yo» reads as «ye», as people type it. */
const norm = (s: string) => s.toLowerCase().replaceAll('\u0451', '\u0435')

/** One query word against one word of the section: a piece of it, or the
 *  same word in another form (a common start, all but the last two letters). */
function sameWord(query: string, word: string): boolean {
  if (word.includes(query)) return true
  const need = Math.max(4, query.length - 2)
  if (query.length < need || word.length < need) return false
  return query.slice(0, need) === word.slice(0, need)
}

/** The section's words a query word finds — shown under the result: why this
 *  section was found, in the reader's words. */
export function matchedWords(item: SettingsNavItem, query: string): string[] {
  const asked = norm(query).split(/\s+/).filter(Boolean)
  const own = item.words.split(/\s+/).filter(Boolean)
  return [...new Set(own.filter(w => asked.some(q => sameWord(q, norm(w)))))]
}

/** Section search: by name and words, ignoring case, and by other forms of a word. */
export function searchSections(query: string): SettingsNavItem[] {
  const words = norm(query).split(/\s+/).filter(Boolean)
  if (!words.length) return []
  return SETTINGS_ITEMS.filter(item => {
    const hay = norm(`${item.label} ${item.words}`)
    const own = hay.split(/\s+/).filter(Boolean)
    return words.every(w => hay.includes(w) || own.some(o => sameWord(w, o)))
  })
}
