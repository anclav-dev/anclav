/* Adaptive ProgramPageDialog: responds cleanly to every `browserCap` state
   (`ready`, `notInstalled`, `needsRestart`, `noLayer`, `onServer`), with and
   without a localhost OAuth callback redirect, preserves restart targets across
   ending-guard confirmations when shells run, and records answered pages so
   sidebar clicks never re-pop stale prompts. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import type { BrowserCap, ProfileSummary } from '../src/shared/api.ts'
import { isPageAnswered, requestProgramPage, resetAnsweredPages } from '../src/shared/browser-pages.ts'
import { runningShells } from '../src/features/terminal/registry.ts'
import { ProgramPageDialog, type ProgramPageActions } from '../src/app/ProgramPageDialog.tsx'

const OAUTH_LOCALHOST =
  'https://claude.ai/oauth/authorize?client_id=abc&redirect_uri=http%3A%2F%2Flocalhost%3A54321%2Fcallback'
const DEVICE_URL = 'https://github.com/login/device'

function summary(cap: BrowserCap, url: string, state: ProfileSummary['state'] = 'running'): ProfileSummary {
  return {
    id: 'work',
    name: 'Work',
    state,
    exit: 'socks5',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: cap,
    browserWaiting: true,
    browserPage: url,
    browserOpened: 1,
  }
}

describe('adaptive ProgramPageDialog', () => {
  afterEach(() => {
    resetAnsweredPages()
    runningShells.clear()
  })

  it('ready: shows existing open-in-profile-browser flow', () => {
    renderUi(h(ProgramPageDialog, { profilesOverride: [summary('ready', OAUTH_LOCALHOST)] }))
    assert.ok(screen.getByText('claude.ai'))
    assert.ok(screen.getByRole('button', { name: 'Do not open' }))
    assert.ok(screen.getByRole('button', { name: "Open in the profile's browser" }))
    assert.equal(screen.queryByRole('button', { name: 'Copy link' }), null)
    assert.equal(screen.queryByRole('note'), null)
  })

  it('notInstalled with localhost callback: warns honestly and records answered on Copy link', async () => {
    const copied: string[] = []
    const actions: ProgramPageActions = {
      copyUrl: url => { copied.push(url); return Promise.resolve() },
    }
    renderUi(h(ProgramPageDialog, {
      profilesOverride: [summary('notInstalled', OAUTH_LOCALHOST)],
      actions,
    }))
    const warning = screen.getByRole('note')
    assert.match(warning.textContent ?? '', /localhost:54321/)
    assert.ok(screen.getByRole('button', { name: 'Enable browser' }))
    await userClick(screen.getByRole('button', { name: 'Copy link' }))
    await waitFor(() => assert.deepEqual(copied, [OAUTH_LOCALHOST]))
    assert.equal(isPageAnswered('work', 1), true)
    assert.equal(isPageAnswered('work', 2), false)
  })

  it('notInstalled without localhost callback: shows computer-network note instead of localhost warning', () => {
    renderUi(h(ProgramPageDialog, {
      profilesOverride: [summary('notInstalled', DEVICE_URL)],
    }))
    assert.equal(screen.queryByRole('note'), null)
    assert.ok(screen.getByText(/this computer's network/i))
    assert.ok(screen.getByRole('button', { name: 'Copy link' }))
    assert.ok(screen.getByRole('button', { name: 'Enable browser' }))
  })

  it('needsRestart: offers Copy link and Restart machine with localhost warning', () => {
    renderUi(h(ProgramPageDialog, {
      profilesOverride: [summary('needsRestart', OAUTH_LOCALHOST)],
    }))
    assert.match(screen.getByRole('note').textContent ?? '', /localhost:54321/)
    assert.ok(screen.getByRole('button', { name: 'Copy link' }))
    assert.ok(screen.getByRole('button', { name: 'Restart machine' }))
  })

  it('needsRestart -> Restart machine still restarts after ending-guard confirmation when a shell runs', async () => {
    runningShells.add('work')
    const restarted: string[] = []
    renderUi(h(ProgramPageDialog, {
      profilesOverride: [summary('needsRestart', OAUTH_LOCALHOST)],
      armMs: 0,
      actions: {
        restartMachine: id => { restarted.push(id); return Promise.resolve() },
      },
    }))
    await userClick(screen.getByRole('button', { name: 'Restart machine' }))
    const guardDialog = await screen.findByRole('alertdialog')
    assert.ok(within(guardDialog).getByText('Restart the machine?'))
    assert.deepEqual(restarted, [], 'waits for shell-ending confirmation')
    await userClick(within(guardDialog).getByRole('button', { name: 'Restart the machine' }))
    await waitFor(() => assert.deepEqual(restarted, ['work']))
  })

  it('notInstalled (running) -> Enable browser -> Restart now restarts after ending-guard confirmation when a shell runs', async () => {
    runningShells.add('work')
    const enabled: string[] = []
    const restarted: string[] = []
    renderUi(h(ProgramPageDialog, {
      profilesOverride: [summary('notInstalled', OAUTH_LOCALHOST)],
      armMs: 0,
      actions: {
        enableBrowser: id => { enabled.push(id); return Promise.resolve({ state: 'running' }) },
        restartMachine: id => { restarted.push(id); return Promise.resolve() },
      },
    }))
    await userClick(screen.getByRole('button', { name: 'Enable browser' }))
    const askRestart = await screen.findByRole('alertdialog')
    assert.deepEqual(enabled, ['work'])
    assert.ok(within(askRestart).getByText('Restart the machine now?'))
    await userClick(within(askRestart).getByRole('button', { name: 'Restart now' }))
    const guardDialog = await screen.findByRole('alertdialog')
    assert.ok(within(guardDialog).getByText('Restart the machine?'))
    assert.deepEqual(restarted, [], 'waits for shell-ending confirmation')
    await userClick(within(guardDialog).getByRole('button', { name: 'Restart the machine' }))
    await waitFor(() => assert.deepEqual(restarted, ['work']))
  })

  it('noLayer and onServer: offers Copy link with manual code / --device-auth / API key note', () => {
    for (const cap of ['noLayer', 'onServer'] as const) {
      resetAnsweredPages()
      const view = renderUi(h(ProgramPageDialog, {
        profilesOverride: [summary(cap, OAUTH_LOCALHOST)],
      }))
      assert.match(screen.getByRole('note').textContent ?? '', /--device-auth/)
      assert.ok(screen.getByText(/this computer's network/i))
      assert.ok(screen.getByRole('button', { name: 'Copy link' }))
      assert.equal(screen.queryByRole('button', { name: 'Enable browser' }), null)
      assert.equal(screen.queryByRole('button', { name: 'Restart machine' }), null)
      view.unmount()
    }
  })

  it('opens on manual requestProgramPage trigger when browserCap is not ready', async () => {
    const profile: ProfileSummary = {
      id: 'work',
      name: 'Work',
      state: 'running',
      exit: 'socks5',
      hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      projects: 0,
      browserCap: 'notInstalled',
    }
    renderUi(h(ProgramPageDialog, { profilesOverride: [profile] }))
    assert.equal(screen.queryByText('claude.ai'), null)
    await act(() => { requestProgramPage('work', OAUTH_LOCALHOST) })
    assert.ok(screen.getByText('claude.ai'))
    assert.ok(screen.getByRole('button', { name: 'Enable browser' }))
  })
})
