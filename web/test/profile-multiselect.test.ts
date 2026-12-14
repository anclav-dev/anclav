/* Profile multi-select, flat ungrouped sidebar rows, bulk actions, and
   dynamic permission mode descriptions in HarnessCard. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { HarnessCard } from '../src/features/profile/HarnessCard.tsx'
import type { Work } from '../src/features/profile/providers-work.ts'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import {
  EMPTY_SELECTION,
  applyProfileSelectionClick,
  pruneSelectedIds,
  selectAllProfiles,
} from '../src/features/profiles/use-profile-selection.ts'
import { api, type HarnessRow, type HarnessesView } from '../src/shared/api.ts'
import { resetProfileOrgCacheForTests } from '../src/shared/profile-org.ts'
import { STORAGE_KEYS, readStored, removeStored } from '../src/shared/storage.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'

const noop = () => {}

describe('use-profile-selection pure helpers', () => {
  const order = ['a', 'b', 'c', 'd', 'e']

  it('ignores plain clicks when empty, toggles on mod+click, and range-selects on shift+click', () => {
    const plain = applyProfileSelectionClick(EMPTY_SELECTION, 'b', order)
    assert.equal(plain.handled, false)
    assert.equal(plain.next.selected.size, 0)

    const mod1 = applyProfileSelectionClick(EMPTY_SELECTION, 'b', order, { metaKey: true })
    assert.equal(mod1.handled, true)
    assert.deepEqual([...mod1.next.selected], ['b'])
    assert.equal(mod1.next.anchor, 'b')

    const range = applyProfileSelectionClick(mod1.next, 'd', order, { shiftKey: true })
    assert.equal(range.handled, true)
    assert.deepEqual([...range.next.selected], ['b', 'c', 'd'])
    assert.equal(range.next.anchor, 'b')

    // Plain click while selection is active toggles the clicked profile cleanly.
    const toggleOff = applyProfileSelectionClick(range.next, 'c', order)
    assert.equal(toggleOff.handled, true)
    assert.deepEqual([...toggleOff.next.selected], ['b', 'd'])

    // Ctrl+Click also works on non-macOS systems.
    const ctrlAdd = applyProfileSelectionClick(toggleOff.next, 'a', order, { ctrlKey: true })
    assert.deepEqual([...ctrlAdd.next.selected], ['b', 'd', 'a'])
  })

  it('selects all visible profiles and prunes deleted or hidden ids', () => {
    const all = selectAllProfiles(order)
    assert.deepEqual([...all.selected], order)
    const pruned = pruneSelectedIds(all.selected, ['a', 'c', 'e'])
    assert.deepEqual([...pruned], ['a', 'c', 'e'])
  })
})

describe('Sidebar flat ungrouped list & bulk multi-select actions', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.profileGroupBy)
    removeStored(STORAGE_KEYS.profileSortBy)
    removeStored(STORAGE_KEYS.sidebarCollapsedFolders)
    removeStored(STORAGE_KEYS.pinnedProfiles)
    resetProfileOrgCacheForTests()
  })

  it('renders ungrouped profiles flat without a fake Ungrouped folder header and supports bulk actions', async () => {
    const opened: string[] = []
    const moved: Array<[string, string | null]> = []
    const started: string[] = []
    const stopped: string[] = []
    const deleted: string[] = []
    const origMove = api.setProfileFolder
    const origStart = api.startMachine
    const origStop = api.stopMachine
    const origDelete = api.deleteProfile
    api.setProfileFolder = async (id, folderId) => {
      moved.push([id, folderId])
      return origMove(id, folderId)
    }
    api.startMachine = async id => { started.push(id) }
    api.stopMachine = async id => { stopped.push(id) }
    api.deleteProfile = async id => { deleted.push(id) }

    try {
      renderUi(h('div', null, h(ContextMenuHost), h(ProfilesSection, {
        selectedId: null,
        onSelect: id => opened.push(id),
        onNew: noop,
        onDeleted: id => deleted.push(`cb:${id}`),
      })))
      await waitFor(() => {
        assert.ok(document.querySelector('[data-folder-id]'))
        assert.ok(screen.getByRole('button', { name: 'Scratch, Stopped' }))
      }, { timeout: 3000 })
      const scratchBtn = screen.getByRole('button', { name: 'Scratch, Stopped' })
      const clientABtn = screen.getByRole('button', { name: /Client A/ })

      // No fake "Ungrouped" folder header is rendered; Scratch appears flat.
      assert.equal(screen.queryByText('Ungrouped'), null)
      assert.equal(document.querySelector('[data-drop-zone="ungrouped"]'), null)

      // Cmd+Click selects Scratch without navigating.
      await act(async () => { fireEvent.click(scratchBtn, { metaKey: true }) })
      assert.deepEqual(opened, [])
      const bar = screen.getByRole('toolbar', { name: 'Bulk profile actions' })
      assert.ok(within(bar).getByText('1 selected'))

      // Clicking another row while in bulk mode toggles it into selection.
      await act(async () => { fireEvent.click(clientABtn) })
      assert.deepEqual(opened, [])
      assert.ok(within(bar).getByText('2 selected'))

      // Bulk Pin pins both selected profiles.
      await userClick(within(bar).getByRole('button', { name: 'Pin' }))
      const pinnedIds = JSON.parse(readStored(STORAGE_KEYS.pinnedProfiles) ?? '[]') as string[]
      assert.ok(pinnedIds.includes('scratch'))
      assert.ok(pinnedIds.includes('client-a'))

      // Bulk Start starts stopped selected profiles; Bulk Stop stops running ones.
      await userClick(within(bar).getByRole('button', { name: 'Start selected' }))
      await waitFor(() => assert.deepEqual(started, ['scratch']))
      await userClick(within(bar).getByRole('button', { name: 'Stop selected' }))
      await waitFor(() => assert.deepEqual(stopped, ['client-a']))

      // Bulk Delete warns about running profile being skipped and deletes only stopped ones.
      await userClick(within(bar).getByRole('button', { name: 'Delete…' }))
      assert.ok(await screen.findByText(/1 running profile will be skipped/))
      await userClick(screen.getByRole('button', { name: 'Delete selected' }))
      await waitFor(() => assert.deepEqual(deleted, ['scratch', 'cb:scratch']))

      // Selection clears after bulk delete.
      assert.equal(screen.queryByRole('toolbar', { name: 'Bulk profile actions' }), null)

      // Re-select, open the folder menu, and confirm Escape does NOT clear selection while a menu is open.
      await act(async () => { fireEvent.click(clientABtn, { metaKey: true }) })
      const barForEsc = screen.getByRole('toolbar', { name: 'Bulk profile actions' })
      await userClick(within(barForEsc).getByRole('button', { name: 'Move to folder' }))
      const folderMenu = await screen.findByRole('menu')
      await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
      assert.ok(screen.getByRole('toolbar', { name: 'Bulk profile actions' }), 'Escape while menu is open must keep selection')

      // Closing the menu via Escape leaves selection intact; a second Escape clears selection.
      await act(async () => { fireEvent.keyDown(folderMenu, { key: 'Escape' }) })
      await waitFor(() => assert.equal(screen.queryByRole('menu'), null))
      assert.ok(screen.getByRole('toolbar', { name: 'Bulk profile actions' }), 'Escape closing menu must not also clear selection')
      await act(async () => { fireEvent.keyDown(window, { key: 'Escape' }) })
      assert.equal(screen.queryByRole('toolbar', { name: 'Bulk profile actions' }), null)

      // Bulk Move to folder moves selected profiles.
      await act(async () => { fireEvent.click(scratchBtn, { metaKey: true }) })
      const barAgain = screen.getByRole('toolbar', { name: 'Bulk profile actions' })
      await userClick(within(barAgain).getByRole('button', { name: 'Move to folder' }))
      await userClick(await screen.findByRole('menuitem', { name: 'No folder' }))
      await waitFor(() => assert.deepEqual(moved, [['scratch', null]]))
    } finally {
      api.setProfileFolder = origMove
      api.startMachine = origStart
      api.stopMachine = origStop
      api.deleteProfile = origDelete
    }
  })
})

describe('HarnessCard permission mode dynamic descriptions', () => {
  it('updates the description dynamically for ask, auto, and full-access modes', async () => {
    const baseHarness: HarnessRow = {
      id: 'opencode',
      title: 'OpenCode',
      version: '2.2.5',
      installed: '2.2.5',
      outdated: false,
      providers: ['openai'],
      signsIn: false,
      login: 'opencode auth login',
      tellsSignIn: true,
      updateFailed: null,
      permissionMode: 'ask',
    }
    const view: HarnessesView = {
      harnesses: [baseHarness],
      providers: [{ id: 'openai', title: 'OpenAI', hasKey: true }],
      endpoints: [],
      claudeCode: null,
      variables: [],
    }
    const work: Work = {
      busy: null,
      failed: () => undefined,
      key: noop,
      harness: noop,
      preset: noop,
      change: () => Promise.resolve(),
    }

    const renderMode = (mode: HarnessRow['permissionMode']) => {
      const hRow = { ...baseHarness, permissionMode: mode }
      return renderUi(h(HarnessCard, {
        row: { id: hRow.id, title: hRow.title, harness: hRow },
        view: { ...view, harnesses: [hRow] },
        work,
        profileId: 'personal',
        browserCap: 'ready',
        accounts: [],
        onAccounts: noop,
        onSignIn: noop,
      }))
    }

    const r1 = renderMode('ask')
    await userClick(screen.getByRole('button', { name: /OpenCode/ }))
    assert.ok(screen.getByText('Asks before editing files, running shell commands, or fetching URLs (default).'))
    r1.unmount()

    const r2 = renderMode('auto')
    await userClick(screen.getByRole('button', { name: /OpenCode/ }))
    assert.ok(screen.getByText('Edits files and runs project commands automatically inside this VM; still asks outside the project.'))
    r2.unmount()

    const r3 = renderMode('full-access')
    await userClick(screen.getByRole('button', { name: /OpenCode/ }))
    assert.ok(screen.getByText('Runs fully autonomously without prompts. Confined strictly to this isolated VM.'))
    r3.unmount()
  })
})
