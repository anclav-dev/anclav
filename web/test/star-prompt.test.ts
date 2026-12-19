/* One-time GitHub Star prompt (`StarPrompt.tsx` + `star-prompt-model.ts`):
   genuine non-running -> running transition counting (baseline ignored, local /
   KVM / Direct VPS, errors ignored, threshold 3), 15s calm-idle gating +
   activity resets + focus/dialog/image-gate/terminal blocking, and permanent
   one-time dismissal via Star on GitHub, Dismiss, ×, and guarded Escape. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StarPrompt } from '../src/app/StarPrompt.tsx'
import {
  isCalmMoment, isInteractiveFocusTarget, isStarPromptDismissed, markStarPromptDismissed,
  readStarPromptStarts, recordProfileTransitions, shouldHandleStarPromptEscape,
} from '../src/app/star-prompt-model.ts'
import { api, type ProfileState, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored, removeStored, writeStored, type StorageLike } from '../src/shared/storage.ts'

function memoryStore(): StorageLike {
  const map = new Map<string, string>()
  return {
    getItem: k => map.get(k) ?? null,
    setItem: (k, v) => { map.set(k, v) },
    removeItem: k => { map.delete(k) },
  }
}

function makeProfile(id: string, state: ProfileState, extra: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id,
    name: id,
    state,
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
    projects: 0,
    browserCap: 'ready',
    location: 'local',
    ...extra,
  }
}

const saved = {
  listProfiles: api.listProfiles,
  onProfiles: api.onProfiles,
  onMachineError: api.onMachineError,
  openGithubRepo: api.openGithubRepo,
  hasFocus: document.hasFocus,
}

afterEach(() => {
  Object.assign(api, {
    listProfiles: saved.listProfiles,
    onProfiles: saved.onProfiles,
    onMachineError: saved.onMachineError,
    openGithubRepo: saved.openGithubRepo,
  })
  document.hasFocus = saved.hasFocus
  removeStored(STORAGE_KEYS.starPromptStarts)
  removeStored(STORAGE_KEYS.starPromptDismissed)
  window.history.replaceState({}, '', '/')
  document.body.innerHTML = ''
})

describe('star-prompt-model transitions and calm-moment guards', () => {
  it('ignores baseline running profiles, counts genuine transitions across local/KVM/Direct VPS, and ignores errors/refreshes', () => {
    const store = memoryStore()
    const baseline = [
      makeProfile('local-1', 'running', { location: 'local', runtimeMode: 'micro_vm' }),
      makeProfile('kvm-1', 'stopped', { location: 'server', runtimeMode: 'micro_vm' }),
      makeProfile('vps-1', 'stopped', { location: 'server', runtimeMode: 'direct_host' }),
    ]
    const s0 = recordProfileTransitions(null, baseline, store)
    assert.equal(s0.delta, 0)
    assert.equal(s0.starts, 0, 'already-running profiles at launch must not be counted')

    // Repeated running refresh & failed state do not count.
    const s1 = recordProfileTransitions(s0.nextStates, [
      makeProfile('local-1', 'running'),
      makeProfile('kvm-1', 'failed'),
      makeProfile('vps-1', 'starting'),
    ], store)
    assert.equal(s1.delta, 0)
    assert.equal(s1.starts, 0)

    // starting -> running on Direct VPS counts (+1).
    const s2 = recordProfileTransitions(s1.nextStates, [
      makeProfile('local-1', 'stopped'),
      makeProfile('kvm-1', 'stopped'),
      makeProfile('vps-1', 'running', { location: 'server', runtimeMode: 'direct_host' }),
    ], store)
    assert.equal(s2.delta, 1)
    assert.equal(s2.starts, 1)

    // stopped -> running on local and KVM counts (+2 -> total 3).
    const s3 = recordProfileTransitions(s2.nextStates, [
      makeProfile('local-1', 'running', { location: 'local', runtimeMode: 'micro_vm' }),
      makeProfile('kvm-1', 'running', { location: 'server', runtimeMode: 'micro_vm' }),
      makeProfile('vps-1', 'running', { location: 'server', runtimeMode: 'direct_host' }),
    ], store)
    assert.equal(s3.delta, 2)
    assert.equal(s3.starts, 3)
    assert.equal(readStarPromptStarts(store), 3)
    assert.equal(isStarPromptDismissed(store), false)

    // Once dismissed, further starts never clobber dismissal or bump counter.
    markStarPromptDismissed(store)
    const s4 = recordProfileTransitions(new Map([['local-1', 'stopping']]), [
      makeProfile('local-1', 'running'),
    ], store)
    assert.equal(s4.starts, 3)
    assert.equal(isStarPromptDismissed(store), true)
  })

  it('blocks calm moment on unfocused window, open dialog, image gate, terminal, inputs, canvas, and contentEditable', () => {
    document.hasFocus = () => false
    assert.equal(isCalmMoment(document), false)
    document.hasFocus = () => true
    assert.equal(isCalmMoment(document), true)

    const dlg = document.createElement('div')
    dlg.setAttribute('role', 'dialog')
    document.body.appendChild(dlg)
    assert.equal(isCalmMoment(document), false)
    dlg.remove()

    const gate = document.createElement('div')
    gate.setAttribute('data-image-gate', '')
    document.body.appendChild(gate)
    assert.equal(isCalmMoment(document), false)
    gate.remove()

    const termHost = document.createElement('div')
    termHost.setAttribute('data-terminal-host', '')
    const inner = document.createElement('div')
    inner.tabIndex = 0
    termHost.appendChild(inner)
    document.body.appendChild(termHost)
    assert.equal(isInteractiveFocusTarget(inner), true)
    termHost.remove()

    const input = document.createElement('input')
    const canvas = document.createElement('canvas')
    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    document.body.append(input, canvas, editable)
    assert.equal(isInteractiveFocusTarget(input), true)
    assert.equal(isInteractiveFocusTarget(canvas), true)
    assert.equal(isInteractiveFocusTarget(editable), true)
    assert.equal(isInteractiveFocusTarget(document.body), false)
    input.remove()
    canvas.remove()
    editable.remove()

    // Escape guards: defaultPrevented, isComposing, dialog, menu-popup.
    const prevented = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true })
    prevented.preventDefault()
    assert.equal(shouldHandleStarPromptEscape(prevented, document), false)

    const composing = new KeyboardEvent('keydown', { key: 'Escape', isComposing: true })
    assert.equal(shouldHandleStarPromptEscape(composing, document), false)

    const menu = document.createElement('div')
    menu.setAttribute('data-slot', 'menu-popup')
    document.body.appendChild(menu)
    assert.equal(shouldHandleStarPromptEscape(new KeyboardEvent('keydown', { key: 'Escape' }), document), false)
    menu.remove()
    assert.equal(shouldHandleStarPromptEscape(new KeyboardEvent('keydown', { key: 'Escape' }), document), true)
  })
})

describe('StarPrompt component lifecycle and dismissal', () => {
  it('waits for 3 starts + idle delay, resets on activity, waits through open dialog, and opens GitHub on Star click', async () => {
    document.hasFocus = () => true
    let profiles: ProfileSummary[] = [makeProfile('p1', 'stopped')]
    let openedGithub = 0
    api.listProfiles = async () => profiles
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.openGithubRepo = async () => { openedGithub += 1 }

    renderUi(h(StarPrompt, { idleMs: 40, pollMs: 20 }))
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    await new Promise(r => setTimeout(r, 60))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must not show before 3 starts')

    // Drive 3 genuine transitions: stopped -> running x3.
    for (let i = 0; i < 3; i += 1) {
      profiles = [makeProfile('p1', 'running')]
      await act(async () => { refreshProfiles(); await Promise.resolve() })
      if (i < 2) {
        profiles = [makeProfile('p1', 'stopped')]
        await act(async () => { refreshProfiles(); await Promise.resolve() })
      }
    }
    assert.equal(readStored(STORAGE_KEYS.starPromptStarts), '3')

    // Activity resets the idle timer; open dialog blocks showing until closed.
    const dlg = document.createElement('div')
    dlg.setAttribute('role', 'dialog')
    document.body.appendChild(dlg)
    window.dispatchEvent(new Event('pointerdown'))
    await new Promise(r => setTimeout(r, 70))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'blocked while dialog is open')

    dlg.remove()
    assert.ok(await screen.findByText('Enjoying anclav?'))
    assert.ok(screen.getByText('anclav is open source. A GitHub star helps other developers find it.'))

    await userClick(screen.getByRole('button', { name: 'Star on GitHub' }))
    await waitFor(() => assert.equal(openedGithub, 1))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
  })

  it('snoozes for the session via Later, ×, and Escape (reappearing on remount), and dismisses permanently via Don\'t show again', async () => {
    document.hasFocus = () => true
    api.listProfiles = async () => [makeProfile('p1', 'stopped')]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}

    // 1) Later hides for the current session only and reappears on remount.
    writeStored(STORAGE_KEYS.starPromptStarts, '3')
    const v1 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10 }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), null)
    v1.unmount()

    const v1Remount = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10 }))
    assert.ok(await screen.findByText('Enjoying anclav?'), 'must reappear on next session after Later')
    // 2) × button also snoozes for this session only.
    await userClick(screen.getByRole('button', { name: 'Close' }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), null)
    v1Remount.unmount()

    // 3) Escape ignores open dialog, then snoozes for this session only when clear.
    const v2 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10 }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    const dlg = document.createElement('div')
    dlg.setAttribute('role', 'dialog')
    document.body.appendChild(dlg)
    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.ok(screen.getByText('Enjoying anclav?'), 'Escape must not snooze while a dialog is open')
    dlg.remove()

    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), null)
    v2.unmount()

    // 4) Don't show again permanently dismisses and stays hidden on remount.
    const v3 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10 }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: "Don't show again" }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
    v3.unmount()

    const v3Remount = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10 }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must never reappear after Don\'t show again')
    v3Remount.unmount()
  })

  it('supports browser-preview ?starPrompt=1 inspection flag and still runs real openGithubRepo + dismiss', async () => {
    window.history.replaceState({}, '', '/?starPrompt=1')
    let opened = 0
    api.listProfiles = async () => []
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.openGithubRepo = async () => { opened += 1 }

    renderUi(h(StarPrompt, { idleMs: 60_000, pollMs: 10_000 }))
    assert.ok(screen.getByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: 'Star on GitHub' }))
    await waitFor(() => assert.equal(opened, 1))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
  })
})
