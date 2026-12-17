/* The active hotkeys (`lib/keybindings`): defaults and the person's
   rebindings, kept by the core (`settings.json`, read before the first render
   by `shared/ui-settings`). Changed in «Settings» — all subscribers learn at
   once (an event inside the page). */
import { useCallback, useEffect, useState } from 'react'
import {
  KEYBINDINGS_EVENT, readOverrides, resolveBindings, type Overrides,
} from './keybindings'
import { publishKeyOverrides } from './live-keys'
import { api } from '~/shared/api'
import { showError } from '~/shared/ui/error-toast'
import { keptKeybindings } from '~/shared/ui-settings'

/** The rebindings in force; unknown actions and broken ones are dropped. */
let saved: Overrides | null = null

function current(): Overrides {
  saved ??= readOverrides(JSON.stringify(keptKeybindings()))
  return saved
}

export function useKeybindings() {
  const [overrides, setOverrides] = useState<Overrides>(current)
  useEffect(() => {
    const reload = () => setOverrides(current())
    window.addEventListener(KEYBINDINGS_EVENT, reload)
    return () => window.removeEventListener(KEYBINDINGS_EVENT, reload)
  }, [])
  const save = useCallback((next: Overrides) => {
    saved = next
    publishKeyOverrides(next)
    setOverrides(next)
    window.dispatchEvent(new Event(KEYBINDINGS_EVENT))
    api.setKeybindings(next).catch((e: unknown) => showError(e))
  }, [])
  return { overrides, bindings: resolveBindings(overrides), save }
}
