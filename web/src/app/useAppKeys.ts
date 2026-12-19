/* The app's shortcuts (`shared/lib/keybindings`, Settings → Keyboard): the
   sidebar, Settings, a new profile, the profile switcher, ⌘1…⌘9 for the
   profiles in the sidebar's order, and, on a profile's page, its full settings
   (⌥⌘,) and its workspace modes (Explorer, Browser, bottom Terminal drawer,
   split & maximize). The app menu's «Settings…» and «Profile Settings…» do
   the same (`api.onMenuAction`).
   ⌘W (Ctrl+Shift+W off a Mac) closes the focused terminal or file tab. */
import { useCallback, useEffect, useRef } from 'react'

import { api } from '~/shared/api'
import { showInProfileBrowser } from '~/shared/browser-pages'
import {
  actionFor, globalActionFor, isCloseKey, isMacPlatform, profileNumberOf,
} from '~/shared/lib/keybindings'
import { useKeybindings } from '~/shared/lib/use-keybindings'
import { profileAt, profileSummary } from '~/shared/profiles-store'
import { panicLockSummary } from '~/shared/secret-store-words'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

import { closeFocused, workspaceNow, workspaces } from './workspace-mode-store'

function isRunning(profile: string): boolean {
  return profileSummary(profile)?.state === 'running'
}

function toggleBrowserAction(profile: string) {
  if (workspaceNow(profile).surface === 'browser') workspaces.showHub(profile)
  else if (isRunning(profile)) showInProfileBrowser(profile)
}

function toggleTerminalAction(profile: string) {
  if (workspaceNow(profile).terminal.open) workspaces.hideTerminal(profile)
  else if (isRunning(profile)) workspaces.toggleTerminal(profile)
}

function newTerminalAction(profile: string) {
  if (isRunning(profile)) workspaces.newTerminal(profile)
}

/** What a profile-scope shortcut does to the shown profile. */
const PROFILE_KEYS: Record<string, (profile: string) => void> = {
  'panel.toggle': workspaces.toggleFiles,
  'panel.expand': profile => {
    if (workspaceNow(profile).terminal.open) workspaces.toggleMaximizeTerminal(profile)
  },
  'panes.split': workspaces.toggleSplitTerminal,
  'terminal.show': toggleTerminalAction,
  'terminal.open': newTerminalAction,
  'files.show': workspaces.focusFiles,
  'browser.show': toggleBrowserAction,
}

/** App navigation actions intercepted in capture phase while focus is inside
 *  an embedded browser surface, so noVNC's canvas never eats them. */
const BROWSER_NAV_GLOBAL = new Set(['switcher.open', 'sidebar.toggle', 'settings.open', 'app.lockAll'])
const BROWSER_NAV_PROFILE = new Set([
  'panes.split', 'panel.toggle', 'panel.expand', 'terminal.show', 'files.show', 'browser.show', 'profile.settings',
])

const isBackquoteFallback = (e: KeyboardEvent) =>
  e.ctrlKey && !e.metaKey && !e.altKey && e.code === 'Backquote'

function hasOpenModal(): boolean {
  return document.querySelector(
    '[data-slot="dialog-popup"]:not([data-closed]):not([hidden]), [data-slot="alert-dialog-popup"]:not([data-closed]):not([hidden])',
  ) !== null
}

export function useAppKeys({
  profile, onToggleSidebar, onSettings, onProfileSettings, onProfile, onNewProfile, onSwitcher, onLockAll,
}: {
  /** The profile whose page is shown. */
  profile: string | null
  /** The shown profile's full settings (⌥⌘,, the ⚙ of its top bar). */
  onProfileSettings?: (profile: string) => void
  onToggleSidebar: () => void
  onSettings: () => void
  onProfile: (id: string) => void
  onNewProfile: () => void
  onSwitcher: () => void
  onLockAll?: () => void
}) {
  const { bindings } = useKeybindings()
  const lockingAllRef = useRef(false)
  const triggerLockAll = useCallback(() => {
    if (onLockAll) { onLockAll(); return }
    if (lockingAllRef.current) return
    lockingAllRef.current = true
    api.panicLockAll()
      .then(res => {
        showToast(panicLockSummary(res), res.errors.length > 0 ? 'error' : 'success')
      }, showError)
      .finally(() => { lockingAllRef.current = false })
  }, [onLockAll])
  useEffect(() => api.onClosePane(() => closeFocused(profile)), [profile])
  const profileKeys = useCallback((own: string) => (
    own === 'profile.settings' ? onProfileSettings : PROFILE_KEYS[own]
  ), [onProfileSettings])
  useEffect(() => api.onMenuAction(({ action, profile: from }) => {
    if (action === 'settings.open') onSettings()
    // From a profile's browser window: that window's profile; else the shown one.
    else if (action === 'profile.settings' && (from ?? profile)) onProfileSettings?.(from ?? profile ?? '')
  }), [onSettings, onProfileSettings, profile])
  // The app menu's «Profile Settings…» is for the shown profile, and off without one.
  useEffect(() => { void api.setShownProfile(profile).catch(() => {}) }, [profile])
  useEffect(() => {
    const mac = isMacPlatform()
    // Before anything in the page: a terminal would take the close chord, and
    // noVNC's canvas would swallow app navigation chords before bubble phase.
    // On a Mac ⌘W comes through the menu (`onClosePane`); elsewhere it is
    // Ctrl+Shift+W, so Ctrl+W stays the shell's.
    const onFirst = (e: KeyboardEvent) => {
      if (e.isComposing || hasOpenModal()) return
      if (e.target instanceof Element && e.target.closest('[data-browser-surface]')) {
        const action = globalActionFor(e, bindings, mac)
        if (BROWSER_NAV_GLOBAL.has(action)) {
          e.preventDefault()
          e.stopPropagation()
          if (action === 'sidebar.toggle') onToggleSidebar()
          else if (action === 'settings.open') onSettings()
          else if (action === 'switcher.open') onSwitcher()
          else if (action === 'app.lockAll') triggerLockAll()
          return
        }
        const own = profile ? actionFor(e, bindings, 'profile', mac) : ''
        const run = profileKeys(own)
        if (profile && BROWSER_NAV_PROFILE.has(own) && run) {
          e.preventDefault()
          e.stopPropagation()
          run(profile)
          return
        }
        if (profile && !action && !own && isBackquoteFallback(e)) {
          e.preventDefault()
          e.stopPropagation()
          toggleTerminalAction(profile)
          return
        }
        return
      }
      if (mac || !isCloseKey(e, mac)) return
      e.preventDefault()
      e.stopPropagation()
      closeFocused(profile)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || e.isComposing || hasOpenModal()) return
      const action = globalActionFor(e, bindings, mac)
      const own = profile ? actionFor(e, bindings, 'profile', mac) : ''
      const nth = profileNumberOf(e, mac)
      const listed = nth ? profileAt(nth) : undefined
      if (listed) { e.preventDefault(); onProfile(listed) }
      else if (action === 'sidebar.toggle') { e.preventDefault(); onToggleSidebar() }
      else if (action === 'settings.open') { e.preventDefault(); onSettings() }
      else if (action === 'profile.new') { e.preventDefault(); onNewProfile() }
      else if (action === 'switcher.open') { e.preventDefault(); onSwitcher() }
      else if (action === 'app.lockAll') { e.preventDefault(); triggerLockAll() }
      else if (profile && profileKeys(own)) { e.preventDefault(); profileKeys(own)?.(profile) }
      else if (profile && !action && !own && isBackquoteFallback(e)) {
        e.preventDefault()
        toggleTerminalAction(profile)
      }
    }
    window.addEventListener('keydown', onFirst, true)
    window.addEventListener('keydown', onKey)
    return () => {
      window.removeEventListener('keydown', onFirst, true)
      window.removeEventListener('keydown', onKey)
    }
  }, [bindings, profile, onToggleSidebar, onSettings, onProfile, onNewProfile, onSwitcher, triggerLockAll, profileKeys])
}
