/* The page's own settings (language, rebound shortcuts) are the core's: what an
   earlier version kept in the browser moves there once, then leaves the browser. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { moveLegacy } from '../src/shared/ui-settings.ts'
import type { StorageLike } from '../src/shared/storage.ts'

function memory(entries: Record<string, string>): StorageLike & { entries: Record<string, string> } {
  return {
    entries,
    getItem: name => entries[name] ?? null,
    setItem: (name, value) => { entries[name] = value },
    removeItem: name => { delete entries[name] },
  }
}

describe('the page\'s settings', () => {
  it('what the browser kept moves to the core once', async () => {
    const browser = memory({ 'anclav.lang': 'ru', 'anclav.keybindings': '{"sidebar.toggle":"mod+shift+b","x":1}' })
    const moved = await moveLegacy({ language: null, keybindings: {}, uiSize: 17 }, browser)
    assert.deepEqual(moved, { language: 'ru', keybindings: { 'sidebar.toggle': 'mod+shift+b' }, uiSize: 17 })
    assert.deepEqual(browser.entries, {})
  })

  it('the core\'s own choice wins over what the browser kept', async () => {
    const browser = memory({ 'anclav.lang': 'ru', 'anclav.keybindings': 'not json' })
    const kept = { language: 'en' as const, keybindings: { 'settings.open': 'mod+.' }, uiSize: 18 }
    assert.deepEqual(await moveLegacy(kept, browser), kept)
    assert.deepEqual(browser.entries, {})
  })
})
