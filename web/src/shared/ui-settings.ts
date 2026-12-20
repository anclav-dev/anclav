/* The page's own settings, kept by the core with the rest (`settings.json` in
   the data directory): the interface language and the rebound shortcuts. Read
   once before the first render, before any module words its texts. What an
   earlier version kept in this browser's storage moves to the core the first
   time, then is removed here. */
import { api, type UiSettings } from './api'
import { syncUiSizeFromCore } from './appearance'
import { initLang, isLang, lang, loadCatalog } from './i18n'
import { publishKeyOverrides } from './lib/live-keys'
import { STORAGE_KEYS, readStored, removeStored, type StorageLike } from './storage'
import { onWinEngineBecameRunnable } from './win-engine-store'

let kept: Record<string, string> = {}
let watchingUiSize = false
let watchingWinEngine = false
let reloading: Promise<void> | null = null

/** The rebound shortcuts as the core keeps them (`lib/use-keybindings` reads them). */
export function keptKeybindings(): Record<string, string> {
  return kept
}

function applyNonLanguageSettings(ui: UiSettings): void {
  kept = ui.keybindings
  publishKeyOverrides(kept)
  syncUiSizeFromCore(ui.uiSize)
  if (!watchingUiSize) {
    watchingUiSize = true
    api.onUiSize(syncUiSizeFromCore)
  }
}

async function reloadUiSettingsAfterWinEngineReady(): Promise<void> {
  if (reloading) return reloading
  reloading = (async () => {
    let ui: UiSettings
    try {
      ui = await moveLegacy(await api.uiSettings())
    } catch (e) {
      console.error('anclav: the page\'s settings were not reloaded:', e)
      return
    }
    applyNonLanguageSettings(ui)
    const saved = ui.language && isLang(ui.language) ? ui.language : null
    if (saved && saved !== lang()) {
      initLang(saved)
      await loadCatalog()
      if (typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window) {
        window.location.reload()
      }
    }
  })().finally(() => {
    reloading = null
  })
  return reloading
}

function watchWinEngine(): void {
  if (watchingWinEngine) return
  watchingWinEngine = true
  onWinEngineBecameRunnable(() => {
    void reloadUiSettingsAfterWinEngineReady()
  })
}

export async function loadUiSettings(): Promise<void> {
  watchWinEngine()
  let ui: UiSettings
  try {
    ui = await moveLegacy(await api.uiSettings())
  } catch (e) {
    // The core did not answer: follow system language and keep default shortcuts.
    console.error('anclav: the page\'s settings were not read:', e)
    initLang(null)
    return
  }
  initLang(ui.language)
  applyNonLanguageSettings(ui)
}

/** A map of strings, or nothing. */
function shortcuts(text: string | null): Record<string, string> {
  try {
    const data = text ? JSON.parse(text) as unknown : null
    if (!data || typeof data !== 'object' || Array.isArray(data)) return {}
    return Object.fromEntries(Object.entries(data).filter(([, v]) => typeof v === 'string')) as Record<string, string>
  } catch {
    // A broken record: nothing to move.
    return {}
  }
}

/** What the core lacks and this browser kept, given to the core; the browser's
 *  copy goes once the core has it. */
export async function moveLegacy(ui: UiSettings, store?: StorageLike | null): Promise<UiSettings> {
  const savedLang = readStored(STORAGE_KEYS.legacyLang, store)
  const keys = shortcuts(readStored(STORAGE_KEYS.legacyKeybindings, store))
  const next = { ...ui }
  try {
    if (!ui.language && savedLang && isLang(savedLang)) {
      await api.setLanguage(savedLang)
      next.language = savedLang
    }
    if (Object.keys(ui.keybindings).length === 0 && Object.keys(keys).length > 0) {
      await api.setKeybindings(keys)
      next.keybindings = keys
    }
  } catch (e) {
    // Kept in the browser: the next start tries again.
    console.error('anclav: the earlier settings were not moved:', e)
    return next
  }
  removeStored(STORAGE_KEYS.legacyLang, store)
  removeStored(STORAGE_KEYS.legacyKeybindings, store)
  return next
}
