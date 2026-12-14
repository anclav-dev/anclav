/* Where the window is, kept in the address (`tabs.ts`): a section, a profile's
   page and its view. Moving pushes a history entry, so Back/Forward (including
   2-finger trackpad swipes) moves cleanly across visited views; a reload or a
   link opens the same place. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { rememberView, rememberedView, type ProfileView } from '~/features/profile'

import {
  canStepBack, canStepForward, createNavHistory, pushNavHistory, stepNavHistory, syncNavHistory,
  type NavHistory,
} from './nav-history'
import { addressFromHash, hashOfTab, profileHash, transferHash, type Address, type Tab } from './tabs'

function stateIndexOf(state: unknown): unknown {
  if (!state || typeof state !== 'object') return undefined
  return (state as { anclavNavIdx?: unknown }).anclavNavIdx
}

export function useAddress(gallery: boolean) {
  const [address, setAddress] = useState<Address>(() => addressFromHash(window.location.hash, gallery))
  const historyRef = useRef<NavHistory>(createNavHistory(window.location.hash))
  const [navFlags, setNavFlags] = useState({ canGoBack: false, canGoForward: false })

  const commitHistory = useCallback((next: NavHistory) => {
    historyRef.current = next
    const canGoBack = canStepBack(next)
    const canGoForward = canStepForward(next)
    setNavFlags(prev => (prev.canGoBack === canGoBack && prev.canGoForward === canGoForward
      ? prev
      : { canGoBack, canGoForward }))
  }, [])

  useEffect(() => {
    const onPop = (event: PopStateEvent) => {
      const hash = window.location.hash
      commitHistory(syncNavHistory(historyRef.current, hash, stateIndexOf(event.state)))
      setAddress(addressFromHash(hash, gallery))
    }
    const onHash = () => {
      const hash = window.location.hash
      commitHistory(syncNavHistory(historyRef.current, hash))
      setAddress(addressFromHash(hash, gallery))
    }
    window.addEventListener('popstate', onPop)
    window.addEventListener('hashchange', onHash)
    return () => {
      window.removeEventListener('popstate', onPop)
      window.removeEventListener('hashchange', onHash)
    }
  }, [commitHistory, gallery])

  const go = useCallback((next: Address, hash: string, opts?: { replace?: boolean }) => {
    const updated = pushNavHistory(historyRef.current, hash, opts?.replace === true)
    commitHistory(updated)
    if (hash !== window.location.hash) {
      const url = hash || window.location.pathname
      const state = { anclavNavIdx: updated.index }
      if (opts?.replace) window.history.replaceState(state, '', url)
      else window.history.pushState(state, '', url)
    }
    setAddress(next)
  }, [commitHistory])

  const step = useCallback((delta: -1 | 1): Address | null => {
    const stepped = stepNavHistory(historyRef.current, delta)
    if (stepped.hash === null) return null
    commitHistory(stepped.history)
    const url = stepped.hash || window.location.pathname
    window.history.replaceState({ anclavNavIdx: stepped.history.index }, '', url)
    const next = addressFromHash(stepped.hash, gallery)
    setAddress(next)
    window.dispatchEvent(new Event('hashchange'))
    return next
  }, [commitHistory, gallery])

  const goBack = useCallback(() => step(-1), [step])
  const goForward = useCallback(() => step(1), [step])

  const open = useCallback((next: Tab) => {
    go({ tab: next, profile: null, view: null, transfer: null, transferProfile: null }, hashOfTab(next, window.location.hash))
  }, [go])
  /** Opens a specific Settings section directly (e.g. `#settings/extension`). */
  const openSettingsSection = useCallback((section: string) => {
    go({ tab: 'settings', profile: null, view: null, transfer: null, transferProfile: null }, `#settings/${section}`)
  }, [go])
  /** A profile's page in `view`, else in the view last open there. */
  const openProfile = useCallback((id: string, view?: ProfileView) => {
    const shown = view ?? rememberedView(id)
    go({ tab: 'overview', profile: id, view: shown, transfer: null, transferProfile: null }, profileHash(id, shown))
  }, [go])
  /** Another view of the open profile, remembered for it. */
  const showView = useCallback((id: string, view: ProfileView, opts?: { replace?: boolean }) => {
    rememberView(id, view)
    go({ tab: 'overview', profile: id, view, transfer: null, transferProfile: null }, profileHash(id, view), opts)
  }, [go])
  /** Opens the dedicated Session Transfer review screen (`#transfer/<id>`). */
  const openTransfer = useCallback((id: string, profileId?: string | null) => {
    go(
      { tab: 'overview', profile: null, view: null, transfer: id, transferProfile: profileId ?? null },
      transferHash(id, profileId),
    )
  }, [go])

  return {
    address,
    /** The view of the open profile: the address's, else the one last open. */
    view: address.profile ? address.view ?? rememberedView(address.profile) : null,
    canGoBack: navFlags.canGoBack,
    canGoForward: navFlags.canGoForward,
    goBack,
    goForward,
    open,
    openSettingsSection,
    openProfile,
    showView,
    openTransfer,
  }
}
