/* The logic of the UI foundation, without a browser:
   the right-click menu's providers, the sidebar's width and look, browser
   storage, keyboard shortcuts, the tooltip that closes on scroll, the
   settings sections and the interface language. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

class FakeElement {}
;(globalThis as Record<string, unknown>).Element ??= FakeElement
const E = globalThis.Element as unknown as new () => Element

const { addContextFallback, itemsFromPath, keyLabel, setContextItems, tidy } = await import('../src/shared/lib/context-menu.ts')
const { SIDEBAR, TOOLS_PANEL, clampWidth, readWidth } = await import('../src/shared/lib/panel-size.ts')
const { RAIL_MEDIA, sidebarLook } = await import('../src/features/sidebar-rail/model.ts')
const { STORAGE_KEYS, readStored, removeStored, writeStored, writeStoredJson } = await import('../src/shared/storage.ts')
const keys = await import('../src/shared/lib/keybindings.ts')
const { createTooltipHoverTracker } = await import('../src/shared/lib/tooltip-hover.ts')
const settings = await import('../src/features/settings/model.ts')
const { detectSystemLang, initLang, lang, locale, pluralIndex, setLangForTests, t, tn } = await import('../src/shared/i18n/index.ts')
const { ru } = await import('../src/shared/i18n/ru.ts')
const { zh } = await import('../src/shared/i18n/zh.ts')
const { ja } = await import('../src/shared/i18n/ja.ts')
const { ko } = await import('../src/shared/i18n/ko.ts')
const { es } = await import('../src/shared/i18n/es.ts')

const ev = {} as MouseEvent
const item = (label: string) => ({ label, run: () => {} })
const labels = (entries: ReturnType<typeof tidy>) => entries.map(x => (x === 'sep' ? '|' : x.label))

describe('right-click menu', () => {
  it('keeps separators only between items', () => {
    assert.deepEqual(labels(tidy(['sep', item('a'), 'sep', 'sep', item('b'), 'sep'])), ['a', '|', 'b'])
    assert.deepEqual(tidy(['sep']), [])
  })
  it('asks the nearest place first, then the fallbacks, and offers nothing without them', () => {
    const inner = new E()
    const outer = new E()
    setContextItems(outer, () => [item('outer')])
    setContextItems(inner, () => null)
    assert.deepEqual(labels(itemsFromPath([inner, outer], ev) ?? []), ['outer'])
    setContextItems(inner, () => [item('inner')])
    assert.deepEqual(labels(itemsFromPath([inner, outer], ev) ?? []), ['inner'])
    const off = addContextFallback(() => [item('fallback')])
    assert.deepEqual(labels(itemsFromPath([new E()], ev) ?? []), ['fallback'])
    off()
    assert.equal(itemsFromPath([new E()], ev), null)
  })
  it('names the key the way the system does', () => {
    assert.equal(keyLabel('C', true), '⌘C')
    assert.equal(keyLabel('C', false), 'Ctrl+C')
  })
})

describe('sidebar width and look', () => {
  it('stays within its limits and drops a broken remembered width', () => {
    for (const panel of [SIDEBAR, TOOLS_PANEL]) {
      assert.equal(clampWidth(panel, 100), panel.min)
      assert.equal(clampWidth(panel, 900), panel.max)
      assert.equal(clampWidth(panel, 300), 300)
      assert.equal(readWidth(panel, '320'), 320)
      assert.equal(readWidth(panel, 'abc'), null)
      assert.equal(readWidth(panel, ''), null)
    }
  })
  it('folds to a rail only in Settings on a mid-size window, never when collapsed by hand', () => {
    const base = { collapsed: false, settings: true, railWindow: true, unfolded: false }
    assert.equal(sidebarLook(base), 'rail')
    assert.equal(sidebarLook({ ...base, unfolded: true }), 'full')
    assert.equal(sidebarLook({ ...base, settings: false }), 'full')
    assert.equal(sidebarLook({ ...base, railWindow: false }), 'full')
    assert.equal(sidebarLook({ ...base, collapsed: true }), 'hidden')
    assert.match(RAIL_MEDIA, /min-width: 901px.*max-width: 1440px/)
  })
})

describe('browser storage', () => {
  const memory = () => {
    const data = new Map<string, string>()
    return { getItem: (k: string) => data.get(k) ?? null, setItem: (k: string, v: string) => void data.set(k, v),
      removeItem: (k: string) => void data.delete(k) }
  }
  it('reads back what it wrote and removes it', () => {
    const store = memory()
    assert.equal(writeStored(STORAGE_KEYS.sidebarWidth, '300', store), true)
    assert.equal(readStored(STORAGE_KEYS.sidebarWidth, store), '300')
    assert.equal(removeStored(STORAGE_KEYS.sidebarWidth, store), true)
    assert.equal(readStored(STORAGE_KEYS.sidebarWidth, store), null)
  })
  it('never throws when storage is closed, full or the value is not JSON', () => {
    const broken = { getItem: () => { throw new Error('closed') }, setItem: () => { throw new Error('full') },
      removeItem: () => { throw new Error('closed') } }
    assert.equal(readStored(STORAGE_KEYS.lang, broken), null)
    assert.equal(writeStored(STORAGE_KEYS.lang, 'ru', broken), false)
    assert.equal(writeStored(STORAGE_KEYS.lang, 'ru', null), false)
    const cycle: Record<string, unknown> = {}
    cycle.self = cycle
    assert.equal(writeStoredJson(STORAGE_KEYS.keybindings, cycle, memory()), false)
  })
  it('keeps every key under the app\'s own prefix', () => {
    for (const key of Object.values(STORAGE_KEYS)) assert.match(key.name, /^anclav\./)
  })
})

describe('keyboard shortcuts', () => {
  const press = (key: string, code: string, mods: Partial<Record<'metaKey' | 'ctrlKey' | 'altKey' | 'shiftKey', boolean>> = {}) =>
    ({ key, code, metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, ...mods })
  it('binds the app\'s actions by default', () => {
    const bindings = keys.resolveBindings()
    assert.equal(bindings['sidebar.toggle'], 'mod+b')
    assert.equal(bindings['settings.open'], 'mod+,')
    assert.equal(bindings['profile.new'], 'mod+n')
    assert.deepEqual(keys.conflicts(bindings), {})
  })
  it('names a shortcut per system and finds the action by the physical key', () => {
    assert.equal(keys.shortcutLabel('mod+shift+k', true), '⇧⌘K')
    assert.equal(keys.shortcutLabel('mod+shift+k', false), 'Ctrl+Shift+K')
    const bindings = keys.resolveBindings()
    // A Cyrillic layout sends another letter for the same key.
    assert.equal(keys.globalActionFor(press('и', 'KeyB', { metaKey: true }), bindings, true), 'sidebar.toggle')
    assert.equal(keys.globalActionFor(press(',', 'Comma', { ctrlKey: true }), bindings, false), 'settings.open')
    assert.equal(keys.globalActionFor(press('b', 'KeyB'), bindings, true), '')
  })
  it('reloads by the physical R key in any layout', async () => {
    const { isReloadKey } = await import('../src/shared/lib/desktop.ts')
    const key = (code: string, mods: { metaKey?: boolean; ctrlKey?: boolean; altKey?: boolean }) =>
      ({ code, metaKey: false, ctrlKey: false, altKey: false, ...mods })
    assert.ok(isReloadKey(key('KeyR', { metaKey: true })))
    assert.ok(isReloadKey(key('KeyR', { ctrlKey: true })))
    assert.ok(!isReloadKey(key('KeyR', {})))
    assert.ok(!isReloadKey(key('KeyR', { metaKey: true, altKey: true })))
    assert.ok(!isReloadKey(key('KeyT', { metaKey: true })))
  })
  it('swaps a shortcut another action hears, and keeps the fixed ones', () => {
    // ⌘B for the terminal: the sidebar (heard on every page) takes ⌘T.
    const done = keys.rebind({}, 'terminal.open', 'mod+b')
    assert.ok(!done.refused)
    if (done.refused) return
    assert.deepEqual(done.swapped, ['sidebar.toggle'])
    const bindings = keys.resolveBindings(done.overrides)
    assert.equal(bindings['terminal.open'], 'mod+b')
    assert.equal(bindings['sidebar.toggle'], 'mod+t')
    assert.deepEqual(keys.conflicts(bindings), {})
    // A free shortcut is taken as it is.
    assert.deepEqual(keys.rebind({}, 'machine.toggle', 'mod+g'), { refused: false, overrides: { 'machine.toggle': 'mod+g' }, swapped: [] })
    assert.deepEqual(keys.rebind({}, 'terminal.open', 'mod+3'), { refused: true, by: 'profile.nth' })
    assert.deepEqual(keys.rebind({}, 'profile.new', 'mod+w'), { refused: true, by: 'pane.close' })
    assert.deepEqual(keys.rebind({}, 'profile.new', 'mod+shift+w', false), { refused: true, by: 'pane.close' })
    assert.equal(keys.rebind({}, 'profile.new', 'mod+w', false).refused, false, 'off a Mac Ctrl+W is free')
    assert.equal(keys.rebind({}, 'terminal.open', 'mod+shift+3').refused, false)
  })
  it('keeps a rebinding, reports a clash and warns about what the system keeps', () => {
    const own = keys.withBinding({}, 'profile.new', 'mod+b')
    const bindings = keys.resolveBindings(own)
    assert.deepEqual(keys.conflicts(bindings)['profile.new'], ['sidebar.toggle'])
    assert.deepEqual(keys.withBinding(own, 'profile.new', null), {})
    assert.equal(keys.reservedBySystem('mod+q'), true)
    assert.equal(keys.reservedBySystem('mod+n'), false)
    assert.deepEqual(keys.readOverrides('{"profile.new":"mod+j","gone":"x","sidebar.toggle":1}'), { 'profile.new': 'mod+j' })
    assert.deepEqual(keys.readOverrides('not json'), {})
  })
})

describe('tooltip on scroll', () => {
  const trigger = (focus: 'none' | 'visible') => {
    const focused = { matches: (s: string) => s === ':focus-visible' && focus === 'visible' }
    return { ownerDocument: { activeElement: focus === 'none' ? null : focused }, contains: (o: unknown) => o === focused }
  }
  const actions = () => {
    const ref = { closed: 0, current: { close() { ref.closed += 1 } } }
    return ref
  }
  it('closes a tooltip opened by hover once, and leaves a keyboard-focused one', () => {
    const tracker = createTooltipHoverTracker()
    const hovered = actions()
    tracker.hover(trigger('none') as never, hovered)
    tracker.dismissUnfocused()
    tracker.dismissUnfocused()
    assert.equal(hovered.closed, 1)
    const focused = actions()
    tracker.hover(trigger('visible') as never, focused)
    tracker.dismissUnfocused()
    assert.equal(focused.closed, 0)
  })
})

describe('settings sections', () => {
  it('organizes settings into 8 single-word sections, remaps legacy aliases, and falls back to the first', () => {
    assert.equal(settings.SETTINGS_ITEMS.length, 8)
    assert.deepEqual(settings.SETTINGS_GROUPS.map(g => g.items.length), [4, 4])
    assert.equal(settings.sectionFromHash('#settings/terminal'), 'terminal')
    assert.equal(settings.sectionFromHash('#settings/appearance-terminal'), 'appearance')
    assert.equal(settings.sectionFromHash('#settings/integrations'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/integrations-labs'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/labs'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/servers'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/ssh'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/mcp'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/extension'), 'integrations')
    assert.equal(settings.sectionFromHash('#settings/image'), 'machines')
    assert.equal(settings.sectionFromHash('#settings/storage'), 'machines')
    assert.equal(settings.sectionFromHash('#settings/machines-storage'), 'machines')
    assert.equal(settings.sectionFromHash('#settings/proxies'), 'network')
    assert.equal(settings.sectionFromHash('#settings/entry'), 'network')
    assert.equal(settings.sectionFromHash('#settings/network-security'), 'network')
    assert.equal(settings.sectionFromHash('#settings/security'), 'security')
    assert.equal(settings.sectionFromHash('#settings/secrets'), 'security')
    assert.equal(settings.sectionFromHash('#settings/privacy'), 'security')
    assert.equal(settings.sectionFromHash('#settings/vault'), 'security')
    assert.equal(settings.sectionFromHash('#settings/about'), 'general')
    assert.equal(settings.sectionFromHash('#settings/nope'), settings.DEFAULT_SECTION)
    assert.equal(settings.sectionFromHash('#components'), settings.DEFAULT_SECTION)
    assert.equal(settings.hashOfSection('network'), '#settings/network')
    assert.equal(settings.hashOfSection('security'), '#settings/security')
  })
  it('finds a section by its words and says which words matched', () => {
    assert.deepEqual(settings.searchSections('kernel').map(s => s.id), ['machines'])
    assert.deepEqual(settings.searchSections('shortcut').map(s => s.id), ['keyboard'])
    const integrations = settings.SETTINGS_ITEMS.find(s => s.id === 'integrations')!
    assert.deepEqual(settings.matchedWords(integrations, 'conf'), ['config'])
    assert.deepEqual(settings.searchSections('   '), [])
  })
})

describe('interface language', () => {
  afterEach(() => setLangForTests('en'))
  it('is English with English quotes by default; placeholders and plurals filled', () => {
    assert.equal(t('Open «{name}»', { name: '«x»' }), 'Open “«x»”')
    assert.equal(tn(1, { one: '{n} core', other: '{n} cores' }), '1 core')
    assert.equal(tn(4, { one: '{n} core', other: '{n} cores' }), '4 cores')
  })
  it('reads Russian from the catalog with three plural forms; a missing entry stays English', () => {
    setLangForTests('ru', ru)
    assert.equal(t('Settings'), 'Настройки')
    assert.deepEqual([1, 2, 5, 21].map(n => tn(n, { one: '{n} core', other: '{n} cores' })),
      ['1 ядро', '2 ядра', '5 ядер', '21 ядро'])
    assert.equal(t('A text nobody translated'), 'A text nobody translated')
  })
  it('computes pluralIndex for all six languages', () => {
    assert.deepEqual([0, 1, 2, 5].map(n => pluralIndex('en', n)), [1, 0, 1, 1])
    assert.deepEqual([0, 1, 2, 5, 21, 22, 25].map(n => pluralIndex('ru', n)), [2, 0, 1, 2, 0, 1, 2])
    // A fraction takes the `few` form: «1,5 файла», «0,5 файла».
    assert.deepEqual([1.5, 0.5, 2.5].map(n => pluralIndex('ru', n)), [1, 1, 1])
    assert.deepEqual([0, 1, 2, 5].map(n => pluralIndex('zh', n)), [0, 0, 0, 0])
    assert.deepEqual([0, 1, 2, 5].map(n => pluralIndex('ja', n)), [0, 0, 0, 0])
    assert.deepEqual([0, 1, 2, 5].map(n => pluralIndex('ko', n)), [0, 0, 0, 0])
    assert.deepEqual([0, 1, 2, 5].map(n => pluralIndex('es', n)), [1, 0, 1, 1])
  })
  it('formats plurals with tn across all six languages', () => {
    const forms = { one: '{n} core', other: '{n} cores' }
    const cases: Array<['en' | 'ru' | 'zh' | 'ja' | 'ko' | 'es', Record<string, string> | undefined, number[], string[]]> = [
      ['en', undefined, [1, 2], ['1 core', '2 cores']],
      ['ru', ru, [1, 2, 5], ['1 ядро', '2 ядра', '5 ядер']],
      ['zh', zh, [0, 1, 4], ['0 核', '1 核', '4 核']],
      ['ja', ja, [0, 1, 4], ['0 コア', '1 コア', '4 コア']],
      ['ko', ko, [0, 1, 4], ['0코어', '1코어', '4코어']],
      ['es', es, [0, 1, 4], ['0 núcleos', '1 núcleo', '4 núcleos']],
    ]
    for (const [code, catalog, counts, expected] of cases) {
      setLangForTests(code, catalog)
      assert.deepEqual(counts.map(n => tn(n, forms)), expected, code)
    }
  })
  it('maps locale() and initLang() across all six languages with English fallback', () => {
    const expected: Record<'en' | 'ru' | 'zh' | 'ja' | 'ko' | 'es', string> = {
      en: 'en-US',
      ru: 'ru-RU',
      zh: 'zh-CN',
      ja: 'ja-JP',
      ko: 'ko-KR',
      es: 'es-ES',
    }
    for (const [code, tag] of Object.entries(expected)) {
      initLang(code)
      assert.equal(lang(), code)
      assert.equal(locale(), tag)
    }
    initLang('fr', [])
    assert.equal(lang(), 'en')
    assert.equal(locale(), 'en-US')
    initLang(null, [])
    assert.equal(lang(), 'en')
    // Unset language follows system preferences across our 6 locales, while explicit picks win.
    assert.equal(detectSystemLang(['ru-RU', 'en-US']), 'ru')
    assert.equal(detectSystemLang(['zh-Hans-CN']), 'zh')
    assert.equal(detectSystemLang(['fr-FR', 'es-MX']), 'es')
    assert.equal(detectSystemLang(['fr-FR', 'de-DE']), 'en')
    initLang(null, ['ja-JP', 'en-US'])
    assert.equal(lang(), 'ja')
    initLang('en', ['ru-RU'])
    assert.equal(lang(), 'en')
  })
})
