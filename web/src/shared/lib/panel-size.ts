/* The widths of the window's side panels: the sidebar on the left and a
   profile's tools panel on the right (veil's `lib/panelSize.ts`).

   Each is dragged with the mouse by its inner edge (`app/PanelEdge.tsx`) and
   remembered in the browser (`localStorage`): this is the view, not work
   state. The width goes into the page as a variable on the root (`cssVar`):
   the layout reads it, and while dragging only the variable changes. */
import { STORAGE_KEYS, type StoredKey, readStored, removeStored, writeStored } from '~/shared/storage'

export type PanelSize = {
  readonly key: StoredKey
  /** The variable on the root the layout reads. */
  readonly cssVar: `--${string}`
  /** The width by default, and the limits it is dragged within. */
  readonly width: number
  readonly min: number
  readonly max: number
}

const SIDEBAR_ADAPTIVE_RATIO = 0.185
const SIDEBAR_ADAPTIVE_MAX = 256
const SIDEBAR_VIEWPORT_MAX_RATIO = 0.35

/** The sidebar (the frame grid in `app/App.tsx`). Min 232 px keeps macOS
 *  traffic lights, sidebar toggle, full «anclav» wordmark, and `+` clear at any uiSize. */
export const SIDEBAR: PanelSize = {
  key: STORAGE_KEYS.sidebarWidth, cssVar: '--app-sidebar-width', width: 236, min: 232, max: 360,
}

/** A profile's tools panel (`app/RightPanel.tsx`). */
export const TOOLS_PANEL: PanelSize = {
  key: STORAGE_KEYS.toolsPanelWidth, cssVar: '--app-tools-panel-width', width: 240, min: 200, max: 420,
}

export function clampWidth(panel: PanelSize, width: number): number {
  return Math.min(panel.max, Math.max(panel.min, Math.round(width)))
}

/** A remembered width; missing or corrupted — `null`. */
export function readWidth(panel: PanelSize, raw: string | null | undefined): number | null {
  if (raw === null || raw === undefined || raw === '') return null
  const n = Number(raw)
  return Number.isFinite(n) ? clampWidth(panel, n) : null
}

export function storedWidth(panel: PanelSize): number | null {
  return readWidth(panel, readStored(panel.key))
}

/** `null` forgets the width: the panel is back to its default. */
export function saveWidth(panel: PanelSize, width: number | null): void {
  if (width === null) removeStored(panel.key)
  else writeStored(panel.key, String(clampWidth(panel, width)))
}

/** The width right now (from the variable on the root). */
export function currentWidth(panel: PanelSize): number {
  if (typeof document === 'undefined') return panel.width
  const v = parseFloat(document.documentElement.style.getPropertyValue(panel.cssVar))
  return Number.isFinite(v) ? v : panel.width
}

/** Adaptive default sidebar width when the user has not dragged a custom width:
 *  920–1250 px → 232 px, 1280 px → 237 px, 1440 px+ → 256 px. */
export function responsiveSidebarWidth(viewportWidth: number): number {
  if (!Number.isFinite(viewportWidth) || viewportWidth <= 0) return SIDEBAR.width
  return Math.min(
    SIDEBAR_ADAPTIVE_MAX,
    clampWidth(SIDEBAR, Math.round(viewportWidth * SIDEBAR_ADAPTIVE_RATIO)),
  )
}

/** Visual sidebar width for `viewportWidth`: adapts when unset, and caps a
 *  stored custom width at 35% of narrow viewports without overwriting storage. */
export function effectiveSidebarWidth(
  viewportWidth: number,
  saved: number | null = storedWidth(SIDEBAR),
): number {
  if (saved === null) return responsiveSidebarWidth(viewportWidth)
  if (!Number.isFinite(viewportWidth) || viewportWidth <= 0) return clampWidth(SIDEBAR, saved)
  const visualCap = Math.max(SIDEBAR.min, Math.floor(viewportWidth * SIDEBAR_VIEWPORT_MAX_RATIO))
  return clampWidth(SIDEBAR, Math.min(saved, visualCap))
}

export function applyWidth(panel: PanelSize, width: number | null): void {
  if (typeof document === 'undefined') return
  const resolved = width ?? (panel === SIDEBAR && typeof window !== 'undefined'
    ? responsiveSidebarWidth(window.innerWidth)
    : panel.width)
  document.documentElement.style.setProperty(panel.cssVar, `${clampWidth(panel, resolved)}px`)
}

/** Applies the effective sidebar width for the current viewport to `:root`. */
export function syncSidebarWidth(): number {
  const viewport = typeof window !== 'undefined' ? window.innerWidth : 0
  const next = effectiveSidebarWidth(viewport)
  applyWidth(SIDEBAR, next)
  return next
}

/** Syncs `--app-sidebar-width` now and keeps it responsive on window resize. */
export function watchSidebarWidth(): () => void {
  syncSidebarWidth()
  if (typeof window === 'undefined') return () => {}
  const onResize = () => { syncSidebarWidth() }
  window.addEventListener('resize', onResize)
  return () => { window.removeEventListener('resize', onResize) }
}
