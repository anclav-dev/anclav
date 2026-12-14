/* Profile organization tests: pure grouping & sorting (`shared/profile-org`),
   sanitized persistence, Sidebar FolderPlus + drag-and-drop, and instant
   ProfileAppearancePopover (Icon & color + Reset). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { FolderDialog } from '../src/features/profiles/FolderDialog.tsx'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import { api } from '../src/shared/api.ts'
import type { ProfileFolder, ProfileSummary } from '../src/shared/api-types.ts'
import {
  groupProfiles,
  metricsFromOverview,
  readPinnedProfiles,
  readProfileOrgPrefs,
  resetProfileOrgCacheForTests,
  sortProfiles,
  togglePinnedProfile,
  unpinProfile,
  usePinnedProfiles,
  writePinnedProfiles,
  writeProfileGroupBy,
  writeProfileSortBy,
} from '../src/shared/profile-org.ts'
import { STORAGE_KEYS, removeStored, type StorageLike } from '../src/shared/storage.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'

const noop = () => {}

function memoryStorage(initial: Record<string, string> = {}): StorageLike {
  const data = new Map(Object.entries(initial))
  return {
    getItem: key => data.get(key) ?? null,
    setItem: (key, value) => { data.set(key, value) },
    removeItem: key => { data.delete(key) },
  }
}

function sample(id: string, over: Partial<ProfileSummary> = {}): ProfileSummary {
  return {
    id,
    name: id,
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
    projects: 0,
    browserCap: 'notInstalled',
    location: 'local',
    diskMib: 16 * 1024,
    ...over,
  }
}

describe('profile-org pure helpers', () => {
  it('sorts profiles by name, recent, status, and disk (real bytes or diskMib fallback)', () => {
    const list = [
      sample('zeta', { name: 'Zeta', state: 'stopped', diskMib: 64 * 1024, lastUsed: 300 }),
      sample('alpha', { name: 'Alpha', state: 'running', diskMib: 16 * 1024, lastUsed: 100 }),
      sample('beta', { name: 'Beta', state: 'stopped', diskMib: 32 * 1024, lastUsed: 500 }),
    ]
    assert.deepEqual(sortProfiles(list, 'name').map(p => p.id), ['alpha', 'beta', 'zeta'])
    assert.deepEqual(sortProfiles(list, 'status').map(p => p.id), ['alpha', 'beta', 'zeta'])
    assert.deepEqual(sortProfiles(list, 'recent').map(p => p.id), ['alpha', 'beta', 'zeta'])
    assert.deepEqual(sortProfiles(list, 'disk').map(p => p.id), ['zeta', 'beta', 'alpha'])

    const metrics = metricsFromOverview({
      profiles: [
        { id: 'alpha', days: [], blockedBy: [], harnesses: [], updates: 0, checked: false, leak: false, diskBytes: 9_000_000_000 },
        { id: 'beta', days: [], blockedBy: [], harnesses: [], updates: 0, checked: false, leak: false, diskBytes: 1_000_000_000 },
        { id: 'zeta', days: [], blockedBy: [], harnesses: [], updates: 0, checked: false, leak: false, diskBytes: 4_000_000_000 },
      ],
      disk: { profiles: 0, images: 0 },
    })
    assert.deepEqual(sortProfiles(list, 'disk', metrics).map(p => p.id), ['alpha', 'zeta', 'beta'])
  })

  it('groups by folders (keeping empty folders), status, location, and none', () => {
    const folders: ProfileFolder[] = [
      { id: 'f1', name: 'Work', color: 1 },
      { id: 'f2', name: 'Empty', color: 2 },
    ]
    const list = [
      sample('a', { name: 'Alpha', state: 'running', folder: 'f1', location: 'local' }),
      sample('b', { name: 'Beta', state: 'stopped', location: 'server', serverName: 'Hetzner' }),
      sample('c', { name: 'Gamma', state: 'stopped', location: 'server', serverName: 'AWS' }),
    ]

    const byFolders = groupProfiles(list, folders, 'folders', 'name')
    assert.deepEqual(byFolders.map(g => [g.kind, g.label, g.items.map(p => p.id)]), [
      ['folder', 'Work', ['a']],
      ['folder', 'Empty', []],
      ['ungrouped', 'Ungrouped', ['b', 'c']],
    ])

    const byStatus = groupProfiles(list, folders, 'status', 'name')
    assert.deepEqual(byStatus.map(g => [g.statusKind, g.items.map(p => p.id)]), [
      ['running', ['a']],
      ['stopped', ['b', 'c']],
    ])

    const byLocation = groupProfiles(list, folders, 'location', 'name')
    assert.deepEqual(byLocation.map(g => [g.locationKind, g.label, g.items.map(p => p.id)]), [
      ['local', 'This computer', ['a']],
      ['server', 'AWS', ['c']],
      ['server', 'Hetzner', ['b']],
    ])

    const flat = groupProfiles(list, folders, 'none', 'name')
    assert.deepEqual(flat.map(g => [g.kind, g.items.map(p => p.id)]), [['all', ['a', 'b', 'c']]])
  })

  it('sanitizes corrupt storage values and migrates legacy overviewSort', () => {
    const empty = memoryStorage()
    assert.deepEqual(readProfileOrgPrefs(empty), { groupBy: 'folders', sortBy: 'name' })

    const corrupt = memoryStorage({
      [STORAGE_KEYS.profileGroupBy.name]: 'invalid',
      [STORAGE_KEYS.profileSortBy.name]: 'bogus',
    })
    assert.deepEqual(readProfileOrgPrefs(corrupt), { groupBy: 'folders', sortBy: 'name' })

    const legacy = memoryStorage({ [STORAGE_KEYS.overviewSort.name]: 'activity' })
    assert.deepEqual(readProfileOrgPrefs(legacy), { groupBy: 'folders', sortBy: 'recent' })

    writeProfileGroupBy('location', empty)
    writeProfileSortBy('disk', empty)
    assert.deepEqual(readProfileOrgPrefs(empty), { groupBy: 'location', sortBy: 'disk' })
  })

  it('sanitizes pinned profile storage and floats pinned profiles to the top of each group', () => {
    const empty = memoryStorage()
    assert.deepEqual(readPinnedProfiles(empty), [])

    const corrupt = memoryStorage({ [STORAGE_KEYS.pinnedProfiles.name]: '{not-json' })
    assert.deepEqual(readPinnedProfiles(corrupt), [])

    const mixed = memoryStorage({ [STORAGE_KEYS.pinnedProfiles.name]: JSON.stringify(['b', 42, '', 'b', 'a']) })
    assert.deepEqual(readPinnedProfiles(mixed), ['b', 'a'])

    writePinnedProfiles(['z', 'a', 'z'], empty)
    assert.deepEqual(readPinnedProfiles(empty), ['z', 'a'])

    const folders: ProfileFolder[] = [{ id: 'f1', name: 'Work', color: 1 }]
    const list = [
      sample('a', { name: 'Alpha', folder: 'f1' }),
      sample('b', { name: 'Beta', folder: 'f1' }),
      sample('c', { name: 'Gamma', folder: 'f1' }),
      sample('d', { name: 'Delta' }),
      sample('e', { name: 'Epsilon' }),
    ]
    const pinned = new Set(['c', 'e'])
    const grouped = groupProfiles(list, folders, 'folders', 'name', undefined, pinned)
    assert.deepEqual(grouped.map(g => [g.kind, g.items.map(p => p.id)]), [
      ['folder', ['c', 'a', 'b']],
      ['ungrouped', ['e', 'd']],
    ])
  })

  it('keeps pin and unpin working in memory when localStorage is closed', async () => {
    const original = Object.getOwnPropertyDescriptor(window, 'localStorage')
    Object.defineProperty(window, 'localStorage', {
      configurable: true,
      get() { throw new Error('storage disabled') },
    })
    resetProfileOrgCacheForTests()
    try {
      function Probe() {
        const { pinned } = usePinnedProfiles()
        return h('output', null, [...pinned].join(','))
      }
      const view = renderUi(h(Probe))
      const value = () => view.container.querySelector('output')?.textContent ?? ''
      assert.equal(value(), '')

      await act(async () => { togglePinnedProfile('alpha') })
      assert.equal(value(), 'alpha')

      await act(async () => { togglePinnedProfile('beta') })
      assert.equal(value(), 'alpha,beta')

      await act(async () => { togglePinnedProfile('alpha') })
      assert.equal(value(), 'beta')

      await act(async () => { unpinProfile('beta') })
      assert.equal(value(), '')
    } finally {
      if (original) Object.defineProperty(window, 'localStorage', original)
      resetProfileOrgCacheForTests()
    }
  })
})

describe('profile organization UI', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.profileGroupBy)
    removeStored(STORAGE_KEYS.profileSortBy)
    removeStored(STORAGE_KEYS.sidebarCollapsedFolders)
    removeStored(STORAGE_KEYS.pinnedProfiles)
    resetProfileOrgCacheForTests()
  })

  it('shows FolderPlus & Group/Sort in Sidebar header and supports drag-and-drop into folders', async () => {
    const moved: Array<[string, string | null]> = []
    const origSetFolder = api.setProfileFolder
    api.setProfileFolder = async (profileId, folderId) => {
      moved.push([profileId, folderId])
      return origSetFolder(profileId, folderId)
    }
    try {
      renderUi(h('div', null, h(ContextMenuHost), h(ProfilesSection, { selectedId: null, onSelect: noop, onNew: noop })))
      await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Scratch, Stopped' })), { timeout: 3000 })

      assert.ok(screen.getByRole('button', { name: 'New folder' }))
      assert.ok(screen.getByRole('button', { name: 'Group & sort' }))

      const scratchRow = screen.getByRole('button', { name: 'Scratch, Stopped' })
      const workFolderContainer = document.querySelector<HTMLElement>('[data-drop-folder-id]')
      assert.ok(workFolderContainer, 'folder drop target exists')
      const targetFolderId = workFolderContainer.dataset.dropFolderId ?? ''
      assert.ok(targetFolderId.length > 0)

      const transferData = new Map<string, string>()
      const dataTransfer = {
        effectAllowed: 'move',
        dropEffect: 'move',
        get types() { return [...transferData.keys()] },
        setData: (type: string, value: string) => { transferData.set(type, value) },
        getData: (type: string) => transferData.get(type) ?? '',
      }
      await act(async () => {
        fireEvent.dragStart(scratchRow, { dataTransfer })
        fireEvent.dragOver(workFolderContainer, { dataTransfer })
        fireEvent.drop(workFolderContainer, { dataTransfer })
        fireEvent.dragEnd(scratchRow, { dataTransfer })
      })

      assert.deepEqual(moved, [['scratch', targetFolderId]])
    } finally {
      api.setProfileFolder = origSetFolder
    }
  })

  it('allows opening Icon & color from ProfileTopBar menu to change and reset icon & color', async () => {
    const calls: Array<[string, string | null, string | null]> = []
    const orig = api.setProfileAppearance
    api.setProfileAppearance = async (id, icon, color) => {
      calls.push([id, icon, color])
      return orig(id, icon, color)
    }
    try {
      const profile = await api.getProfile('personal')
      renderUi(h(ProfileTopBar, { profileId: profile.id, profile, onTerminal: noop, onBrowser: noop, onDeleted: noop }))

      await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
      await userClick(await screen.findByRole('menuitem', { name: 'Icon & color…' }))
      await userClick(await screen.findByRole('radio', { name: 'Rocket' }))
      assert.deepEqual(calls[0], ['personal', 'rocket', null])

      await userClick(screen.getByRole('radio', { name: 'Copper' }))
      assert.deepEqual(calls[1], ['personal', 'rocket', 'copper'])

      await userClick(screen.getByRole('button', { name: 'Reset' }))
      assert.deepEqual(calls[2], ['personal', null, null])
    } finally {
      api.setProfileAppearance = orig
    }
  })

  it('offers an optional profile checklist in FolderDialog and handles partial move failures cleanly', async () => {
    const profiles = [sample('a', { name: 'Alpha' }), sample('b', { name: 'Beta' })]
    const savedFolders: ProfileFolder[] = []
    let closed = false
    const origCreate = api.createFolder
    const origSetFolder = api.setProfileFolder
    api.createFolder = async (name, color) => ({ id: 'newfolder001', name, color })
    api.setProfileFolder = async (id, folderId) => {
      if (id === 'b') throw new Error('disk full')
      return { ...profiles[0], id, folder: folderId ?? undefined }
    }
    try {
      renderUi(h(FolderDialog, {
        open: true,
        folder: null,
        profiles,
        onOpenChange: open => { if (!open) closed = true },
        onSaved: saved => { savedFolders.push(saved) },
      }))
      assert.ok(screen.getByText('Add profiles'))
      const alphaRow = screen.getByRole('checkbox', { name: 'Alpha' })
      const betaRow = screen.getByRole('checkbox', { name: 'Beta' })
      assert.equal(alphaRow.getAttribute('aria-checked'), 'false')
      await userClick(alphaRow)
      await userClick(betaRow)
      assert.equal(alphaRow.getAttribute('aria-checked'), 'true')

      const nameInput = screen.getByRole('textbox')
      await act(async () => { fireEvent.change(nameInput, { target: { value: 'Clients' } }) })
      await userClick(screen.getByRole('button', { name: 'Create' }))
      await waitFor(() => assert.equal(closed, true))
      assert.equal(savedFolders.length, 1)
      assert.equal(savedFolders[0].name, 'Clients')
    } finally {
      api.createFolder = origCreate
      api.setProfileFolder = origSetFolder
    }
  })

  it('ignores external drags over sidebar folders and composes rapid icon+color clicks', async () => {
    renderUi(h('div', null, h(ContextMenuHost), h(ProfilesSection, { selectedId: null, onSelect: noop, onNew: noop })))
    await waitFor(() => assert.ok(document.querySelector('[data-drop-folder-id]')), { timeout: 3000 })
    const folderEl = document.querySelector<HTMLElement>('[data-drop-folder-id]')
    assert.ok(folderEl)
    const externalEvent = new Event('dragover', { bubbles: true, cancelable: true }) as unknown as DragEvent
    Object.defineProperty(externalEvent, 'dataTransfer', { value: { types: ['Files'], dropEffect: 'none' } })
    await act(async () => { folderEl.dispatchEvent(externalEvent) })
    assert.equal(externalEvent.defaultPrevented, false, 'external Finder drag must not be accepted')

    const calls: Array<[string, string | null, string | null]> = []
    const orig = api.setProfileAppearance
    let resolveFirst: ((v: Awaited<ReturnType<typeof orig>>) => void) | null = null
    api.setProfileAppearance = (id, icon, color) => {
      calls.push([id, icon, color])
      if (calls.length === 1) {
        return new Promise(resolve => { resolveFirst = resolve })
      }
      return orig(id, icon, color)
    }
    try {
      const profile = await api.getProfile('scratch')
      renderUi(h(ProfileTopBar, { profileId: profile.id, profile, onTerminal: noop, onBrowser: noop, onDeleted: noop }))
      await userClick(screen.getByRole('button', { name: `More for ${profile.name}` }))
      await userClick(await screen.findByRole('menuitem', { name: 'Icon & color…' }))
      await userClick(await screen.findByRole('radio', { name: 'Terminal' }))
      await userClick(screen.getByRole('radio', { name: 'Blue' }))
      assert.deepEqual(calls[0], ['scratch', 'terminal', null])
      assert.deepEqual(calls[1], ['scratch', 'terminal', 'blue'])
      resolveFirst?.({ ...profile, icon: 'terminal' })
    } finally {
      api.setProfileAppearance = orig
    }
  })
})
