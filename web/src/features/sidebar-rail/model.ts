/* How the app's sidebar is drawn: the whole panel, a rail of icons, or
   hidden. Pure rules, no React.

   Settings are wide (their own section list next to the section), so on a
   window up to `RAIL_MAX_WIDTH` the shared sidebar folds to icons there by
   itself and gives the room to the section. The person can unfold it with
   a button; leaving Settings brings back the panel as it was. A sidebar the
   person collapsed stays collapsed everywhere. In a narrow window the
   sidebar is a menu at the top and never a rail. */

/** The widest window that gets the rail in Settings, px. */
export const RAIL_MAX_WIDTH = 1440
/** The narrow-window threshold of the frame grid (`narrow` in `main.css`), px. */
export const NARROW_MAX_WIDTH = 900

/** The window sizes where Settings fold the sidebar. */
export const RAIL_MEDIA = `(min-width: ${NARROW_MAX_WIDTH + 1}px) and (max-width: ${RAIL_MAX_WIDTH}px)`

export type SidebarLook = 'full' | 'rail' | 'hidden'

export function sidebarLook({ collapsed, settings, railWindow, unfolded }: {
  /** The person collapsed the sidebar (the button or the hotkey). */
  collapsed: boolean
  /** Settings are open. */
  settings: boolean
  /** The window is within `RAIL_MEDIA`. */
  railWindow: boolean
  /** The person unfolded the rail during this visit to Settings. */
  unfolded: boolean
}): SidebarLook {
  if (collapsed) return 'hidden'
  return settings && railWindow && !unfolded ? 'rail' : 'full'
}
