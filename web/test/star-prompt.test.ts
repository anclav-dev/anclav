/* One-time GitHub Star prompt (`StarPrompt.tsx` + `star-prompt-model.ts`):
   genuine non-running -> running transition counting (baseline ignored, local /
   KVM / Direct VPS, errors ignored, threshold 4 + 12-hour age gate), idempotent
   app-launch counting + max-1-prompt-per-session slot, calm-idle (20s) gating +
   activity resets + focus/dialog/onboarding/image-gate/terminal blocking, 7-day
   persistent snooze (max 2 snoozes -> permanent dismissal) via Later / × /
   guarded Escape, and permanent dismissal via Star on GitHub / Don't show again. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { StarPrompt } from '../src/app/StarPrompt.tsx'
import {
  claimSessionPrompt, ensureStarPromptFirstSeen, hasSessionPromptClaimed, isCalmMoment,
  isInteractiveFocusTarget, isStarPromptDismissed, isStarPromptEligible, isStarPromptSnoozed,
  markStarPromptDismissed, readAppLaunches, readStarPromptFirstSeen, readStarPromptStarts,
  recordAppLaunch, recordProfileTransitions, resetSessionPromptsForTest,
  shouldHandleStarPromptEscape, snoozeStarPrompt, STAR_PROMPT_IDLE_MS, STAR_PROMPT_MAX_SNOOZES,
  STAR_PROMPT_MIN_AGE_MS, STAR_PROMPT_SNOOZE_MS, STAR_PROMPT_THRESHOLD,
} from '../src/app/star-prompt-model.ts'
import { api, type ProfileState, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { STORAGE_KEYS, readStored, removeStored, writeStored, type StorageLike } from '../src/shared/storage.ts'

const T0 = 1_750_000_000_000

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
    id, name: id, state, exit: 'none', projects: 0, browserCap: 'ready', location: 'local',
    hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, ...extra,
  }
}

const saved = {
  listProfiles: api.listProfiles, onProfiles: api.onProfiles, onMachineError: api.onMachineError,
  openGithubRepo: api.openGithubRepo, hasFocus: document.hasFocus,
}

afterEach(() => {
  Object.assign(api, {
    listProfiles: saved.listProfiles, onProfiles: saved.onProfiles,
    onMachineError: saved.onMachineError, openGithubRepo: saved.openGithubRepo,
  })
  document.hasFocus = saved.hasFocus
  removeStored(STORAGE_KEYS.appLaunches)
  removeStored(STORAGE_KEYS.appLaunchRecorded)
  removeStored(STORAGE_KEYS.starPromptStarts)
  removeStored(STORAGE_KEYS.starPromptDismissed)
  removeStored(STORAGE_KEYS.starPromptFirstSeen)
  removeStored(STORAGE_KEYS.starPromptSnoozedUntil)
  removeStored(STORAGE_KEYS.starPromptSnoozeCount)
  resetSessionPromptsForTest()
  window.history.replaceState({}, '', '/')
  document.body.innerHTML = ''
})

describe('star-prompt-model transitions, eligibility, session slot, snooze, and calm-moment guards', () => {
  it('counts genuine transitions across local/KVM/Direct VPS, idempotent launches, and max-1 session slot', () => {
    const store = memoryStore()
    const baseline = [
      makeProfile('local-1', 'running', { location: 'local', runtimeMode: 'micro_vm' }),
      makeProfile('kvm-1', 'stopped', { location: 'server', runtimeMode: 'micro_vm' }),
      makeProfile('vps-1', 'stopped', { location: 'server', runtimeMode: 'direct_host' }),
    ]
    const s0 = recordProfileTransitions(null, baseline, store)
    assert.equal(s0.delta, 0)
    assert.equal(s0.starts, 0, 'already-running profiles at launch must not be counted')

    const s1 = recordProfileTransitions(s0.nextStates, [
      makeProfile('local-1', 'running'),
      makeProfile('kvm-1', 'failed'),
      makeProfile('vps-1', 'starting'),
    ], store)
    assert.equal(s1.delta, 0)
    assert.equal(s1.starts, 0)

    const s2 = recordProfileTransitions(s1.nextStates, [
      makeProfile('local-1', 'stopped'),
      makeProfile('kvm-1', 'stopped'),
      makeProfile('vps-1', 'running', { location: 'server', runtimeMode: 'direct_host' }),
    ], store)
    assert.equal(s2.delta, 1)
    assert.equal(s2.starts, 1)

    const s3 = recordProfileTransitions(s2.nextStates, [
      makeProfile('local-1', 'running', { location: 'local', runtimeMode: 'micro_vm' }),
      makeProfile('kvm-1', 'running', { location: 'server', runtimeMode: 'micro_vm' }),
      makeProfile('vps-1', 'running', { location: 'server', runtimeMode: 'direct_host' }),
    ], store)
    assert.equal(s3.delta, 2)
    assert.equal(s3.starts, 3)
    assert.equal(readStarPromptStarts(store), 3)
    assert.equal(isStarPromptDismissed(store), false)

    // Reload-safe app launch counter & max-1-prompt-per-session slot.
    let session = memoryStore()
    assert.equal(readAppLaunches(store), 0)
    assert.equal(recordAppLaunch(store, session), 1)
    assert.equal(recordAppLaunch(store, session), 1)
    session = memoryStore()
    assert.equal(recordAppLaunch(store, session), 2)
    assert.equal(hasSessionPromptClaimed(), false)
    assert.equal(claimSessionPrompt(), true)
    assert.equal(claimSessionPrompt(), false)
    resetSessionPromptsForTest()
    assert.equal(hasSessionPromptClaimed(), false)

    markStarPromptDismissed(store)
    const s4 = recordProfileTransitions(new Map([['local-1', 'stopping']]), [
      makeProfile('local-1', 'running'),
    ], store)
    assert.equal(s4.starts, 3)
    assert.equal(isStarPromptDismissed(store), true)
  })

  it('enforces 12-hour age gate, 4-start threshold, 20s idle, 7-day persistent snooze, and permanent dismissal on 2nd snooze', () => {
    assert.equal(STAR_PROMPT_THRESHOLD, 4)
    assert.equal(STAR_PROMPT_MIN_AGE_MS, 12 * 60 * 60 * 1000)
    assert.equal(STAR_PROMPT_IDLE_MS, 20_000)
    assert.equal(STAR_PROMPT_SNOOZE_MS, 7 * 24 * 60 * 60 * 1000)
    assert.equal(STAR_PROMPT_MAX_SNOOZES, 2)

    const store = memoryStore()
    assert.equal(readStarPromptFirstSeen(store), null)
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, T0, store), false, 'missing firstSeen must block')

    assert.equal(ensureStarPromptFirstSeen(T0, store), T0)
    assert.equal(ensureStarPromptFirstSeen(T0 + 60_000, store), T0, 'must not overwrite existing firstSeen')

    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, T0 + STAR_PROMPT_MIN_AGE_MS - 1, store), false)
    const afterAge = T0 + STAR_PROMPT_MIN_AGE_MS
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD - 1, afterAge, store), false)
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, afterAge, store), true)

    // 1st snooze suppresses for 7 full days.
    const firstSnooze = snoozeStarPrompt(afterAge, store)
    assert.deepEqual(firstSnooze, { dismissedForever: false })
    assert.equal(isStarPromptDismissed(store), false)
    assert.equal(isStarPromptSnoozed(afterAge + 1_000, store), true)
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, afterAge + STAR_PROMPT_SNOOZE_MS - 1, store), false)
    assert.equal(isStarPromptSnoozed(afterAge + STAR_PROMPT_SNOOZE_MS, store), false)
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, afterAge + STAR_PROMPT_SNOOZE_MS, store), true)

    // 2nd snooze permanently dismisses.
    const secondSnooze = snoozeStarPrompt(afterAge + STAR_PROMPT_SNOOZE_MS, store)
    assert.deepEqual(secondSnooze, { dismissedForever: true })
    assert.equal(isStarPromptDismissed(store), true)
    assert.equal(isStarPromptEligible(STAR_PROMPT_THRESHOLD, afterAge + STAR_PROMPT_SNOOZE_MS * 3, store), false)
  })

  it('blocks calm moment on unfocused window, open dialog, image gate, onboarding, terminal, inputs, canvas, and contentEditable', () => {
    document.hasFocus = () => false
    assert.equal(isCalmMoment(document), false)
    document.hasFocus = () => true
    assert.equal(isCalmMoment(document), true)

    for (const [attr, val] of [['role', 'dialog'], ['data-image-gate', ''], ['data-onboarding', '']] as const) {
      const el = document.createElement('div')
      el.setAttribute(attr, val)
      document.body.appendChild(el)
      assert.equal(isCalmMoment(document), false, `blocked by ${attr}`)
      el.remove()
    }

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

    const prevented = new KeyboardEvent('keydown', { key: 'Escape', cancelable: true })
    prevented.preventDefault()
    assert.equal(shouldHandleStarPromptEscape(prevented, document), false)
    assert.equal(shouldHandleStarPromptEscape(new KeyboardEvent('keydown', { key: 'Escape', isComposing: true }), document), false)

    const menu = document.createElement('div')
    menu.setAttribute('data-slot', 'menu-popup')
    document.body.appendChild(menu)
    assert.equal(shouldHandleStarPromptEscape(new KeyboardEvent('keydown', { key: 'Escape' }), document), false)
    menu.remove()
    assert.equal(shouldHandleStarPromptEscape(new KeyboardEvent('keydown', { key: 'Escape' }), document), true)
  })
})

describe('StarPrompt component lifecycle, persistent snooze, and dismissal', () => {
  it('waits for 4 starts + 12 hours + calm idle + dialog clear before showing, and opens GitHub on Star click', async () => {
    document.hasFocus = () => true
    let profiles: ProfileSummary[] = [makeProfile('p1', 'stopped')]
    let openedGithub = 0
    api.listProfiles = async () => profiles
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}
    api.openGithubRepo = async () => { openedGithub += 1 }

    // Hour 0 with 4 starts already: must NOT show before 12 full hours.
    writeStored(STORAGE_KEYS.starPromptStarts, String(STAR_PROMPT_THRESHOLD))
    const tooEarly = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => T0 }))
    await new Promise(r => setTimeout(r, 60))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must not show before 12 hours even with >= 4 starts')
    assert.equal(readStored(STORAGE_KEYS.starPromptFirstSeen), String(T0))
    tooEarly.unmount()

    // Reset starts to 0; advance clock past 12 hours and drive 4 genuine transitions.
    writeStored(STORAGE_KEYS.starPromptStarts, '0')
    const afterAge = T0 + STAR_PROMPT_MIN_AGE_MS
    renderUi(h(StarPrompt, { idleMs: 40, pollMs: 20, now: () => afterAge }))
    await act(async () => { refreshProfiles(); await Promise.resolve() })
    await new Promise(r => setTimeout(r, 60))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must not show before 4 starts even after 12+ hours')

    for (let i = 0; i < STAR_PROMPT_THRESHOLD; i += 1) {
      profiles = [makeProfile('p1', 'running')]
      await act(async () => { refreshProfiles(); await Promise.resolve() })
      if (i < STAR_PROMPT_THRESHOLD - 1) {
        profiles = [makeProfile('p1', 'stopped')]
        await act(async () => { refreshProfiles(); await Promise.resolve() })
      }
    }
    assert.equal(readStored(STORAGE_KEYS.starPromptStarts), String(STAR_PROMPT_THRESHOLD))

    // Activity resets idle timer; open dialog blocks showing until closed.
    const dlg = document.createElement('div')
    dlg.setAttribute('role', 'dialog')
    document.body.appendChild(dlg)
    window.dispatchEvent(new Event('pointerdown'))
    await new Promise(r => setTimeout(r, 60))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'blocked while dialog is open')

    dlg.remove()
    assert.ok(await screen.findByText('Enjoying anclav?'))
    assert.ok(screen.getByText('anclav is open source. A GitHub star helps other developers find it.'))

    await userClick(screen.getByRole('button', { name: 'Star on GitHub' }))
    await waitFor(() => assert.equal(openedGithub, 1))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
  })

  it('persists 7-day snooze across remounts via Later and permanently dismisses on 2nd snooze (×)', async () => {
    document.hasFocus = () => true
    api.listProfiles = async () => [makeProfile('p1', 'stopped')]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}

    const afterAge = T0 + STAR_PROMPT_MIN_AGE_MS
    writeStored(STORAGE_KEYS.starPromptFirstSeen, String(T0))
    writeStored(STORAGE_KEYS.starPromptStarts, String(STAR_PROMPT_THRESHOLD))

    const v1 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: 'Later' }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptSnoozeCount), '1')
    assert.equal(readStored(STORAGE_KEYS.starPromptSnoozedUntil), String(afterAge + STAR_PROMPT_SNOOZE_MS))
    v1.unmount()

    resetSessionPromptsForTest()
    const v1Reload = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge + 5_000 }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must stay hidden after remount / language switch')
    v1Reload.unmount()

    // After 7 days elapse, prompt reappears once; clicking × (2nd snooze) permanently dismisses.
    resetSessionPromptsForTest()
    const afterSnooze = afterAge + STAR_PROMPT_SNOOZE_MS
    const v2 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterSnooze }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: 'Close' }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptSnoozeCount), '2')
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
    v2.unmount()

    resetSessionPromptsForTest()
    const v2Later = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterSnooze + STAR_PROMPT_SNOOZE_MS * 2 }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, '2nd snooze must dismiss forever')
    v2Later.unmount()
  })

  it('persists snooze on guarded Escape and dismisses permanently via Don\'t show again', async () => {
    document.hasFocus = () => true
    api.listProfiles = async () => [makeProfile('p1', 'stopped')]
    api.onProfiles = () => () => {}
    api.onMachineError = () => () => {}

    const afterAge = T0 + STAR_PROMPT_MIN_AGE_MS
    writeStored(STORAGE_KEYS.starPromptFirstSeen, String(T0))
    writeStored(STORAGE_KEYS.starPromptStarts, String(STAR_PROMPT_THRESHOLD))

    const v1 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    const dlg = document.createElement('div')
    dlg.setAttribute('role', 'dialog')
    document.body.appendChild(dlg)
    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.ok(screen.getByText('Enjoying anclav?'), 'Escape must not snooze while a dialog is open')
    dlg.remove()

    await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptSnoozeCount), '1')
    v1.unmount()

    resetSessionPromptsForTest()
    const v1Reload = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge + 1_000 }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'Escape snooze must persist across remount')
    v1Reload.unmount()

    resetSessionPromptsForTest()
    const afterSnooze = afterAge + STAR_PROMPT_SNOOZE_MS
    const v2 = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterSnooze }))
    assert.ok(await screen.findByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: "Don't show again" }))
    assert.equal(screen.queryByText('Enjoying anclav?'), null)
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
    v2.unmount()

    resetSessionPromptsForTest()
    const v2Reload = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterSnooze + STAR_PROMPT_SNOOZE_MS }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must never reappear after Don\'t show again')
    v2Reload.unmount()
  })

  it('supports ?starPrompt=1 preview flag and stays suppressed during [data-onboarding] or claimed session slot', async () => {
    window.history.replaceState({}, '', '/?starPrompt=1')
    let opened = 0
    api.openGithubRepo = async () => { opened += 1 }

    const p = renderUi(h(StarPrompt, { idleMs: 60_000, pollMs: 10_000 }))
    assert.ok(screen.getByText('Enjoying anclav?'))
    await userClick(screen.getByRole('button', { name: 'Star on GitHub' }))
    await waitFor(() => assert.equal(opened, 1))
    assert.equal(readStored(STORAGE_KEYS.starPromptDismissed), '1')
    p.unmount()

    window.history.replaceState({}, '', '/')
    removeStored(STORAGE_KEYS.starPromptDismissed)
    resetSessionPromptsForTest()
    document.hasFocus = () => true
    const afterAge = T0 + STAR_PROMPT_MIN_AGE_MS
    writeStored(STORAGE_KEYS.starPromptFirstSeen, String(T0))
    writeStored(STORAGE_KEYS.starPromptStarts, String(STAR_PROMPT_THRESHOLD))

    // Suppressed when another prompt (e.g. TelemetryPrompt) already claimed the session slot.
    claimSessionPrompt()
    const claimedView = renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge }))
    await new Promise(r => setTimeout(r, 50))
    assert.equal(screen.queryByText('Enjoying anclav?'), null, 'must stay hidden when session slot is already claimed')
    claimedView.unmount()

    resetSessionPromptsForTest()
    const onboarding = document.createElement('div')
    onboarding.setAttribute('data-onboarding', '')
    document.body.appendChild(onboarding)
    try {
      renderUi(h(StarPrompt, { idleMs: 20, pollMs: 10, now: () => afterAge }))
      await new Promise(r => setTimeout(r, 55))
      assert.equal(screen.queryByText('Enjoying anclav?'), null, 'blocked while onboarding is mounted')
      onboarding.remove()
      assert.ok(await screen.findByText('Enjoying anclav?'))
    } finally {
      onboarding.remove()
    }
  })
})
