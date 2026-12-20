/* In-app host directory picker and AddProjectDialog: quick roots, drill-down,
   up navigation, live filter, git repo badge, keyboard navigation, and
   selecting & submitting a project cleanly via `chooseHostDir` -> `addProject`. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { api, type HostDirListing, type ProjectView } from '../src/shared/api.ts'
import { AddProjectDialog } from '../src/features/profile/AddProjectDialog.tsx'
import { ProjectsSection } from '../src/features/profile/ProjectsSection.tsx'
import {
  buildBreadcrumbs, extractFilterQuery, filterEntries, isNavigablePathInput, shortenHomePath, suggestProjectName,
} from '../src/features/profile/directory-picker-model.ts'

const HOME = '/Users/dev'
const QUICK_ROOTS = [
  { label: '~', path: HOME },
  { label: '~/Code', path: `${HOME}/Code` },
  { label: '~/Projects', path: `${HOME}/Projects` },
  { label: '~/Desktop', path: `${HOME}/Desktop` },
]

const TREE: Record<string, HostDirListing> = {
  [HOME]: {
    current: HOME,
    displayCurrent: '~',
    parent: '/Users',
    home: HOME,
    quickRoots: QUICK_ROOTS,
    entries: [
      { name: 'Code', path: `${HOME}/Code`, isGitRepo: false },
      { name: 'Desktop', path: `${HOME}/Desktop`, isGitRepo: false },
      { name: 'Projects', path: `${HOME}/Projects`, isGitRepo: false },
      { name: '.dotfiles', path: `${HOME}/.dotfiles`, isGitRepo: true },
    ],
    truncated: false,
  },
  [`${HOME}/Code`]: {
    current: `${HOME}/Code`,
    displayCurrent: '~/Code',
    parent: HOME,
    home: HOME,
    quickRoots: QUICK_ROOTS,
    entries: [
      { name: 'enclave', path: `${HOME}/Code/enclave`, isGitRepo: true },
      { name: 'Rust', path: `${HOME}/Code/Rust`, isGitRepo: false },
      { name: '.hidden-lab', path: `${HOME}/Code/.hidden-lab`, isGitRepo: false },
    ],
    truncated: false,
  },
  [`${HOME}/Code/enclave`]: {
    current: `${HOME}/Code/enclave`,
    displayCurrent: '~/Code/enclave',
    parent: `${HOME}/Code`,
    home: HOME,
    quickRoots: QUICK_ROOTS,
    entries: [],
    truncated: false,
  },
  [`${HOME}/Code/Rust`]: {
    current: `${HOME}/Code/Rust`,
    displayCurrent: '~/Code/Rust',
    parent: `${HOME}/Code`,
    home: HOME,
    quickRoots: QUICK_ROOTS,
    entries: [
      { name: 'sync-engine', path: `${HOME}/Code/Rust/sync-engine`, isGitRepo: true },
    ],
    truncated: false,
  },
  [`${HOME}/Projects`]: {
    current: `${HOME}/Projects`,
    displayCurrent: '~/Projects',
    parent: HOME,
    home: HOME,
    quickRoots: QUICK_ROOTS,
    entries: [
      { name: 'client-portal', path: `${HOME}/Projects/client-portal`, isGitRepo: true },
    ],
    truncated: false,
  },
}

function mockListing(path?: string | null, showHidden = false): HostDirListing {
  const key = !path ? `${HOME}/Code` : path === '~' ? HOME : path.startsWith('~/') ? `${HOME}/${path.slice(2)}` : path
  const found = TREE[key]
  if (!found) throw new Error(`missing ${key}`)
  return {
    ...found,
    entries: showHidden ? found.entries : found.entries.filter(e => !e.name.startsWith('.')),
  }
}

async function withMockHostApi(fn: (calls: {
  listed: [string | null | undefined, boolean | undefined][]
  chosen: [string, string][]
  added: [string, string, string, string[]][]
}) => Promise<void>) {
  const origList = api.listHostDirs
  const origChoose = api.chooseHostDir
  const origAdd = api.addProject
  const calls = {
    listed: [] as [string | null | undefined, boolean | undefined][],
    chosen: [] as [string, string][],
    added: [] as [string, string, string, string[]][],
  }
  api.listHostDirs = async (path, showHidden) => {
    calls.listed.push([path, showHidden])
    return mockListing(path, showHidden)
  }
  api.chooseHostDir = (id, path) => {
    calls.chosen.push([id, path])
    return Promise.resolve({ token: 'tok-42', path, name: path.split('/').pop() ?? 'project' })
  }
  api.addProject = (id, folder, name, ignore) => {
    calls.added.push([id, folder, name, ignore])
    const created: ProjectView = {
      name: name || 'enclave',
      hostPath: `${HOME}/Code/enclave`,
      guestPath: `/home/dev/work/${name || 'enclave'}`,
      ignore,
      state: 'synced',
      pending: 0,
      files: 10,
      conflicts: [],
      conflictCount: 0,
      heldBack: [],
      heldBackCount: 0,
      guestKept: [],
      guestKeptCount: 0,
      toReview: [],
      toReviewCount: 0,
      notSynced: 0,
      putBack: 0,
    }
    return Promise.resolve([created])
  }
  try {
    await fn(calls)
  } finally {
    api.listHostDirs = origList
    api.chooseHostDir = origChoose
    api.addProject = origAdd
  }
}

describe('directory picker model', () => {
  it('builds breadcrumbs from home and outside home', () => {
    assert.deepEqual(buildBreadcrumbs(`${HOME}/Code/Rust`, HOME), [
      { label: '~', path: HOME },
      { label: 'Code', path: `${HOME}/Code` },
      { label: 'Rust', path: `${HOME}/Code/Rust` },
    ])
    assert.deepEqual(buildBreadcrumbs('/Volumes/Work/app', HOME), [
      { label: '/', path: '/' },
      { label: 'Volumes', path: '/Volumes' },
      { label: 'Work', path: '/Volumes/Work' },
      { label: 'app', path: '/Volumes/Work/app' },
    ])
  })

  it('extracts filter queries, detects navigable paths, and suggests slugs', () => {
    const listing = mockListing(null, false)
    assert.equal(extractFilterQuery('~/Code', listing), '')
    assert.equal(extractFilterQuery('~/Code/enc', listing), 'enc')
    assert.equal(extractFilterQuery('rust', listing), 'rust')
    assert.equal(extractFilterQuery('~/Projects', listing), '')
    assert.equal(isNavigablePathInput('~/Projects', listing), true)
    assert.equal(isNavigablePathInput('~/Code', listing), false)
    assert.equal(isNavigablePathInput('rust', listing), false)
    assert.deepEqual(filterEntries(listing.entries, 'enc').map(e => e.name), ['enclave'])
    assert.equal(suggestProjectName('/Users/dev/My Cool App'), 'My-Cool-App')
    assert.equal(shortenHomePath(`${HOME}/Code/enclave`, HOME), '~/Code/enclave')
  })
})

describe('in-app directory picker & AddProjectDialog', () => {
  it('opens immediately inside the app from ProjectsSection without blocking on Finder', async () => {
    await withMockHostApi(async () => {
      renderUi(h(ProjectsSection, { profileId: 'scratch', running: false, onTerminal: () => {} }))
      await waitFor(() => assert.ok(screen.getByText('No projects yet.')))
      await userClick(screen.getByRole('button', { name: 'Add project' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))
      const enclaveRow = screen.getByRole('option', { name: /enclave/ })
      assert.ok(within(enclaveRow).getByText('git'), 'marks git repos with a git badge')
      const rustRow = screen.getByRole('option', { name: /Rust/ })
      assert.equal(within(rustRow).queryByText('git'), null)
    })
  })

  it('navigates via quick roots, drill-down, up button, and hidden toggle', async () => {
    await withMockHostApi(async calls => {
      renderUi(h(AddProjectDialog, { profileId: 'p1', open: true, onClose: () => {}, onAdded: () => {} }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

      // Quick root jump to ~/Projects
      const quickBar = screen.getByRole('group', { name: 'Quick folders' })
      await userClick(within(quickBar).getByRole('button', { name: '~/Projects' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /client-portal/ })))

      // Back to ~/Code via quick root, then drill into Rust on double-click
      await userClick(within(quickBar).getByRole('button', { name: '~/Code' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /Rust/ })))
      await act(async () => { fireEvent.doubleClick(screen.getByRole('option', { name: /Rust/ })) })
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /sync-engine/ })))

      // Navigate up via Parent folder button
      await userClick(screen.getByRole('button', { name: 'Parent folder' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

      // Toggle hidden folders on
      assert.equal(screen.queryByRole('option', { name: /\.hidden-lab/ }), null)
      await userClick(screen.getByRole('button', { name: 'Show hidden folders' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /\.hidden-lab/ })))
      assert.equal(calls.listed.at(-1)?.[1], true)
    })
  })

  it('filters subdirectories live and supports keyboard navigation', async () => {
    await withMockHostApi(async () => {
      renderUi(h(AddProjectDialog, { profileId: 'p1', open: true, onClose: () => {}, onAdded: () => {} }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

      const input = screen.getByRole('textbox', { name: 'Folder path or filter' })
      await act(async () => { fireEvent.change(input, { target: { value: 'rust' } }) })
      assert.ok(screen.getByRole('option', { name: /Rust/ }))
      assert.equal(screen.queryByRole('option', { name: /enclave/ }), null)

      await act(async () => { fireEvent.change(input, { target: { value: 'nomatch' } }) })
      assert.ok(screen.getByText('No folders match “nomatch”.'))

      // Restore filter, navigate with keyboard inside listbox: ArrowDown -> ArrowRight (open Rust) -> ArrowLeft (up)
      await act(async () => { fireEvent.change(input, { target: { value: '~/Code' } }) })
      const listbox = screen.getByRole('listbox', { name: 'Folders' })
      await act(async () => { fireEvent.keyDown(listbox, { key: 'ArrowDown' }) })
      await act(async () => { fireEvent.keyDown(listbox, { key: 'ArrowDown' }) })
      assert.equal(screen.getByRole('option', { name: /Rust/ }).getAttribute('aria-selected'), 'true')
      await act(async () => { fireEvent.keyDown(listbox, { key: 'ArrowRight' }) })
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /sync-engine/ })))
      await act(async () => { fireEvent.keyDown(listbox, { key: 'ArrowLeft' }) })
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))
    })
  })

  it('selects a folder, auto-fills name, and submits via chooseHostDir then addProject', async () => {
    await withMockHostApi(async calls => {
      const added: ProjectView[][] = []
      let closed = false
      renderUi(h(AddProjectDialog, {
        profileId: 'p1',
        open: true,
        onClose: () => { closed = true },
        onAdded: list => { added.push(list) },
      }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

      await userClick(screen.getByRole('option', { name: /enclave/ }))
      const nameInput = screen.getByLabelText(/^Name in the machine/) as HTMLInputElement
      assert.equal(nameInput.value, 'enclave')

      await userClick(screen.getByRole('button', { name: 'Also skip…' }))
      const skipInput = screen.getByPlaceholderText('*.log dist')
      await act(async () => { fireEvent.change(skipInput, { target: { value: '*.log dist' } }) })

      await userClick(screen.getByRole('button', { name: 'Add project' }))
      await waitFor(() => assert.equal(closed, true))
      assert.deepEqual(calls.chosen, [['p1', `${HOME}/Code/enclave`]])
      assert.deepEqual(calls.added, [['p1', 'tok-42', 'enclave', ['*.log', 'dist']]])
      assert.equal(added.length, 1)
    })
  })

  it('opens filtered match on Enter for path-prefixed filter (~/Code/ru)', async () => {
    await withMockHostApi(async () => {
      renderUi(h(AddProjectDialog, { profileId: 'p1', open: true, onClose: () => {}, onAdded: () => {} }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

      // Select enclave first, then type path-prefixed filter ~/Code/ru -> clears stale selection and Enter opens Rust.
      await userClick(screen.getByRole('option', { name: /enclave/ }))
      const input = screen.getByRole('textbox', { name: 'Folder path or filter' })
      await act(async () => { fireEvent.change(input, { target: { value: '~/Code/ru' } }) })
      assert.equal(screen.queryByRole('option', { name: /enclave/ }), null)
      assert.equal(screen.getByRole('option', { name: /Rust/ }).getAttribute('aria-selected'), 'false')
      await act(async () => { fireEvent.keyDown(input, { key: 'Enter' }) })
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /sync-engine/ })))
    })
  })

  it('clears a consumed Finder token so retrying after a failed submit mints a fresh token', async () => {
    await withMockHostApi(async calls => {
      const origFinder = api.chooseProjectFolder
      const origAdd = api.addProject
      let closed = false
      let attempts = 0
      api.chooseProjectFolder = () => Promise.resolve({ token: 'finder-once', path: `${HOME}/Code/Rust`, name: 'Rust' })
      api.addProject = (id, folder, name, ignore) => {
        attempts += 1
        if (attempts === 1) {
          calls.added.push([id, folder, name, ignore])
          return Promise.reject(new Error('Project name already taken'))
        }
        return origAdd(id, folder, name, ignore)
      }
      try {
        renderUi(h(AddProjectDialog, { profileId: 'p1', open: true, onClose: () => { closed = true }, onAdded: () => {} }))
        await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))

        await userClick(screen.getByRole('button', { name: 'Choose in file manager…' }))
        await waitFor(() => assert.ok(screen.getByRole('option', { name: /sync-engine/ })))

        // First submit uses Finder token and fails.
        await userClick(screen.getByRole('button', { name: 'Add project' }))
        await waitFor(() => assert.ok(screen.getByText('Project name already taken')))
        assert.equal(calls.added[0]?.[1], 'finder-once')
        assert.equal(calls.chosen.length, 0)

        // Fix name and retry: Finder token was cleared, so chooseHostDir mints a fresh token.
        const nameInput = screen.getByLabelText(/^Name in the machine/)
        await act(async () => { fireEvent.change(nameInput, { target: { value: 'rust-2' } }) })
        await userClick(screen.getByRole('button', { name: 'Add project' }))
        await waitFor(() => assert.equal(closed, true))
        assert.deepEqual(calls.chosen, [['p1', `${HOME}/Code/Rust`]])
        assert.equal(calls.added[1]?.[1], 'tok-42')
        assert.equal(calls.added[1]?.[2], 'rust-2')
      } finally {
        api.chooseProjectFolder = origFinder
        api.addProject = origAdd
      }
    })
  })

  it('does not auto-select non-project root ~ and clears selection when listHostDirs fails', async () => {
    await withMockHostApi(async () => {
      renderUi(h(AddProjectDialog, { profileId: 'p1', open: true, onClose: () => {}, onAdded: () => {} }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /enclave/ })))
      const addBtn = screen.getByRole('button', { name: 'Add project' }) as HTMLButtonElement
      assert.equal(addBtn.disabled, true, 'initial ~/Code container is not auto-selected')

      await userClick(screen.getByRole('option', { name: /enclave/ }))
      assert.equal(addBtn.disabled, false)

      // Navigating to ~ must not auto-select home root.
      const quickBar = screen.getByRole('group', { name: 'Quick folders' })
      await userClick(within(quickBar).getByRole('button', { name: '~' }))
      await waitFor(() => assert.ok(screen.getByRole('option', { name: /Code/ })))
      assert.equal(addBtn.disabled, true)

      // Selecting a folder then hitting a listHostDirs error clears the selection.
      await userClick(screen.getByRole('option', { name: /Code/ }))
      assert.equal(addBtn.disabled, false)
      const input = screen.getByRole('textbox', { name: 'Folder path or filter' })
      await act(async () => { fireEvent.change(input, { target: { value: '/does/not/exist' } }) })
      await act(async () => { fireEvent.keyDown(input, { key: 'Enter' }) })
      await waitFor(() => assert.ok(screen.getByText(/missing \/does\/not\/exist/)))
      assert.equal(addBtn.disabled, true)
    })
  })
})
