/* In-place local disk encryption UI (`ResourcesSection` + `EncryptDiskDialog`):
   shows the right state for stopped, running, encrypted, and server profiles;
   shows used disk size in the confirmation dialog; engages `beginWork` while
   encrypting; updates profile state and shows a toast on success. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, type ProfileDetail } from '../src/shared/api.ts'
import { ResourcesSection } from '../src/features/profile/ResourcesSection.tsx'
import { machineWorks } from '../src/shared/machine-work.ts'

describe('encrypt existing profile UI', () => {
  it('opens confirmation dialog, engages machine work, encrypts a stopped local profile, and updates to Encrypted', async () => {
    const base = await api.getProfile('scratch')
    const initial: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: false }

    const wasEncrypt = api.encryptProfile
    const wasDiskUse = api.diskUse
    let resolveEncrypt: ((p: ProfileDetail) => void) | null = null
    let observedBusy = false
    const updatedList: ProfileDetail[] = []

    api.diskUse = async () => 2 * 1024 * 1024 * 1024
    api.encryptProfile = async id => {
      assert.equal(id, initial.id)
      observedBusy = machineWorks(initial.id)
      return new Promise<ProfileDetail>(resolve => {
        resolveEncrypt = resolve
      })
    }

    function Harness() {
      const [profile, setProfile] = useState(initial)
      return h(ResourcesSection, {
        profile,
        onChange: next => {
          updatedList.push(next)
          setProfile(next)
        },
      })
    }

    try {
      renderUi(h(Harness))

      assert.ok(screen.getByText('Environment encryption'))
      const trigger = screen.getByRole('button', { name: 'Encrypt environment…' }) as HTMLButtonElement
      assert.equal(trigger.disabled, false)

      await userClick(trigger)
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Encrypt environment' })))
      await waitFor(() => assert.ok(screen.getByText(/Currently using .* on disk\./)))

      const confirmBtn = screen.getByRole('button', { name: 'Encrypt environment' }) as HTMLButtonElement
      await userClick(confirmBtn)

      await waitFor(() => assert.ok(screen.getByRole('button', { name: /Encrypting…/ })))
      assert.equal(observedBusy, true, 'must engage beginWork while encrypting')
      assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, true)

      const encrypted: ProfileDetail = { ...initial, encrypted: true }
      resolveEncrypt?.(encrypted)

      await waitFor(() => assert.ok(screen.getByText('Encrypted')))
      assert.equal(updatedList.length, 1)
      assert.equal(updatedList[0].encrypted, true)
      assert.equal(machineWorks(initial.id), false, 'must release beginWork after completion')
      assert.equal(screen.queryByRole('button', { name: 'Encrypt environment…' }), null)
      await waitFor(() => assert.ok(screen.getByText('Environment encrypted')))
    } finally {
      api.encryptProfile = wasEncrypt
      api.diskUse = wasDiskUse
    }
  })

  it('offers Stop & encrypt while running and shows server note for unencrypted remote profiles', async () => {
    const base = await api.getProfile('client-a')
    const runningLocal: ProfileDetail = { ...base, state: 'running', location: 'local', encrypted: false }

    const view = renderUi(h(ResourcesSection, { profile: runningLocal, onChange: () => {} }))
    assert.ok(screen.getByText('Stops this machine cleanly and converts its disk to an AES-256 encrypted container.'))
    const trigger = screen.getByRole('button', { name: 'Stop & encrypt' }) as HTMLButtonElement
    assert.equal(trigger.disabled, false)

    const remoteUnencrypted: ProfileDetail = { ...base, state: 'stopped', location: 'server', encrypted: false }
    view.rerender(h(ResourcesSection, { profile: remoteUnencrypted, onChange: () => {} }))
    assert.ok(screen.getByText('Enable when creating a server profile.'))
    assert.equal(screen.queryByRole('button', { name: 'Encrypt environment…' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Stop & encrypt' }), null)

    const encryptedLocal: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: true }
    view.rerender(h(ResourcesSection, { profile: encryptedLocal, onChange: () => {} }))
    assert.ok(screen.getByText('Encrypted'))
    assert.ok(screen.getByText('AES-256 encrypted container on this computer; key kept in the vault.'))
  })

  it('releases work lock and re-enables dialog controls when encryption fails', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: false }

    const wasEncrypt = api.encryptProfile
    const wasDiskUse = api.diskUse
    api.diskUse = async () => null
    api.encryptProfile = async () => {
      throw new CoreError({ kind: 'failed', code: 'encryption', params: { why: 'containerFailed', detail: 'disk full' } })
    }

    try {
      renderUi(h(ResourcesSection, { profile, onChange: () => {} }))
      await userClick(screen.getByRole('button', { name: 'Encrypt environment…' }))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Encrypt environment' })))
      await userClick(screen.getByRole('button', { name: 'Encrypt environment' }))

      await waitFor(() => assert.equal((screen.getByRole('button', { name: 'Encrypt environment' }) as HTMLButtonElement).disabled, false))
      assert.equal(machineWorks(profile.id), false)
      assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, false)
    } finally {
      api.encryptProfile = wasEncrypt
      api.diskUse = wasDiskUse
    }
  })
})
