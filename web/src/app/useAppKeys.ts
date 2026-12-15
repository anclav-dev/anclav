/* The app's shortcuts (`shared/lib/keybindings`, Settings → Keyboard): the
   sidebar, Settings, a new profile, the profile switcher, ⌘1…⌘9 for the
   profiles in the sidebar's order, and, on a profile's page, its workspace
   modes (`Files`, `Browser`, bottom `Terminal` drawer, split & maximize).
   ⌘W closes the focused terminal or file tab. */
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
  'panes.split', 'panel.toggle', 'panel.expand', 'terminal.show', 'files.show', 'browser.show',
])

const isBackquoteFallback = (e: KeyboardEvent) =>
  e.ctrlKey && !e.metaKey && !e.altKey && e.code === 'Backquote'

export function useAppKeys({ profile, onToggleSidebar, onSettings, onProfile, onNewProfile, onSwitcher, onLockAll }: {
  /** The profile whose page is shown. */
  profile: string | null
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
  useEffect(() => {
    const mac = isMacPlatform()
    // Before anything in the page: a terminal would take ⌘W, and noVNC's
    // canvas would swallow app navigation chords before bubble phase.
    const onFirst = (e: KeyboardEvent) => {
      if (e.isComposing) return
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
        if (profile && BROWSER_NAV_PROFILE.has(own) && PROFILE_KEYS[own]) {
          e.preventDefault()
          e.stopPropagation()
          PROFILE_KEYS[own](profile)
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
      if (e.defaultPrevented || e.isComposing) return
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
      else if (profile && PROFILE_KEYS[own]) { e.preventDefault(); PROFILE_KEYS[own](profile) }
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
  }, [bindings, profile, onToggleSidebar, onSettings, onProfile, onNewProfile, onSwitcher, triggerLockAll])
}
