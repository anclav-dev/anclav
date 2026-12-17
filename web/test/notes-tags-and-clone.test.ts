/* Profile notes & tags editor (`NotesTagsRow`), tag filtering on Overview
   (`MachinesSection`), ⌘K tag search (`ProfileSwitcher`), and 1-click profile
   cloning (`CloneProfileDialog`). */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileSwitcher } from '../src/app/ProfileSwitcher.tsx'
import { NotesTagsRow } from '../src/features/profile/NotesTagsRow.tsx'
import { MachinesSection } from '../src/features/profiles/OverviewMachines.tsx'
import { api, type ProfileDetail, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'
import { CloneProfileDialog, cloneMenuLabel, isProfileCloneable } from '../src/shared/ui/clone-profile-dialog.tsx'

const noop = () => {}

describe('profile notes & tags UI', () => {
  it('stays compact when empty, edits tags and notes inline, and saves via api.setProfileMeta', async () => {
    const base = await api.getProfile('scratch')
    const initial: ProfileDetail = { ...base, notes: undefined, tags: undefined }
    const calls: Array<{ id: string; notes: string | null; tags: string[] }> = []
    const origSetMeta = api.setProfileMeta
    api.setProfileMeta = async (id, notes, tags) => {
      calls.push({ id, notes, tags })
      return { ...initial, notes: notes ?? undefined, tags }
    }

    function Harness() {
      const [profile, setProfile] = useState(initial)
      return h(NotesTagsRow, { profile, onChange: setProfile })
    }

    try {
      renderUi(h(Harness))
      assert.ok(screen.getByText('Notes & tags'))
      assert.ok(screen.getByText('None'))

      await userClick(screen.getByRole('button', { name: 'Add' }))

      const tagInput = screen.getByRole('textbox', { name: 'Add tag' })
      await act(async () => { fireEvent.change(tagInput, { target: { value: 'Work, Rust' } }) })
      await act(async () => { fireEvent.keyDown(tagInput, { key: 'Enter' }) })

      const notesInput = screen.getByRole('textbox', { name: 'Notes' })
      await act(async () => { fireEvent.change(notesInput, { target: { value: '  Staging environment  ' } }) })

      await userClick(screen.getByRole('button', { name: 'Save' }))

      await waitFor(() => assert.equal(calls.length, 1))
      assert.deepEqual(calls[0], {
        id: initial.id,
        notes: 'Staging environment',
        tags: ['work', 'rust'],
      })
      await waitFor(() => assert.ok(screen.getByText('Staging environment')))
      assert.ok(screen.getByText('work'))
      assert.ok(screen.getByText('rust'))
      assert.ok(screen.getByRole('button', { name: 'Edit' }))
    } finally {
      api.setProfileMeta = origSetMeta
    }
  })

  it('filters machines by tag on Overview and matches tags in ⌘K ProfileSwitcher', async () => {
    const sample: ProfileSummary[] = [
      {
        id: 'alpha', name: 'Alpha', state: 'stopped', exit: 'none',
        hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
        projects: 0, browserCap: 'notInstalled', location: 'local', tags: ['rust', 'prod'],
      },
      {
        id: 'beta', name: 'Beta', state: 'stopped', exit: 'none',
        hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
        projects: 0, browserCap: 'notInstalled', location: 'local', tags: ['docs'],
      },
    ]

    renderUi(h(MachinesSection, {
      profiles: sample, folders: [], overview: null, stats: null, addresses: {},
      now: Date.now() / 1000, sort: 'name', onSort: noop, onOpen: noop, onNew: noop,
    }))

    assert.ok(screen.getByText('Alpha'))
    assert.ok(screen.getByText('Beta'))

    await userClick(screen.getByRole('button', { name: 'rust' }))
    assert.ok(screen.getByText('Alpha'))
    assert.equal(screen.queryByText('Beta'), null)

    await userClick(screen.getByRole('button', { name: 'Clear tag filter' }))
    assert.ok(screen.getByText('Beta'))

    // ⌘K switcher searches by tag and #tag.
    const origList = api.listProfiles
    const picked: string[] = []
    api.listProfiles = async () => sample
    try {
      refreshProfiles()
      renderUi(h(ProfileSwitcher, { open: true, onOpenChange: noop, onPick: id => picked.push(id) }))
      const search = await screen.findByRole('textbox', { name: 'Profile, folder, or tag' })
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /Alpha/ })))
      await act(async () => { fireEvent.change(search, { target: { value: '#docs' } }) })
      assert.equal(screen.queryByRole('option', { name: /Alpha/ }), null)
      const betaOption = screen.getByRole('option', { name: /Beta/ })
      await userClick(betaOption)
      assert.deepEqual(picked, ['beta'])
    } finally {
      api.listProfiles = origList
      refreshProfiles()
    }
  })

  it('ignores stale save completion after switching profiles and disables chip removal while saving', async () => {
    const base = await api.getProfile('scratch')
    const alpha: ProfileDetail = { ...base, id: 'alpha', name: 'Alpha', notes: 'Alpha note', tags: ['old'] }
    const beta: ProfileDetail = { ...base, id: 'beta', name: 'Beta', notes: 'Beta note', tags: ['beta'] }
    let resolveSave: ((p: ProfileDetail) => void) | null = null
    let listCalls = 0
    const onChangeCalls: ProfileDetail[] = []
    const origSetMeta = api.setProfileMeta
    const origList = api.listProfiles
    api.setProfileMeta = (_id, notes, tags) => new Promise<ProfileDetail>(resolve => {
      resolveSave = resolve
      void notes
      void tags
    })
    api.listProfiles = async () => {
      listCalls += 1
      return []
    }

    try {
      const view = renderUi(h(NotesTagsRow, {
        profile: alpha,
        onChange: p => onChangeCalls.push(p),
      }))
      await userClick(screen.getByRole('button', { name: 'Edit' }))

      const notesInput = screen.getByRole('textbox', { name: 'Notes' })
      await act(async () => { fireEvent.change(notesInput, { target: { value: 'Updated alpha' } }) })
      await userClick(screen.getByRole('button', { name: 'Save' }))

      // While Save is in flight, chip remove button is disabled.
      const removeBtn = screen.getByRole('button', { name: 'Remove old' }) as HTMLButtonElement
      assert.equal(removeBtn.disabled, true)

      // Switch to another profile before the in-flight save resolves.
      view.rerender(h(NotesTagsRow, {
        profile: beta,
        onChange: p => onChangeCalls.push(p),
      }))
      assert.ok(screen.getByText('Beta note'))
      assert.ok(screen.getByRole('button', { name: 'Edit' }))

      const beforeList = listCalls
      await act(async () => {
        resolveSave?.({ ...alpha, notes: 'Updated alpha', tags: ['old'] })
        await Promise.resolve()
      })

      assert.equal(onChangeCalls.length, 0, 'stale save must not call onChange for previous profile')
      assert.ok(listCalls > beforeList, 'stale save must still refresh the profiles store')
      assert.ok(screen.getByText('Beta note'))
    } finally {
      api.setProfileMeta = origSetMeta
      api.listProfiles = origList
      refreshProfiles()
    }
  })
})

/** «Clone» stays off until the agents' accounts are known. */
async function enabledClone(): Promise<HTMLButtonElement> {
  const button = screen.getByRole('button', { name: 'Clone' }) as HTMLButtonElement
  await waitFor(() => assert.equal(button.disabled, false))
  return button
}

describe('1-click profile clone dialog', () => {
  it('computes cloneability and menu labels for stopped, running, and remote profiles', () => {
    assert.equal(isProfileCloneable({ state: 'stopped', location: 'local' }), true)
    assert.equal(isProfileCloneable({ state: 'running', location: 'local' }), false)
    assert.equal(isProfileCloneable({ state: 'stopped', location: 'server' }), false)
    assert.equal(cloneMenuLabel({ state: 'stopped', location: 'local' }), 'Clone…')
    assert.equal(cloneMenuLabel({ state: 'running', location: 'local' }), 'Clone (stop it first)')
    assert.equal(cloneMenuLabel({ state: 'stopped', location: 'server' }), 'Clone (local profiles only)')
  })

  it('prefills copy name, calls api.cloneProfile, shows toast, and invokes onCloned', async () => {
    const origClone = api.cloneProfile
    const calls: Array<[string, string | null | undefined]> = []
    const clonedOut: ProfileSummary[] = []
    api.cloneProfile = async (id, name) => {
      calls.push([id, name])
      return {
        id: 'work-copy', name: name ?? 'Work copy', state: 'stopped', exit: 'none',
        hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
        projects: 0, browserCap: 'notInstalled', location: 'local',
      }
    }

    try {
      renderUi(h(CloneProfileDialog, {
        open: true,
        profile: { id: 'work', name: 'Work' },
        onOpenChange: noop,
        onCloned: created => clonedOut.push(created),
      }))
      const input = (await screen.findByRole('textbox')) as HTMLInputElement
      assert.equal(input.value, 'Work copy')

      await userClick(await enabledClone())
      await waitFor(() => assert.equal(calls.length, 1))
      assert.deepEqual(calls[0], ['work', 'Work copy'])
      assert.equal(clonedOut.length, 1)
      assert.equal(clonedOut[0].id, 'work-copy')
      await waitFor(() => assert.ok(screen.getByText('Cloned to Work copy')))
    } finally {
      api.cloneProfile = origClone
    }
  })

  it('caps default copy name to 64 code points with maxLength=64 and guards unmount during submit', async () => {
    const origClone = api.cloneProfile
    const origList = api.listProfiles
    let resolveClone: ((p: ProfileSummary) => void) | null = null
    let listCalls = 0
    const clonedOut: ProfileSummary[] = []
    const openChanges: boolean[] = []
    api.cloneProfile = () => new Promise<ProfileSummary>(resolve => { resolveClone = resolve })
    api.listProfiles = async () => {
      listCalls += 1
      return []
    }

    const longName = 'a'.repeat(70)
    try {
      const view = renderUi(h(CloneProfileDialog, {
        open: true,
        profile: { id: 'long', name: longName },
        onOpenChange: next => openChanges.push(next),
        onCloned: created => clonedOut.push(created),
      }))
      const input = (await screen.findByRole('textbox')) as HTMLInputElement
      assert.equal([...input.value].length, 64)
      assert.equal(input.value, `${'a'.repeat(59)} copy`)
      assert.equal(input.maxLength, 64)

      await userClick(await enabledClone())
      const beforeList = listCalls
      view.unmount()

      await act(async () => {
        resolveClone?.({
          id: 'long-copy', name: input.value, state: 'stopped', exit: 'none',
          hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
          projects: 0, browserCap: 'notInstalled', location: 'local',
        })
        await Promise.resolve()
      })

      assert.equal(clonedOut.length, 0, 'unmounted dialog must not call onCloned')
      assert.equal(openChanges.length, 0, 'unmounted dialog must not call onOpenChange')
      assert.ok(listCalls > beforeList, 'completed clone must still refresh profiles store')
    } finally {
      api.cloneProfile = origClone
      api.listProfiles = origList
      refreshProfiles()
    }
  })
})
