/* Exit IP / country lock row (`ExitPinRow.tsx`) and `PinMismatchBanner` in
   `ProfileHeader.tsx`: selecting lock mode saves via `setExitPin`, and a
   fail-closed pin mismatch offers 1-click «Accept new exit» and «Disable pin». */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ExitPin, type ProfileDetail } from '../src/shared/api.ts'
import { ExitPinRow } from '../src/features/profile/ExitPinRow.tsx'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'

const noop = () => {}

describe('exit pin UI', () => {
  it('shows mismatch banner in ProfileHeader and lets the user accept or disable pin', async () => {
    const base = await api.getProfile('client-a')
    const paused: ProfileDetail = {
      ...base,
      id: 'pin-paused',
      state: 'running',
      exitDown: 'exitPinMismatch',
      exitPin: { mode: 'ip', expected: '203.0.113.7' },
      pinMismatch: { mode: 'ip', expected: '203.0.113.7', observed: '198.51.100.9' },
    }
    const calls: { id: string; pin: ExitPin }[] = []
    const orig = api.setExitPin
    api.setExitPin = async (profileId, pin) => {
      calls.push({ id: profileId, pin })
      return { ...paused, exitPin: pin, exitDown: undefined, pinMismatch: undefined }
    }
    try {
      let latest: ProfileDetail | null = null
      renderUi(h(ProfileHeader, {
        profile: paused,
        onChange: (p: ProfileDetail) => { latest = p },
        onTerminal: noop,
        onBrowser: noop,
        onNetwork: noop,
        onDeleted: noop,
      }))
      assert.ok(screen.getByText(/Exit IP changed — network paused/))
      assert.ok(screen.getByText(/203\.0\.113\.7 → 198\.51\.100\.9/))

      await userClick(screen.getByRole('button', { name: 'Accept new exit' }))
      await waitFor(() => assert.equal(calls.length, 1))
      assert.deepEqual(calls[0], {
        id: 'pin-paused',
        pin: { mode: 'ip', expected: '198.51.100.9' },
      })
      assert.equal((latest as ProfileDetail | null)?.pinMismatch, undefined)

      await userClick(screen.getByRole('button', { name: 'Disable pin' }))
      await waitFor(() => assert.equal(calls.length, 2))
      assert.deepEqual(calls[1], { id: 'pin-paused', pin: { mode: 'off' } })
    } finally {
      api.setExitPin = orig
    }
  })

  it('renders Exit lock row with pinned badge and country mismatch banner', async () => {
    const base = await api.getProfile('client-a')
    const paused: ProfileDetail = {
      ...base,
      id: 'pin-country',
      state: 'running',
      exitDown: 'exitPinMismatch',
      exitPin: { mode: 'country', expected: 'NL' },
      pinMismatch: { mode: 'country', expected: 'NL', observed: 'RU' },
    }
    renderUi(h(ExitPinRow, {
      profile: paused,
      disabled: false,
      onChange: noop,
      onFailure: noop,
    }))
    assert.ok(screen.getByText('Exit lock'))
    assert.ok(screen.getByText('NL'))
    assert.ok(screen.getByText(/Exit country changed — network paused/))
    assert.ok(screen.getByRole('button', { name: 'Accept new exit' }))
    assert.ok(screen.getByRole('button', { name: 'Disable pin' }))
  })

  it('hides Accept new exit for unparseable/unknown observed values', async () => {
    const base = await api.getProfile('client-a')
    const unknown: ProfileDetail = {
      ...base,
      id: 'pin-unknown',
      state: 'running',
      exitDown: 'exitPinMismatch',
      exitPin: { mode: 'country', expected: 'NL' },
      pinMismatch: { mode: 'country', expected: 'NL', observed: 'unknown' },
    }
    renderUi(h(ExitPinRow, {
      profile: unknown,
      disabled: false,
      onChange: noop,
      onFailure: noop,
    }))
    assert.ok(screen.getByText(/Exit country changed — network paused/))
    assert.equal(screen.queryByRole('button', { name: 'Accept new exit' }), null)
    assert.ok(screen.getByRole('button', { name: 'Disable pin' }))
  })

  it('hides stale mismatch banner when the machine is stopped', async () => {
    const base = await api.getProfile('client-a')
    const stopped: ProfileDetail = {
      ...base,
      id: 'pin-stopped',
      state: 'stopped',
      exitDown: 'exitPinMismatch',
      exitPin: { mode: 'country', expected: 'NL' },
      pinMismatch: { mode: 'country', expected: 'NL', observed: 'RU' },
    }
    renderUi(h(ExitPinRow, {
      profile: stopped,
      disabled: false,
      onChange: noop,
      onFailure: noop,
    }))
    assert.equal(screen.queryByText(/Exit country changed — network paused/), null)
  })

  it('treats exitPinPending as quiet status without calling api.checkExit and shows unset expected status', async () => {
    const base = await api.getProfile('client-a')
    const pending: ProfileDetail = {
      ...base,
      id: 'pin-pending',
      state: 'running',
      exitDown: 'exitPinPending',
      exitPin: { mode: 'ip' },
      pinMismatch: undefined,
    }
    let checkCalls = 0
    const origCheck = api.checkExit
    api.checkExit = async () => { checkCalls += 1 }
    try {
      renderUi(h(ProfileHeader, {
        profile: pending,
        onChange: noop,
        onTerminal: noop,
        onBrowser: noop,
        onNetwork: noop,
        onDeleted: noop,
      }))
      assert.ok(screen.getByText('Verifying pinned exit'))
      assert.equal(checkCalls, 0)
    } finally {
      api.checkExit = origCheck
    }

    const stoppedUnset: ProfileDetail = {
      ...base,
      id: 'pin-unset',
      state: 'stopped',
      exitDown: undefined,
      exitPin: { mode: 'country' },
      pinMismatch: undefined,
    }
    renderUi(h(ExitPinRow, {
      profile: stoppedUnset,
      disabled: false,
      onChange: noop,
      onFailure: noop,
    }))
    assert.ok(screen.getByText('Locks on next start'))
  })
})
