/* The profile's header, rendered over the sample core (`api-preview`, whose
   machines start and stop): Start answers at once, the state follows the core
   to «Running», the terminal and the ssh command open up, and Stop goes back.
   The start-or-stop shortcut leaves typed text alone and asks before it ends a
   shell or an install; so does a restart. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api } from '../src/shared/api.ts'
import { actionFor, isCloseKey, isMacPlatform, profileNumberOf, resolveBindings } from '../src/shared/lib/keybindings.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'
import { beginWork } from '../src/features/profile/machine-work.ts'
import { runningShells } from '../src/features/terminal/registry.ts'

const noop = () => {}
/** The sample machines take 1.5 s to start or stop. */
const SETTLE = { timeout: 4000 }

describe('profile header', () => {
  it('starts a stopped machine, follows it to running, then stops it', async () => {
    const profile = await api.getProfile('personal')
    assert.equal(profile.state, 'stopped')
    renderUi(h(ProfileTopBar, { profileId: profile.id, profile, onTerminal: noop, onDeleted: noop }))
    const terminal = screen.getByRole('button', { name: /Terminal/ })
    assert.equal((terminal as HTMLButtonElement).disabled, true, 'terminal is disabled while the machine is off')

    await userClick(screen.getByRole('button', { name: 'Start' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: /Starting$/ })))
    assert.equal((screen.getByRole('button', { name: /Starting$/ }) as HTMLButtonElement).disabled, true, 'busy')

    await waitFor(() => assert.ok(screen.getByRole('button', { name: /\(Running\): the profile's home page/ })), SETTLE)
    assert.equal((terminal as HTMLButtonElement).disabled, false, 'terminal enables once running')

    await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
    assert.equal((await screen.findByRole('menuitem', { name: 'Copy the ssh command' })).getAttribute('aria-disabled'), null)
    await userClick(screen.getByRole('menuitem', { name: 'Stop' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: /Stopping$/ })))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Start' })), SETTLE)
  })

  it('stops by its shortcut only outside text, and asks while a shell or an install runs', async () => {
    const profile = await api.getProfile('client-a')
    assert.equal(profile.state, 'running')
    renderUi(h(ProfileTopBar, { profileId: profile.id, profile, onTerminal: noop, onDeleted: noop }))
    const mac = isMacPlatform()
    const press = (target: EventTarget) => act(() => {
      target.dispatchEvent(new KeyboardEvent('keydown', {
        code: 'KeyS', key: 'S', shiftKey: true, metaKey: mac, ctrlKey: !mac, bubbles: true,
      }))
    })
    const field = document.body.appendChild(document.createElement('input'))
    press(field)
    assert.ok(screen.getByRole('button', { name: /\(Running\): the profile's home page/ }), 'typing in a field never stops it')

    runningShells.add('client-a')
    press(document.body)
    await waitFor(() => assert.ok(screen.getByText('The shell in the terminal ends with it.')))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.ok(screen.getByRole('button', { name: /\(Running\): the profile's home page/ }), 'kept running')
    runningShells.delete('client-a')

    const done = beginWork('client-a')
    await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
    await userClick(await screen.findByRole('menuitem', { name: 'Stop' }))
    await waitFor(() => assert.ok(screen.getByText('The install that runs ends with it.')))
    await userClick(screen.getByRole('button', { name: 'Stop the machine' }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: /Stopping$/ })))
    done()
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Start' })), SETTLE)
  })

  it('asks before a restart ends a shell', async () => {
    const profile = { ...await api.getProfile('client-a'), outdated: true }
    renderUi(h(ProfileHeader, { profile, onTerminal: noop }))
    runningShells.add('client-a')
    await userClick(screen.getByRole('button', { name: 'Restart now' }))
    await waitFor(() => assert.ok(screen.getByText('Restart the machine?')))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    runningShells.delete('client-a')
    await waitFor(() => assert.equal(screen.queryByText('Restart the machine?'), null))
  })

  it('lets only the moves around the app act while the person types', () => {
    const bindings = resolveBindings()
    const field = document.createElement('input')
    const terminal = document.createElement('textarea')
    const editable = document.createElement('div')
    editable.contentEditable = 'true'
    const key = (code: string, target: EventTarget, shiftKey = false) => ({
      key: code.slice(-1).toLowerCase(), code, metaKey: true, ctrlKey: false, altKey: false, shiftKey, target,
    })
    for (const target of [field, terminal, editable]) {
      assert.equal(actionFor(key('KeyS', target, true), bindings, 'profile'), '', 'no start or stop')
      assert.equal(actionFor(key('KeyT', target), bindings, 'profile'), 'terminal.open', 'a new terminal beside')
      assert.equal(actionFor(key('KeyJ', target), bindings, 'profile'), 'terminal.show')
      assert.equal(actionFor(key('KeyF', target, true), bindings, 'profile'), 'files.show')
      assert.equal(actionFor(key('KeyK', target), bindings, 'global'), 'switcher.open')
      assert.equal(actionFor(key('KeyN', target), bindings, 'global'), '', 'no new profile')
      assert.equal(actionFor(key('Comma', target), bindings, 'global'), 'settings.open')
      assert.equal(profileNumberOf(key('Digit1', target)), 1)
      assert.ok(isCloseKey(key('KeyW', target)))
      assert.ok(!isCloseKey(key('KeyW', target, true)), '⇧⌘W closes the window')
      const ctrl = (shiftKey: boolean) => ({ ...key('KeyW', target, shiftKey), metaKey: false, ctrlKey: true })
      assert.ok(!isCloseKey(ctrl(false), false), 'off a Mac Ctrl+W stays the shell\'s')
      assert.ok(isCloseKey(ctrl(true), false), 'off a Mac Ctrl+Shift+W closes the tab')
    }
    const page = document.createElement('div')
    assert.equal(actionFor(key('KeyN', page), bindings, 'global'), 'profile.new')
    assert.equal(actionFor(key('KeyS', page, true), bindings, 'profile'), 'machine.toggle')
  })

  it('an exit said down has the machine check it again as the line shows', async () => {
    // A profile the shared list does not hold: its state is the one given.
    const profile = { ...(await api.getProfile('client-a')), id: 'exit-check', state: 'running' as const, exitDown: 'proxyUnreachable' }
    const asked: string[] = []
    const was = api.checkExit
    api.checkExit = async id => { asked.push(id) }
    try {
      renderUi(h(ProfileHeader, { profile, onTerminal: noop, onNetwork: noop }))
      await waitFor(() => assert.ok(screen.getByText(/The exit does not connect/)))
      assert.deepEqual(asked, ['exit-check'])
    } finally {
      api.checkExit = was
    }
  })

  it('shows the Encrypted badge in the header metadata line for both local and server encrypted profiles', async () => {
    const base = await api.getProfile('personal')
    const unencrypted = { ...base, encrypted: false }
    const view = renderUi(h(ProfileHeader, { profile: unencrypted, onTerminal: noop }))
    assert.equal(screen.queryByText('Encrypted'), null)
    view.unmount()

    const localEncrypted = { ...base, location: 'local' as const, encrypted: true }
    const localView = renderUi(h(ProfileHeader, { profile: localEncrypted, onTerminal: noop }))
    assert.ok(screen.getByText('Encrypted'))
    localView.unmount()

    const serverEncrypted = { ...base, location: 'server' as const, encrypted: true }
    renderUi(h(ProfileHeader, { profile: serverEncrypted, onTerminal: noop }))
    assert.ok(screen.getByText('Encrypted'))
  })
})
