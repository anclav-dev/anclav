/* The sidebar folded to icons in Settings on a window up to ~1440 px
   (veil's `features/sidebar-rail`). The public API of the feature. */
export { SidebarRail, type RailItem } from './components/SidebarRail'
export { useSidebarLook } from './hooks/useSidebarLook'
export { NARROW_MAX_WIDTH, RAIL_MAX_WIDTH, RAIL_MEDIA, sidebarLook, type SidebarLook } from './model'
