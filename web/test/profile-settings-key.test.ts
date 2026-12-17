/* ⌥⌘, (Ctrl+Alt+, off a Mac) opens the shown profile's full settings — the ⚙
   at the end of its top bar, whose hint shows the keys; the app menu's
   «Profile Settings…» and «Settings…» do the same as their keys. The keys
   clash with no other action, and reach the app from the embedded browser. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi } from './render.ts'
import { useAppKeys } from '../src/app/useAppKeys.ts'
import { api } from '../src/shared/api.ts'
import { actionFor, isMacPlatform, KEY_ACTIONS, resolveBindings } from '../src/shared/lib/keybindings.ts'

const savedMenu = api.onMenuAction
const savedShown = api.setShownProfile
afterEach(() => { api.onMenuAction = savedMenu; api.setShownProfile = savedShown })

function Harness({ events }: { events: string[] }) {
  useAppKeys({
    profile: 'p-key',
    onToggleSidebar: () => events.push('sidebar.toggle'),
    onSettings: () => events.push('settings.open'),
    onProfileSettings: id => events.push(`profile.settings:${id}`),
    onProfile: () => {},
    onNewProfile: () => {},
    onSwitcher: () => {},
  })
  return null
}

const mac = isMacPlatform()
const chord = { key: ',', code: 'Comma', altKey: true, ...(mac ? { metaKey: true } : { ctrlKey: true }), bubbles: true, cancelable: true }

describe('profile settings keys', () => {
  it('is ⌥⌘, by default and clashes with no other action', () => {
    const bindings = resolveBindings()
    assert.equal(bindings['profile.settings'], 'mod+alt+,')
    const same = KEY_ACTIONS.filter(a => a.id !== 'profile.settings' && bindings[a.id] === bindings['profile.settings'])
    assert.deepEqual(same, [])
    assert.equal(actionFor(new KeyboardEvent('keydown', chord), bindings, 'profile', mac), 'profile.settings')
    assert.equal(actionFor(new KeyboardEvent('keydown', chord), bindings, 'global', mac), '', 'not the app\'s Settings (⌘,)')
  })

  it('opens the shown profile\'s settings from the keys, also from inside the embedded browser', async () => {
    const events: string[] = []
    renderUi(h(Harness, { events }))
    await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', chord)) })
    assert.deepEqual(events, ['profile.settings:p-key'])

    const surface = document.body.appendChild(document.createElement('div'))
    surface.setAttribute('data-browser-surface', '')
    const canvas = surface.appendChild(document.createElement('canvas'))
    let reachedCanvas = false
    canvas.addEventListener('keydown', () => { reachedCanvas = true })
    await act(async () => { canvas.dispatchEvent(new KeyboardEvent('keydown', chord)) })
    surface.remove()
    assert.deepEqual(events, ['profile.settings:p-key', 'profile.settings:p-key'])
    assert.equal(reachedCanvas, false, 'the browser never gets the app\'s keys')
  })

  it('does the app menu\'s «Settings…» and «Profile Settings…», for a browser window\'s own profile too', async () => {
    const menu: { tell?: (payload: { action: string; profile?: string }) => void } = {}
    api.onMenuAction = listener => { menu.tell = listener; return () => { menu.tell = undefined } }
    const shown: (string | null)[] = []
    api.setShownProfile = async id => { shown.push(id) }
    const events: string[] = []
    renderUi(h(Harness, { events }))
    assert.deepEqual(shown, ['p-key'], 'the menu learns which profile is shown')
    await act(async () => { menu.tell?.({ action: 'profile.settings' }) })
    await act(async () => { menu.tell?.({ action: 'settings.open' }) })
    await act(async () => { menu.tell?.({ action: 'profile.settings', profile: 'p-window' }) })
    assert.deepEqual(events, ['profile.settings:p-key', 'settings.open', 'profile.settings:p-window'])
  })
})
