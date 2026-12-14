/* The sidebar's look for the open page (`model.sidebarLook`): follows the
   window size and forgets a manual unfold when Settings close. */
import { useState, useSyncExternalStore } from 'react'
import { RAIL_MEDIA, sidebarLook, type SidebarLook } from '../model'

function useRailWindow(): boolean {
  return useSyncExternalStore(
    notify => {
      const query = window.matchMedia?.(RAIL_MEDIA)
      query?.addEventListener('change', notify)
      return () => query?.removeEventListener('change', notify)
    },
    () => Boolean(window.matchMedia?.(RAIL_MEDIA).matches),
    () => false,
  )
}

export function useSidebarLook(collapsed: boolean, settings: boolean): { look: SidebarLook; unfold: () => void } {
  const railWindow = useRailWindow()
  const [unfolded, setUnfolded] = useState(false)
  // Leaving Settings: the next visit folds the panel again.
  const [wasSettings, setWasSettings] = useState(settings)
  if (wasSettings !== settings) {
    setWasSettings(settings)
    if (!settings) setUnfolded(false)
  }
  return {
    look: sidebarLook({ collapsed, settings, railWindow, unfolded }),
    unfold: () => setUnfolded(true),
  }
}
