/* Local APFS copy-on-write disk snapshots UI (`ResourcesSection` + `SnapshotsSection`):
   lists snapshots with relative timestamp and disk footprint, creates with optional
   label while engaging `beginWork`, restores via AlertDialog confirmation, deletes
   with confirmation, disables take/restore while running, hides for remote profiles,
   and words snapshot CoreError codes cleanly. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, CoreError, type ProfileDetail, type SnapshotView } from '../src/shared/api.ts'
import { ResourcesSection } from '../src/features/profile/ResourcesSection.tsx'
import { machineWorks } from '../src/shared/machine-work.ts'

describe('disk snapshots UI', () => {
  it('lists, creates with optional label, restores via AlertDialog, and deletes snapshots', async () => {
    const base = await api.getProfile('scratch')
    const profile: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: false }

    const wasList = api.listSnapshots
    const wasCreate = api.createSnapshot
    const wasRestore = api.restoreSnapshot
    const wasDelete = api.deleteSnapshot
    const wasGetProfile = api.getProfile

    const nowSecs = Math.floor(Date.now() / 1000)
    let current: SnapshotView[] = [
      {
        id: 's-1700000000-1111aaaa',
        name: 'Clean baseline',
        createdAtSecs: nowSecs - 7200,
        encrypted: false,
        sizeBytes: 2_000_000_000,
      },
    ]

    let resolveCreate: ((s: SnapshotView) => void) | null = null
    let observedCreateBusy = false
    let observedRestoreBusy = false
    let restoredId: string | null = null
    let deletedId: string | null = null
    let receivedLabel: string | null | undefined
    let refreshedCount = 0

    api.getProfile = async id => {
      assert.equal(id, profile.id)
      return { ...profile }
    }

    api.listSnapshots = async id => {
      assert.equal(id, profile.id)
      return current.map(s => ({ ...s }))
    }
    api.createSnapshot = async (id, name) => {
      assert.equal(id, profile.id)
      receivedLabel = name
      observedCreateBusy = machineWorks(profile.id)
      return new Promise<SnapshotView>(resolve => {
        resolveCreate = resolve
      })
    }
    api.restoreSnapshot = async (id, snapshotId) => {
      assert.equal(id, profile.id)
      observedRestoreBusy = machineWorks(profile.id)
      restoredId = snapshotId
      const snap = current.find(s => s.id === snapshotId)
      assert.ok(snap)
      return { ...snap }
    }
    api.deleteSnapshot = async (id, snapshotId) => {
      assert.equal(id, profile.id)
      deletedId = snapshotId
      current = current.filter(s => s.id !== snapshotId)
    }

    try {
      renderUi(h(ResourcesSection, { profile, onChange: () => { refreshedCount += 1 } }))

      await waitFor(() => assert.ok(screen.getByText('Clean baseline')))
      assert.ok(screen.getByText(/2 h ago · 2 GB/))

      // Take a new snapshot with an optional label.
      const labelInput = screen.getByLabelText('Snapshot label') as HTMLInputElement
      await act(async () => { fireEvent.change(labelInput, { target: { value: 'Before agent work' } }) })
      await userClick(screen.getByRole('button', { name: 'Take snapshot' }))

      await waitFor(() => assert.ok(screen.getByRole('button', { name: /Taking…/ })))
      assert.equal(observedCreateBusy, true, 'must engage beginWork while taking snapshot')
      assert.equal(receivedLabel, 'Before agent work')

      const created: SnapshotView = {
        id: 's-1700000500-2222bbbb',
        name: 'Before agent work',
        createdAtSecs: nowSecs,
        encrypted: false,
        sizeBytes: 512 * 1024 * 1024,
      }
      current = [created, ...current]
      resolveCreate?.(created)

      await waitFor(() => assert.ok(screen.getByText('Before agent work')))
      assert.equal(machineWorks(profile.id), false, 'must release beginWork after create')
      assert.equal(labelInput.value, '')

      // Restore the baseline snapshot via AlertDialog confirmation.
      const restoreButtons = screen.getAllByRole('button', { name: 'Restore' })
      await userClick(restoreButtons[1])
      await waitFor(() => assert.ok(
        screen.getByText('Restore snapshot Clean baseline? Current disk changes since then will be replaced.'),
      ))
      const dialogButtons = screen.getAllByRole('button', { name: 'Restore' })
      await userClick(dialogButtons[dialogButtons.length - 1])

      await waitFor(() => assert.equal(restoredId, 's-1700000000-1111aaaa'))
      assert.equal(observedRestoreBusy, true, 'must engage beginWork while restoring')
      assert.equal(machineWorks(profile.id), false, 'must release beginWork after restore')
      await waitFor(() => assert.ok(screen.getByText('Snapshot restored')))

      // Delete the newly created snapshot via confirmation dialog.
      const deleteButtons = screen.getAllByRole('button', { name: 'Delete snapshot' })
      await userClick(deleteButtons[0])
      await waitFor(() => assert.ok(
        screen.getByText('Delete snapshot “Before agent work”? This cannot be undone.'),
      ))
      await userClick(screen.getByRole('button', { name: 'Delete' }))

      await waitFor(() => assert.equal(deletedId, 's-1700000500-2222bbbb'))
      await waitFor(() => assert.equal(screen.queryByText('Before agent work'), null))
      await waitFor(() => assert.equal(refreshedCount, 3, 'create, restore, and delete must refresh profile detail'))
    } finally {
      api.listSnapshots = wasList
      api.createSnapshot = wasCreate
      api.restoreSnapshot = wasRestore
      api.deleteSnapshot = wasDelete
      api.getProfile = wasGetProfile
    }
  })

  it('offers Stop & take snapshot and Stop & restore while running and hides Snapshots for remote profiles', async () => {
    const base = await api.getProfile('client-a')
    const runningLocal: ProfileDetail = { ...base, state: 'running', location: 'local', encrypted: false }

    const wasList = api.listSnapshots
    api.listSnapshots = async () => [{
      id: 's-1700000000-3333cccc',
      name: 'Pre-test',
      createdAtSecs: Math.floor(Date.now() / 1000) - 600,
      encrypted: false,
      sizeBytes: 1024 * 1024 * 200,
    }]

    try {
      const view = renderUi(h(ResourcesSection, { profile: runningLocal, onChange: () => {} }))
      await waitFor(() => assert.ok(screen.getByText('Pre-test')))
      assert.ok(screen.getByText('Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.'))
      assert.equal((screen.getByRole('button', { name: 'Stop & take snapshot' }) as HTMLButtonElement).disabled, false)
      assert.equal((screen.getByRole('button', { name: 'Stop & restore' }) as HTMLButtonElement).disabled, false)

      const remote: ProfileDetail = { ...base, state: 'stopped', location: 'server', encrypted: false }
      view.rerender(h(ResourcesSection, { profile: remote, onChange: () => {} }))
      assert.equal(screen.queryByText('Snapshots'), null)
    } finally {
      api.listSnapshots = wasList
    }
  })

  it('disables restore with a quiet cue on encryption mismatch while keeping delete enabled, and releases work on unmount', async () => {
    const base = await api.getProfile('scratch')
    const encryptedProfile: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: true }

    const wasList = api.listSnapshots
    const wasCreate = api.createSnapshot
    let resolveCreate: ((s: SnapshotView) => void) | null = null
    api.listSnapshots = async () => [{
      id: 's-1700000000-4444dddd',
      name: 'Pre-encryption',
      createdAtSecs: Math.floor(Date.now() / 1000) - 300,
      encrypted: false,
      sizeBytes: 1024 * 1024 * 64,
    }]
    api.createSnapshot = async () => new Promise<SnapshotView>(resolve => { resolveCreate = resolve })

    try {
      const view = renderUi(h(ResourcesSection, { profile: encryptedProfile, onChange: () => {} }))
      await waitFor(() => assert.ok(screen.getByText('Pre-encryption')))
      assert.ok(screen.getByText('Encryption setting changed since this snapshot.'))
      assert.equal((screen.getByRole('button', { name: 'Restore' }) as HTMLButtonElement).disabled, true)
      assert.equal((screen.getByRole('button', { name: 'Delete snapshot' }) as HTMLButtonElement).disabled, false)

      // Start a snapshot, switch/unmount mid-flight, then resolve: beginWork must still release cleanly.
      await userClick(screen.getByRole('button', { name: 'Take snapshot' }))
      await waitFor(() => assert.equal(machineWorks(encryptedProfile.id), true))
      view.unmount()
      resolveCreate?.({
        id: 's-1700000900-5555eeee',
        name: 'After switch',
        createdAtSecs: Math.floor(Date.now() / 1000),
        encrypted: true,
        sizeBytes: 1024,
      })
      await waitFor(() => assert.equal(machineWorks(encryptedProfile.id), false))
    } finally {
      api.listSnapshots = wasList
      api.createSnapshot = wasCreate
    }
  })

  it('words snapshot CoreError codes cleanly without technical leaks', () => {
    const failed = new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'restoreAfterBackup', id: 's-123' } })
    assert.match(failed.message, /backup s-123/)
    const invalid = new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'invalidDiskSize' } })
    assert.match(invalid.message, /disk image is empty/)
    const noDisk = new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'noDisk' } })
    assert.equal(noDisk.message, 'Start the machine once to initialize its disk before creating a snapshot.')

    const mismatch = new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'encryptionMismatch' } })
    assert.equal(mismatch.message, 'This snapshot does not match the profile’s current encryption setting.')

    const notFound = new CoreError({ kind: 'notFound', code: 'snapshotNotFound' })
    assert.equal(notFound.message, 'This snapshot is not there any more.')
  })
})

it('requires a separate confirmation before backing up and restoring a snapshot without a recorded size', async () => {
  const base = await api.getProfile('scratch')
  const profile: ProfileDetail = { ...base, state: 'stopped', location: 'local', encrypted: false }
  const old = { id: 'legacy', name: 'Before growth', createdAtSecs: 1000, encrypted: false, sizeBytes: 512 }
  const list = api.listSnapshots
  const restore = api.restoreSnapshot
  const calls: boolean[] = []
  api.listSnapshots = async () => calls.includes(true) ? [{ ...old, id: 'backup', name: 'Saved disk' }, old] : [old]
  api.restoreSnapshot = async (_id, sid, withBackup = false) => {
    assert.equal(sid, old.id)
    calls.push(withBackup)
    if (!withBackup) throw new CoreError({ kind: 'invalid', code: 'snapshot', params: { why: 'backupRequired' } })
    return old
  }
  try {
    renderUi(h(ResourcesSection, { profile, onChange: () => {} }))
    await waitFor(() => assert.ok(screen.getByText('Before growth')))
    const requestRestore = async () => {
      await userClick(screen.getByRole('button', { name: 'Restore' }))
      await waitFor(() => assert.ok(screen.getByText('Restore snapshot?')))
      await userClick(screen.getAllByRole('button', { name: 'Restore' }).at(-1)!)
      await waitFor(() => assert.ok(screen.getByText(/has no recorded disk size and may be incomplete/)))
    }
    await requestRestore()
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    assert.deepEqual(calls, [false])
    await requestRestore()
    await userClick(screen.getByRole('button', { name: 'Back up and restore' }))
    await waitFor(() => assert.ok(screen.getByText('Saved disk')))
    assert.deepEqual(calls, [false, false, true])
  } finally {
    api.listSnapshots = list
    api.restoreSnapshot = restore
  }
})
