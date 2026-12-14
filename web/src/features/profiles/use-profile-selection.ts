/* Multi-select state and pure range/toggle helpers shared by the Sidebar
   profile list (`ProfilesSection`) and the Overview (`OverviewMachines`). */
import { useCallback, useEffect, useMemo, useState } from 'react'

export type ClickModifiers = {
  metaKey?: boolean
  ctrlKey?: boolean
  shiftKey?: boolean
}

export type ProfileSelectionState = {
  selected: ReadonlySet<string>
  anchor: string | null
}

export const EMPTY_SELECTION: ProfileSelectionState = {
  selected: new Set(),
  anchor: null,
}

/** Pure click transition for profile rows:
 *  - `⌘/Ctrl+Click` toggles a row without navigating.
 *  - `⇧+Click` selects a contiguous range in `orderedIds`.
 *  - Plain click while selection is already active toggles the row.
 *  - Plain click with empty selection returns `handled: false` so the caller opens the profile. */
export function applyProfileSelectionClick(
  state: ProfileSelectionState,
  id: string,
  orderedIds: readonly string[],
  modifiers: ClickModifiers = {},
): { handled: boolean; next: ProfileSelectionState } {
  const mod = Boolean(modifiers.metaKey || modifiers.ctrlKey)
  const shift = Boolean(modifiers.shiftKey)

  if (!mod && !shift && state.selected.size === 0) {
    return { handled: false, next: state }
  }

  if (shift) {
    const toIdx = orderedIds.indexOf(id)
    if (toIdx === -1) return { handled: true, next: toggleProfileInSelection(state, id) }
    const anchorId = state.anchor && orderedIds.includes(state.anchor) ? state.anchor : id
    const fromIdx = orderedIds.indexOf(anchorId)
    const [lo, hi] = fromIdx <= toIdx ? [fromIdx, toIdx] : [toIdx, fromIdx]
    const nextSelected = mod ? new Set(state.selected) : new Set<string>()
    for (let i = lo; i <= hi; i++) nextSelected.add(orderedIds[i])
    return { handled: true, next: { selected: nextSelected, anchor: anchorId } }
  }

  return { handled: true, next: toggleProfileInSelection(state, id) }
}

/** Toggles one profile id in/out of selection and updates the range anchor. */
export function toggleProfileInSelection(state: ProfileSelectionState, id: string): ProfileSelectionState {
  const nextSelected = new Set(state.selected)
  if (nextSelected.has(id)) nextSelected.delete(id)
  else nextSelected.add(id)
  return {
    selected: nextSelected,
    anchor: nextSelected.size === 0 ? null : id,
  }
}

/** Selects every visible profile in `orderedIds`. */
export function selectAllProfiles(orderedIds: readonly string[]): ProfileSelectionState {
  return {
    selected: new Set(orderedIds),
    anchor: orderedIds[0] ?? null,
  }
}

/** Filters `selected` to ids still present in `orderedIds`. */
export function pruneSelectedIds(selected: ReadonlySet<string>, orderedIds: readonly string[]): ReadonlySet<string> {
  if (selected.size === 0) return selected
  const allowed = new Set(orderedIds)
  let changed = false
  for (const id of selected) {
    if (!allowed.has(id)) {
      changed = true
      break
    }
  }
  if (!changed) return selected
  const next = new Set<string>()
  for (const id of selected) {
    if (allowed.has(id)) next.add(id)
  }
  return next
}

export type ProfileSelection = {
  selected: ReadonlySet<string>
  active: boolean
  handleRowClick: (id: string, modifiers?: ClickModifiers) => boolean
  toggle: (id: string) => void
  selectAll: () => void
  clear: () => void
}

const OPEN_OVERLAY_SELECTOR =
  '[role="dialog"]:not([hidden]):not([data-closed]):not([data-slot="toast"]), [role="alertdialog"]:not([hidden]):not([data-closed]), [role="menu"]:not([hidden]):not([data-closed])'

/** React hook managing profile multi-select with `⌘/Ctrl+Click`, `⇧+Click`, and `Escape` to clear. */
export function useProfileSelection(orderedIds: readonly string[]): ProfileSelection {
  const [raw, setRaw] = useState<ProfileSelectionState>(EMPTY_SELECTION)
  const selected = useMemo(() => pruneSelectedIds(raw.selected, orderedIds), [raw.selected, orderedIds])
  const active = selected.size > 0

  const clear = useCallback(() => {
    setRaw(EMPTY_SELECTION)
  }, [])

  const toggle = useCallback((id: string) => {
    setRaw(prev => toggleProfileInSelection({
      selected: pruneSelectedIds(prev.selected, orderedIds),
      anchor: prev.anchor,
    }, id))
  }, [orderedIds])

  const selectAll = useCallback(() => {
    setRaw(selectAllProfiles(orderedIds))
  }, [orderedIds])

  const handleRowClick = useCallback((id: string, modifiers: ClickModifiers = {}): boolean => {
    const current: ProfileSelectionState = { selected, anchor: raw.anchor }
    const result = applyProfileSelectionClick(current, id, orderedIds, modifiers)
    if (!result.handled) return false
    setRaw(result.next)
    return true
  }, [selected, raw.anchor, orderedIds])

  useEffect(() => {
    if (!active) return
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented) return
      if (e.target instanceof Element && e.target.closest(OPEN_OVERLAY_SELECTOR)) return
      if (document.querySelector(OPEN_OVERLAY_SELECTOR) !== null) return
      e.preventDefault()
      clear()
    }
    window.addEventListener('keydown', onKeyDown)
    return () => window.removeEventListener('keydown', onKeyDown)
  }, [active, clear])

  return { selected, active, handleRowClick, toggle, selectAll, clear }
}
