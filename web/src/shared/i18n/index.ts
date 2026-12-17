/* Interface language. Source strings in code are English: `t('Save')`,
   `t('{n} files left', { n })`. Other languages are catalogs keyed by the
   English text (`ru.ts`, `zh.ts`, `ja.ts`, `ko.ts`, `es.ts`); a missing entry
   falls back to English.

   Plurals: `tn(n, { one: '{n} file', other: '{n} files' })`. English and
   Spanish pick `one`/`other`; CJK (`zh`, `ja`, `ko`) uses a single form;
   Russian stores `one|few|many`, chosen with `Intl.PluralRules`.

   The language comes from the core's settings before the first render
   (`initLang`, `shared/ui-settings.ts`): switching reloads the page, so strings
   computed at module load (option lists, labels) are right too. Before the
   person picks a language in Settings → General (`language: null`), it follows
   the system's preferred language (`navigator.languages`) when it matches one
   of our 6 languages, otherwise falls back to English.

   A catalog is its own chunk, loaded only for its language (`loadCatalog`,
   awaited by the entry point before the first render): English pages do not
   carry non-English catalogs. */
export type Lang = 'en' | 'ru' | 'zh' | 'ja' | 'ko' | 'es'

export const LANGS: { value: Lang; label: string }[] = [
  { value: 'en', label: 'English' },
  { value: 'ru', label: 'Русский' },
  { value: 'zh', label: '简体中文' },
  { value: 'ja', label: '日本語' },
  { value: 'ko', label: '한국어' },
  { value: 'es', label: 'Español' },
]

const CATALOGS: Record<Lang, Record<string, string>> = { en: {}, ru: {}, zh: {}, ja: {}, ko: {}, es: {} }
const LOADERS: Record<Lang, () => Promise<Record<string, string>>> = {
  en: async () => ({}),
  ru: async () => (await import('./ru')).ru,
  zh: async () => (await import('./zh')).zh,
  ja: async () => (await import('./ja')).ja,
  ko: async () => (await import('./ko')).ko,
  es: async () => (await import('./es')).es,
}
const KNOWN = new Set<string>(['en', 'ru', 'zh', 'ja', 'ko', 'es'])
const LOCALES: Record<Lang, string> = {
  en: 'en-US',
  ru: 'ru-RU',
  zh: 'zh-CN',
  ja: 'ja-JP',
  ko: 'ko-KR',
  es: 'es-ES',
}

let current: Lang = 'en'

export function isLang(value: string): value is Lang {
  return KNOWN.has(value)
}

/** Best match among our 6 languages from a BCP-47 preference list (defaulting
 *  to `navigator.languages`), falling back to English when none match. */
export function detectSystemLang(preferred?: readonly string[]): Lang {
  const list = preferred
    ?? (typeof navigator !== 'undefined'
      ? (navigator.languages?.length ? navigator.languages : navigator.language ? [navigator.language] : [])
      : [])
  for (const raw of list) {
    const base = raw.trim().toLowerCase().split(/[-_]/)[0]
    if (base && isLang(base)) return base
  }
  return 'en'
}

/** The language the person picked, before the first render; when unset or
 *  unknown, follows the system's preferred language with English fallback. */
export function initLang(saved: string | null, preferred?: readonly string[]): void {
  current = saved && isLang(saved) ? saved : detectSystemLang(preferred)
}

export function lang(): Lang {
  return current
}

/** Load the current language's catalog; entry points await it before rendering.
 *  A failed load leaves English — better than no page. */
export async function loadCatalog(): Promise<void> {
  try {
    CATALOGS[current] = await LOADERS[current]()
  } catch {
    // Chunk did not load (offline dev server, broken build) — English source strings.
  }
}

/** For tests: the language and, optionally, its catalog. */
export function setLangForTests(next: Lang, catalog?: Record<string, string>): void {
  current = next
  if (catalog) CATALOGS[next] = catalog
}

/** What `make` words in English, whatever the interface language is: for text
 *  that is not the app's own (the greeting a machine's terminal opens with). It
 *  must word everything at once, with no `await` inside. */
export function inEnglish<T>(make: () => T): T {
  const was = current
  current = 'en'
  try {
    return make()
  } finally {
    current = was
  }
}

/** After the choice is saved: reload, so every string is read in the new language. */
export function setLang(next: Lang): void {
  current = next
  window.location.reload()
}

/** A value for a `{name}` placeholder; empty ones (`null`, `undefined`) show as nothing. */
export type TextVars = Record<string, string | number | null | undefined>

function fill(text: string, vars?: TextVars): string {
  if (!vars) return text
  return text.replace(/\{(\w+)\}/g, (whole, name: string) => (name in vars ? String(vars[name] ?? '') : whole))
}

/** English text shows English quotes: the source strings were written with
 *  «guillemets», which read as Russian in an English window. Only the
 *  source text is changed — values put into `{name}` stay as they are. */
export function englishQuotes(text: string): string {
  return text.replaceAll('«', '“').replaceAll('»', '”')
}

/** Text in the interface language; `{name}` placeholders from `vars`. `context`
 *  tells apart one English text that another language words differently (Russian
 *  gender: «Installed» said of a profile or of an image); the catalog key is then
 *  `text` + `\u0004` + `context` (like gettext msgctxt). */
export function t(text: string, vars?: TextVars, context?: string): string {
  const catalog = CATALOGS[current]
  const found = (context ? catalog[`${text}\u0004${context}`] : undefined) ?? catalog[text]
  return fill(found ?? (current === 'en' ? englishQuotes(text) : text), vars)
}

/** Count with the noun agreeing in the interface language; `{n}` is the number.
 *  `context` — another case of the same words (Russian: «3 turns» as a subject or after a preposition). */
export function tn(n: number, forms: { one: string; other: string }, vars?: TextVars, context?: string): string {
  const all = { n: num(n, 2), ...vars }
  const key = `${forms.one}|${forms.other}`
  const translated = (context ? CATALOGS[current][`${key}\u0004${context}`] : undefined) ?? CATALOGS[current][key]
  if (translated) {
    const list = translated.split('|')
    const index = pluralIndex(current, n)
    return fill(list[Math.min(index, list.length - 1)], all)
  }
  const source = pluralIndex('en', n) === 0 ? forms.one : forms.other
  return fill(current === 'en' ? englishQuotes(source) : source, all)
}

const pluralRules = new Map<Lang, Intl.PluralRules>()

/** Position of the plural form in a catalog entry: Russian one|few|many,
 *  CJK single form, English/Spanish one|other. Matches `num(n, 2)` rounding
 *  (`maximumFractionDigits: 2`) so the noun agrees with the printed number.
 *  Russian says a fraction with the `few` form (one and a half «files» as
 *  after 2, 3, 4), which `Intl.PluralRules` calls `other`. */
export function pluralIndex(language: Lang, n: number): number {
  if (language === 'zh' || language === 'ja' || language === 'ko') return 0
  let rules = pluralRules.get(language)
  if (!rules) pluralRules.set(language, (rules = new Intl.PluralRules(language, { maximumFractionDigits: 2 })))
  const rule = rules.select(n)
  if (language === 'ru') return rule === 'one' ? 0 : rule === 'many' ? 2 : 1
  return rule === 'one' ? 0 : 1
}

/** Locale tag for dates and numbers (`toLocaleString`). */
export function locale(): string {
  return LOCALES[current]
}

const numberFormats = new Map<string, Intl.NumberFormat>()

/** A number as the interface language writes it («1,5» in Russian, «1.5» in
 *  English), with at most `digits` after the point. */
export function num(n: number, digits = 1): string {
  const key = `${current}|${digits}`
  let f = numberFormats.get(key)
  if (!f) numberFormats.set(key, (f = new Intl.NumberFormat(locale(), { maximumFractionDigits: digits })))
  return f.format(n)
}
