/* Full `FilesWorkspace` (`FileExplorer` + multi-tab `FilePane`) on the sample
   machine (`api-preview-files.ts`): root `/` tree with folders first and dot
   names greyed, folder unfolding in place, single-click preview tab (italic)
   that the next click replaces, double-click pinning, Rust highlighting, SVG as
   text only, Markdown as a safe page, filter input + ⇧⌘F focus, duplicate
   basename disambiguation, reveal in tree, and protected roots. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'

import { act, fireEvent, h, hintText, renderUi, screen, userClick, waitFor } from './render.ts'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { api, type FileRoot } from '../src/shared/api.ts'
import { dropProfile, useWorkspace, workspaces } from '../src/app/workspace-mode-store.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'

const HOME = '/home/dev'

// Without IntersectionObserver, `NearView` mounts every tree row in happy-dom.
const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

function Harness({ profile = 'client-a' }: { profile?: string }) {
  const ws = useWorkspace(profile)
  return h('div', null,
    h(ContextMenuHost),
    ws.surface === 'files' ? h(FilesWorkspace, { profile, files: ws.files }) : null,
  )
}

const treeRow = (path: string) => document.querySelector<HTMLElement>(`[data-tree-path="${path}"]`)
const row = (name: string) => treeRow(`${HOME}/${name}`)
const treePaths = () => [...document.querySelectorAll('[data-tree-path]')].map(e => e.getAttribute('data-tree-path'))
const homeRows = () => treePaths().filter(p => p?.startsWith(`${HOME}/`)).map(p => p?.slice(HOME.length + 1))
const tabs = () => [...document.querySelectorAll('[data-file-tab]')].map(e => e.getAttribute('data-file-tab'))

async function openedRoot() {
  dropProfile('client-a')
  await act(async () => { workspaces.toggleFiles('client-a') })
  renderUi(h(Harness))
  await waitFor(() => assert.ok(treeRow('/home')), { timeout: 5000 })
}

async function opened() {
  await openedRoot()
  await act(async () => { fireEvent.click(treeRow('/home')!) })
  await waitFor(() => assert.ok(treeRow(HOME)), { timeout: 5000 })
  await act(async () => { fireEvent.click(treeRow(HOME)!) })
  await waitFor(() => assert.ok(row('main.rs')), { timeout: 5000 })
}

async function pick(name: string, mode: 'preview' | 'keep' = 'preview') {
  await act(async () => { fireEvent.click(row(name)!) })
  if (mode === 'keep') await act(async () => { fireEvent.doubleClick(row(name)!) })
}

describe('FilesWorkspace explorer and multi-tab file preview', () => {
  it('lists the root filesystem as a tree without root switcher, folders first, dot names greyed, unfolding in place', async () => {
    await openedRoot()
    assert.equal(screen.queryByRole('group', { name: 'File root' }), null)
    assert.deepEqual(treePaths(), ['/etc', '/home', '/tmp', '/usr'])
    await act(async () => { fireEvent.click(treeRow('/home')!) })
    await waitFor(() => assert.ok(treeRow(HOME)), { timeout: 5000 })
    await act(async () => { fireEvent.click(treeRow(HOME)!) })
    await waitFor(() => assert.ok(row('main.rs')), { timeout: 5000 })
    assert.deepEqual(homeRows().slice(0, 3), ['.config', 'latest', 'work'])
    assert.ok(row('.bashrc')?.className.includes('text-muted-foreground'))
    await pick('work')
    await waitFor(() => assert.ok(row('work/file-000.txt')), { timeout: 5000 })
    assert.equal(row('work')?.getAttribute('aria-expanded'), 'true')
  })

  it('renders the folder when a file extension matches an Object prototype property', async t => {
    const list = api.filesList
    t.mock.method(api, 'filesList', async (id: string, path: string, root?: FileRoot) => {
      const listing = await list(id, path, root)
      if (path !== HOME) return listing
      const file = { name: 'file.constructor', kind: 'file', link: false, size: 0, modified: null }
      return { ...listing, entries: [...listing.entries, file] }
    })
    await opened()
    assert.ok(row('file.constructor'))
  })

  it('opens a file as preview on single click, pins on double click, and keeps multi-tabs', async () => {
    await opened()
    assert.ok(screen.getByText('Select a file to preview or edit'))
    await pick('main.rs')
    await waitFor(() => assert.ok(screen.getByText(/· Rust$/)), { timeout: 5000 })
    await waitFor(() => assert.ok(document.querySelector('span[style*="color"]')), { timeout: 5000 })
    assert.ok(document.querySelector(`[data-file-tab="${HOME}/main.rs"] .italic`))

    await pick('config.json')
    assert.deepEqual(tabs(), [`${HOME}/config.json`])

    await pick('config.json', 'keep')
    assert.equal(document.querySelector(`[data-file-tab="${HOME}/config.json"] .italic`), null)

    await pick('main.rs')
    assert.deepEqual(tabs(), [`${HOME}/config.json`, `${HOME}/main.rs`])
  })

  it('shows muted parent folder name only when two open files share a basename', async () => {
    await opened()
    await act(async () => {
      workspaces.openFile('client-a', '/home/dev/alpha/index.ts', 'keep')
      workspaces.openFile('client-a', '/home/dev/beta/index.ts', 'keep')
    })
    const alphaTab = document.querySelector('[data-file-tab="/home/dev/alpha/index.ts"]')
    const betaTab = document.querySelector('[data-file-tab="/home/dev/beta/index.ts"]')
    assert.ok(alphaTab?.textContent?.includes('alpha'))
    assert.ok(betaTab?.textContent?.includes('beta'))
    assert.equal(await hintText(alphaTab!.querySelector('[role="tab"]')!), '/home/dev/alpha/index.ts')
  })

  it('shows an SVG as text, never drawn', async () => {
    await opened()
    await pick('icon.svg')
    await waitFor(() => assert.ok(screen.getByText(/· SVG$/)), { timeout: 5000 })
    assert.equal(document.querySelector('svg[onload], img[src$=".svg"], script'), null)
  })

  it('shows Markdown as a page whose links and images open nothing', async () => {
    await opened()
    await pick('notes.md')
    await waitFor(() => assert.ok(screen.getByRole('heading', { name: 'Notes' })), { timeout: 5000 })
    assert.equal(document.querySelector('[role="region"] a, [role="region"] img'), null)
    assert.ok(screen.getByText('(https://example.com)'))
    await userClick(screen.getByRole('button', { name: 'Text' }))
    assert.equal(screen.queryByRole('heading', { name: 'Notes' }), null)
  })

  it('filters the folders read by name and focuses the filter on focusFiles (⇧⌘F)', async () => {
    await opened()
    await act(async () => { workspaces.focusFiles('client-a') })
    const filter = screen.getByRole('textbox', { name: 'File filter' })
    await waitFor(() => assert.equal(document.activeElement, filter))
    await act(async () => { fireEvent.change(filter, { target: { value: 'conf' } }) })
    assert.deepEqual(treePaths(), ['/home', HOME, `${HOME}/.config`, `${HOME}/config.json`])
  })

  it('keeps FilePane clipped cleanly with accessible Wrap lines and Copy actions', async () => {
    await opened()
    await act(async () => {
      workspaces.openFile('client-a', `${HOME}/main.rs`, 'keep')
    })
    const wrapBtn = await screen.findByRole('button', { name: 'Wrap lines' })
    assert.ok(screen.getByRole('button', { name: 'Copy' }))
    const region = document.querySelector<HTMLElement>('[role="region"][aria-label="File"]')
    assert.ok(region && region.className.includes('min-w-0') && region.className.includes('overflow-hidden') && region.className.includes('@container'))
    const wasPressed = wrapBtn.getAttribute('aria-pressed')
    await userClick(wrapBtn)
    assert.notEqual(wrapBtn.getAttribute('aria-pressed'), wasPressed)
  })

  it('disambiguates colliding tabs across folders under /, reveals collapsed paths, and neutralizes bidi tooltips', async () => {
    await opened()
    await pick('main.rs', 'keep')
    await act(async () => { fireEvent.click(treeRow('/tmp')!) })
    await waitFor(() => assert.ok(treeRow('/tmp/cf-origin.pem')), { timeout: 5000 })

    await act(async () => { fireEvent.doubleClick(treeRow('/tmp/main.rs')!) })
    await act(async () => { fireEvent.click(treeRow('/tmp/cf-origin.pem')!) })
    await waitFor(() => assert.ok(document.querySelector('[data-file-tab="/tmp/cf-origin.pem"]')), { timeout: 5000 })
    assert.deepEqual(tabs(), [
      `${HOME}/main.rs`,
      '/tmp/main.rs',
      '/tmp/cf-origin.pem',
    ])

    const homeMainTab = document.querySelector(`[data-file-tab="${HOME}/main.rs"]`)
    const tmpMainTab = document.querySelector('[data-file-tab="/tmp/main.rs"]')
    assert.ok(homeMainTab?.textContent?.includes('dev'))
    assert.ok(tmpMainTab?.textContent?.includes('/tmp'))
    assert.equal(await hintText(tmpMainTab!.querySelector('[role="tab"]')!), '/tmp/main.rs')
    assert.equal(
      await hintText(document.querySelector('[data-file-tab="/tmp/cf-origin.pem"] [role="tab"]')!),
      '/tmp/cf-origin.pem',
    )

    await userClick(screen.getByRole('button', { name: 'Collapse all folders' }))
    await waitFor(() => assert.ok(treeRow('/tmp/cf-origin.pem') === null))
    await act(async () => { workspaces.revealFile('client-a', '/tmp/cf-origin.pem') })
    await waitFor(
      () => assert.equal(treeRow('/tmp/cf-origin.pem')?.getAttribute('aria-selected'), 'true'),
      { timeout: 5000 },
    )

    const evilPath = `${HOME}/evil\n\u202egpj.exe`
    await act(async () => { workspaces.openFile('client-a', evilPath, 'keep') })
    const evilTabTitle = await hintText(document.querySelector(`[data-file-tab="${evilPath}"] [role="tab"]`)!)
    assert.equal(evilTabTitle, `${HOME}/evil[U+000A][U+202E]gpj.exe`)
  })

  it('omits Rename and Delete from the context menu on protected roots (/tmp and ~)', async () => {
    await openedRoot()
    await waitFor(() => assert.ok(treeRow('/tmp')), { timeout: 5000 })

    await act(async () => { fireEvent.contextMenu(treeRow('/tmp')!) })
    assert.ok(await screen.findByRole('menuitem', { name: 'New folder' }))
    assert.equal(screen.queryByRole('menuitem', { name: 'Rename' }), null)
    assert.equal(screen.queryByRole('menuitem', { name: 'Delete…' }), null)
    await act(async () => { fireEvent.keyDown(document.body, { key: 'Escape' }) })

    await act(async () => { fireEvent.click(treeRow('/home')!) })
    await waitFor(() => assert.ok(treeRow(HOME)), { timeout: 5000 })
    await act(async () => { fireEvent.contextMenu(treeRow(HOME)!) })
    assert.ok(await screen.findByRole('menuitem', { name: 'New folder' }))
    assert.equal(screen.queryByRole('menuitem', { name: 'Rename' }), null)
    assert.equal(screen.queryByRole('menuitem', { name: 'Delete…' }), null)
    await act(async () => { fireEvent.keyDown(document.body, { key: 'Escape' }) })

    await act(async () => { fireEvent.contextMenu(treeRow('/etc')!) })
    assert.ok(await screen.findByRole('menuitem', { name: 'Rename' }))
    assert.ok(screen.getByRole('menuitem', { name: 'Delete…' }))
  })

  it('orders the menu in groups, offers «Sync with this computer…», «Rename» and «Delete…» only where allowed, without stray separators', async () => {
    await opened()
    await pick('work')
    await waitFor(() => assert.ok(row('work/scratch')), { timeout: 5000 })
    const menuFor = async (path: string) => {
      await act(async () => { fireEvent.contextMenu(treeRow(path)!) })
      assert.ok(await screen.findByRole('menuitem', { name: 'New folder' }))
      const shown = [...document.querySelectorAll('[role="menuitem"], [role="separator"]')]
        .map(e => e.getAttribute('role') === 'separator' ? '—' : e.textContent?.trim() ?? '')
      await act(async () => { fireEvent.keyDown(document.body, { key: 'Escape' }) })
      return shown
    }
    const tools = ['Add files from this computer…', 'Copy to this computer…', 'Paste', 'New folder']
    const tail = ['—', 'Rename', 'Delete…', '—', 'Reload the files']
    await waitFor(async () => assert.deepEqual(await menuFor(`${HOME}/work/scratch`),
      [...tools, '—', 'Sync with this computer…', ...tail]), { timeout: 5000 })
    // A project's root and `~/work` are never renamed or deleted: sync would carry it to this computer.
    const noChange = [...tools, '—', 'Reload the files']
    assert.deepEqual(await menuFor(`${HOME}/work/app`), noChange, 'a synced project')
    assert.deepEqual(await menuFor(`${HOME}/work`), noChange, '~/work')
    await act(async () => { fireEvent.click(treeRow(`${HOME}/work/app`)!) })
    await waitFor(() => assert.ok(treeRow(`${HOME}/work/app/README.md`)), { timeout: 5000 })
    assert.deepEqual(await menuFor(`${HOME}/work/app/README.md`), ['Open', '—', ...tools, ...tail], 'inside a project')
    assert.deepEqual(await menuFor(`${HOME}/latest`), [...tools, ...tail], 'a link')
    assert.deepEqual(await menuFor(`${HOME}/main.rs`), ['Open', '—', ...tools, ...tail], 'a file')
  })

  it('adds files from this computer into a file row\'s folder', async () => {
    const saved = { pick: api.filesPickUploads, upload: api.filesUpload }
    const into: string[] = []
    api.filesPickUploads = async title => (await saved.pick(title)).filter(f => f.name === 'new.txt')
    api.filesUpload = (id, folder, ...rest) => {
      into.push(folder)
      return saved.upload(id, folder, ...rest)
    }
    try {
      await opened()
      await act(async () => { fireEvent.contextMenu(row('main.rs')!) })
      await userClick(await screen.findByRole('menuitem', { name: 'Add files from this computer…' }))
      await waitFor(() => assert.deepEqual(into, [HOME]), { timeout: 5000 })
    } finally {
      Object.assign(api, { filesPickUploads: saved.pick, filesUpload: saved.upload })
    }
  })
})
