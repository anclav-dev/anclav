/* Sidebar folder & profile row overflow menus, ProfileNav clickable back button
   and header actions menu, and ProfileHeader menu cleanup. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import { api } from '../src/shared/api.ts'
import { resetProfileOrgCacheForTests } from '../src/shared/profile-org.ts'
import { STORAGE_KEYS, readStored, removeStored } from '../src/shared/storage.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'

const noop = () => {}

describe('sidebar profile & folder menus', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.profileGroupBy)
    removeStored(STORAGE_KEYS.profileSortBy)
    removeStored(STORAGE_KEYS.sidebarCollapsedFolders)
    removeStored(STORAGE_KEYS.pinnedProfiles)
    resetProfileOrgCacheForTests()
  })

  it('opens sidebar row & folder overflow menus without navigating, supports pin/rename/delete', async () => {
    const selected: string[] = []
    const renamed: Array<[string, string]> = []
    const deleted: string[] = []
    const origRename = api.renameProfile
    const origDelete = api.deleteProfile
    api.renameProfile = async (id, name) => {
      renamed.push([id, name])
      return { ...(await api.getProfile(id)), name }
    }
    api.deleteProfile = async id => {
      deleted.push(id)
    }
    try {
      renderUi(h('div', null, h(ContextMenuHost), h(ProfilesSection, {
        selectedId: null,
        onSelect: id => selected.push(id),
        onNew: noop,
        onDeleted: id => deleted.push(`cb:${id}`),
      })))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Scratch, Stopped' })), { timeout: 3000 })

      // Clicking the folder overflow button opens Rename & Delete without collapsing the folder.
      const folderRow = document.querySelector<HTMLElement>('[data-folder-id]')
      assert.ok(folderRow)
      const folderToggle = within(folderRow).getByRole('button', { expanded: true })
      const folderActions = within(folderRow).getByRole('button', { name: 'Folder actions' })
      await userClick(folderActions)
      assert.ok(await screen.findByRole('menuitem', { name: 'Rename' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Delete…' }))
      assert.equal(folderToggle.getAttribute('aria-expanded'), 'true')
      await act(async () => { fireEvent.keyDown(document.body, { key: 'Escape' }) })

      // Clicking a profile row overflow button does not select the profile.
      const scratchContainer = document.querySelector<HTMLElement>('[data-profile-id="scratch"]')
      assert.ok(scratchContainer)
      const scratchActions = within(scratchContainer).getByRole('button', { name: 'Profile actions' })
      await userClick(scratchActions)
      assert.deepEqual(selected, [])

      // Pin persists to storage.
      const pinItem = await screen.findByRole('menuitem', { name: 'Pin' })
      await userClick(pinItem)
      assert.deepEqual(JSON.parse(readStored(STORAGE_KEYS.pinnedProfiles) ?? '[]'), ['scratch'])

      // Re-open menu: Pin switched to Unpin, Rename… opens dialog.
      await userClick(scratchActions)
      assert.ok(await screen.findByRole('menuitem', { name: 'Unpin' }))
      await userClick(screen.getByRole('menuitem', { name: 'Rename…' }))
      const input = await screen.findByRole('textbox')
      await act(async () => { fireEvent.change(input, { target: { value: 'Sandbox' } }) })
      await userClick(screen.getByRole('button', { name: 'Save' }))
      await waitFor(() => assert.deepEqual(renamed, [['scratch', 'Sandbox']]))

      // Stopped profile allows Delete… with confirmation.
      await userClick(scratchActions)
      await userClick(await screen.findByRole('menuitem', { name: 'Delete…' }))
      await userClick(await screen.findByRole('button', { name: 'Delete profile' }))
      await waitFor(() => assert.deepEqual(deleted, ['scratch', 'cb:scratch']))
    } finally {
      api.renameProfile = origRename
      api.deleteProfile = origDelete
    }
  })

  it('unifies all profile actions into ProfileTopBar menu', async () => {
    const profile = await api.getProfile('personal')
    let modulesOpened = 0
    const deleted: string[] = []
    const origDelete = api.deleteProfile
    api.deleteProfile = async id => { deleted.push(id) }
    try {
      const topbarView = renderUi(h(ProfileTopBar, {
        profileId: profile.id,
        profile,
        onTerminal: noop,
        onBrowser: noop,
        onModules: () => { modulesOpened += 1 },
        onDeleted: () => deleted.push(`cb:${profile.id}`),
      }))
      await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
      assert.ok(await screen.findByRole('menuitem', { name: 'Copy the ssh command' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Open in Terminal' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Rename' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Icon & color…' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Pin' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Export…' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Manage modules…' }))
      assert.ok(screen.getByRole('menuitem', { name: 'Delete…' }))
      await userClick(screen.getByRole('menuitem', { name: 'Manage modules…' }))
      assert.equal(modulesOpened, 1)

      await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
      await userClick(await screen.findByRole('menuitem', { name: 'Delete…' }))
      await userClick(await screen.findByRole('button', { name: 'Delete profile' }))
      await waitFor(() => assert.deepEqual(deleted, ['personal', 'cb:personal']))
      topbarView.unmount()
    } finally {
      api.deleteProfile = origDelete
    }
  })
})
