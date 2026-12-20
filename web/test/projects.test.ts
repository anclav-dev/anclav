/* A profile's projects: each sync state reads as its dot and one summary line,
   the row folds out the details (both folders, what is skipped, conflicts with
   «Show in Finder»), and the section over the sample core lists them or says
   there are none; folders only in the machine are saved on this computer. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import type { ProjectFiles, ProjectView } from '../src/shared/api.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { ProjectRow, type ProjectActions } from '../src/features/profile/ProjectRow.tsx'
import { ProjectsSection } from '../src/features/profile/ProjectsSection.tsx'
import { cdLine, projectSummary, projectTone, splitPatterns } from '../src/features/profile/project-words.ts'
import { SaveToComputerDialog } from '../src/features/profile/SaveToComputerDialog.tsx'
import { canChangeEntry, canSyncFolder } from '../src/features/files/tree-model.ts'

const base: ProjectView = {
  name: 'app', hostPath: '/Users/you/code/app', guestPath: '/home/admin/work/app', ignore: [],
  state: 'synced', pending: 0, files: 1234, conflicts: [], conflictCount: 0, heldBack: [], heldBackCount: 0, guestKept: [], guestKeptCount: 0,
  notSynced: 0, putBack: 0,
}

type Calls = { reveal: [string, string | undefined][]; terminal: string[]; remove: string[]; files: string[] }

function actions(all: ProjectFiles = { conflicts: [], heldBack: [], guestKept: [], toReview: [] }): { calls: Calls; actions: ProjectActions } {
  const calls: Calls = { reveal: [], terminal: [], remove: [], files: [] }
  return {
    calls,
    actions: {
      onReveal: (p, file) => calls.reveal.push([p.name, file]),
      onTerminal: p => calls.terminal.push(p.name),
      onRemove: p => calls.remove.push(p.name),
      onFiles: p => {
        calls.files.push(p.name)
        return Promise.resolve(all)
      },
    },
  }
}

function row(project: ProjectView, running = true, all?: ProjectFiles) {
  const a = actions(all)
  renderUi(h(ProjectRow, { project, running, actions: a.actions }))
  const button = document.querySelector<HTMLElement>('[data-slot=settings-row]')
  assert.ok(button, 'the row is a settings row')
  return { ...a, button }
}

/** The tone of the row's status dot, by its colour class. */
function dot(button: HTMLElement): string {
  const cls = button.querySelector('[data-slot=dot]')?.className ?? ''
  return cls.includes('bg-success') ? 'ok' : cls.includes('bg-warning') ? 'attention'
    : cls.includes('bg-destructive') ? 'broken' : 'off'
}

describe('project rows', () => {
  afterEach(() => setLangForTests('en'))

  it('a synced project says so, with its folder in the machine and its files', () => {
    const { button } = row(base)
    assert.ok(within(button).getByText('Synced · ~/work/app · 1,234 files'))
    assert.equal(dot(button), 'ok')
  })

  it('a syncing project counts what is left', () => {
    const { button } = row({ ...base, state: 'syncing', pending: 12, files: 800 })
    assert.ok(within(button).getByText('Syncing 12 · ~/work/app · 800 files'))
    assert.equal(dot(button), 'ok')
  })

  it('conflicts come first and turn the dot yellow', () => {
    const conflicts = ['a.md.conflict-guest-20261208-153012', 'b.md.conflict-host-20261208-153012']
    const { button } = row({ ...base, conflicts, conflictCount: 2 })
    assert.ok(within(button).getByText('2 conflicts · ~/work/app · 1,234 files'))
    assert.equal(dot(button), 'attention')
  })

  it('a failed sync says why in the page\'s words, the core\'s only to copy', async () => {
    const detail = 'cannot reach the guest: Connection refused (os error 61)'
    const { button } = row({
      ...base, state: 'error', error: { kind: 'failed', code: 'syncUnreachable', params: { detail } },
    })
    assert.ok(within(button).getByText('Failed · The sync cannot reach the machine; it tries again.'))
    assert.equal(dot(button), 'broken')
    await userClick(button)
    assert.ok(screen.getByRole('alert'))
    assert.ok(screen.getByRole('button', { name: 'Copy details' }))
    assert.equal(screen.queryByText(new RegExp('Connection refused')), null, 'the core\'s words are not shown')
  })

  it('copies the guest project path in 1 click without expanding the fold', async () => {
    const origWrite = clipboard.write
    const copied: string[] = []
    clipboard.write = text => { copied.push(text); return Promise.resolve() }
    try {
      row(base)
      await userClick(screen.getByRole('button', { name: 'Copy path /home/admin/work/app' }))
      await waitFor(() => assert.deepEqual(copied, ['/home/admin/work/app']))
      assert.equal(screen.queryByText('/Users/you/code/app'), null, 'row stays folded')
    } finally {
      clipboard.write = origWrite
    }
  })

  it('a stopped machine syncs nothing and offers no terminal', () => {
    const { button } = row({ ...base, state: 'off', files: 0 }, false)
    assert.ok(within(button).getByText('Not syncing · ~/work/app'))
    assert.equal(dot(button), 'off')
    assert.equal(screen.queryByRole('button', { name: 'Terminal' }), null)
  })

  it('folds out both folders, the skipped names and the conflicts to look at', async () => {
    const copy = 'src/a.rs.conflict-guest-20261208-153012'
    const { button, calls } = row({
      ...base, ignore: ['*.log', 'dist'], conflicts: [copy], conflictCount: 1, heldBack: ['notes.md'], heldBackCount: 1,
      guestKept: ['.git/hooks/pre-commit'], guestKeptCount: 1,
    })
    assert.equal(screen.queryByText('/Users/you/code/app'), null, 'folded at first')
    await userClick(button)
    assert.equal(within(button).getByRole('button', { name: 'app' }).getAttribute('aria-expanded'), 'true')
    assert.ok(screen.getByText('/Users/you/code/app'))
    assert.ok(screen.getByText('/home/admin/work/app'))
    assert.ok(screen.getByText('*.log, dist'))
    assert.ok(screen.getByText('1 conflict'))
    assert.ok(screen.getByText('1 file held back'))
    assert.ok(screen.getByText("It names this computer's home folder, so it stays on this computer."))
    // The machine's own version: nothing of it on this computer to show.
    assert.ok(screen.getByText('1 file kept in the machine'))
    const kept = screen.getByText('.git/hooks/pre-commit').parentElement?.parentElement as HTMLElement
    assert.equal(within(kept).queryByRole('button', { name: 'Show in file manager' }), null)
    const line = screen.getByText(copy).parentElement as HTMLElement
    await userClick(within(line).getByRole('button', { name: 'Show in file manager' }))
    assert.deepEqual(calls.reveal, [['app', copy]])
    await userClick(screen.getByRole('button', { name: 'Terminal' }))
    assert.deepEqual(calls.terminal, ['app'])
  })

  it('a long list shows its first files and the rest on request', async () => {
    const all = Array.from({ length: 45 }, (_, i) => `f${i}.conflict`)
    const { button, calls } = row({ ...base, conflicts: all.slice(0, 20), conflictCount: 45 }, true,
      { conflicts: all, heldBack: [], guestKept: [], toReview: [] })
    assert.ok(within(button).getByText('45 conflicts · ~/work/app · 1,234 files'))
    await userClick(button)
    assert.ok(screen.getByText('f19.conflict'))
    assert.equal(screen.queryByText('f20.conflict'), null)
    await userClick(screen.getByRole('button', { name: 'Show all 45' }))
    await waitFor(() => assert.ok(screen.getByText('f44.conflict')))
    assert.deepEqual(calls.files, ['app'])
    assert.equal(screen.queryByRole('button', { name: /^Show all/ }), null)
  })

  it('formats project counts through shared i18n num/{n} in Russian too', async () => {
    setLangForTests('ru', ru)
    const conflicts = Array.from({ length: 1201 }, (_, i) => `f${i}.conflict`)
    const proj = { ...base, state: 'syncing' as const, pending: 1500, files: 1234, conflicts: conflicts.slice(0, 20), conflictCount: 1201 }
    assert.equal(projectSummary(proj), 'Синхронизация: 1\u00a0500 · ~/work/app · 1\u00a0201 конфликт · 1\u00a0234 файла')
    const { button } = row(proj)
    assert.ok(within(button).getByText('Синхронизация: 1\u00a0500 · ~/work/app · 1\u00a0201 конфликт · 1\u00a0234 файла', { normalizer: s => s }))
    await userClick(button)
    assert.ok(screen.getByRole('button', { name: 'Показать все: 1\u00a0201' }))
  })

  it('the terminal goes to the folder in the machine; patterns split on spaces and commas', () => {
    assert.equal(cdLine(base), 'cd ~/work/app\r')
    assert.deepEqual(splitPatterns(' *.log, dist  tmp*'), ['*.log', 'dist', 'tmp*'])
  })
})

describe('projects section', () => {
  it('lists a running profile\'s projects from the core', async () => {
    renderUi(h(ProjectsSection, { profileId: 'client-a', running: true, onTerminal: () => {} }))
    assert.ok(screen.getByLabelText('Loading projects'))
    await waitFor(() => assert.ok(screen.getByText('app')))
    assert.ok(screen.getByText('site'))
    assert.ok(screen.getByText(/^2 conflicts · ~\/work\/docs/))
    assert.ok(screen.getByText(/^Failed · /))
  })

  it('says there are none; the section\'s one action adds one', async () => {
    renderUi(h(ProjectsSection, { profileId: 'scratch', running: false, onTerminal: () => {} }))
    await waitFor(() => assert.ok(screen.getByText('No projects yet.')))
    assert.ok(screen.getByRole('button', { name: 'Add project' }))
  })
})

describe('projects that start in the machine', () => {
  it('a folder only in the machine is listed with one action, and a save starts its first copy', async () => {
    renderUi(h(ProjectsSection, { profileId: 'client-a', running: true, onTerminal: () => {} }))
    // More than five rows fold behind «N more projects».
    await waitFor(() => assert.ok(screen.queryByText('landing-page') || screen.queryByRole('button', { name: /more projects?$/ })))
    const more = screen.queryByRole('button', { name: /more projects?$/ })
    if (more) await userClick(more)
    await waitFor(() => assert.ok(screen.getByText('landing-page')))
    assert.ok(screen.getByText('Only in the machine · ~/work/landing-page'))
    const row = document.querySelector<HTMLElement>('[data-machine-folder="/home/admin/work/landing-page"]')
    assert.ok(row, 'its own row')
    await userClick(within(row).getByRole('button', { name: 'Save on this computer' }))
    await waitFor(() => assert.ok(screen.getByText('~/anclav/client-a/landing-page')))
    assert.equal(screen.queryByText(/moves to/), null, 'a folder of ~/work stays where it is')
    await userClick(screen.getByRole('button', { name: 'Save' }))
    await waitFor(() => assert.ok(screen.getByText('Copying to this computer… · ~/work/landing-page')))
    await waitFor(() => assert.ok(!document.querySelector('[data-machine-folder="/home/admin/work/landing-page"]'), 'saved: no longer only in the machine'))
  })

  it('a folder elsewhere says where it moves in the machine first', async () => {
    renderUi(h(SaveToComputerDialog, {
      profileId: 'client-a', path: '/home/admin/code/scraper', onClose: () => {}, onSaved: () => {},
    }))
    await waitFor(() => assert.ok(screen.getByText('In the machine it moves to ~/work/scraper first: only what is there syncs.')))
    assert.ok(screen.getByText('~/anclav/client-a/scraper'))
    await userClick(screen.getByRole('button', { name: 'Another place…' }))
    assert.equal(screen.getByRole('button', { name: 'Save' }).hasAttribute('disabled'), true, 'a place is picked first')
    assert.ok(screen.getByRole('button', { name: 'Back to ~/anclav/client-a' }))
  })

  it('the first copy reads as such, then as synced', () => {
    const copying = { ...base, state: 'syncing' as const, pending: 900, files: 0 }
    assert.equal(projectSummary(copying, true), 'Copying to this computer… · ~/work/app')
    assert.equal(projectTone(copying, true), 'ok')
    assert.equal(projectSummary(base, true), 'Synced · ~/work/app · 1,234 files')
    assert.equal(projectSummary(copying), 'Syncing 900 · ~/work/app · 0 files')
  })

  it('only a folder that can become a project is offered in the file tree', () => {
    const home = '/home/admin'
    const folder = (name: string, link = false) => ({ name, kind: 'folder' as const, link, size: 0, modified: null })
    const read = new Map([
      ['/home/admin', { entries: [folder('code'), folder('work'), folder('latest', true)], more: 0, unnamed: 0 }],
      ['/home/admin/latest', { entries: [folder('src')], more: 0, unnamed: 0 }],
    ])
    const can = (path: string) => canSyncFolder(path, home, ['site'], read)
    for (const path of ['/home/admin/code/app', '/home/admin/work/app', '/srv/site']) assert.ok(can(path), path)
    for (const path of [
      '/', '/tmp', home, '/home', '/home/admin/work', '/home/admin/work/app/src', '/home/admin/work/site',
      '/home/admin/latest', '/home/admin/latest/src',
    ]) {
      assert.equal(can(path), false, path)
    }
  })

  it('a project root, ~/work and what holds it, or such a name reached through a link, is never renamed or deleted', () => {
    const home = '/home/admin'
    const folder = (name: string, link = false) => ({ name, kind: 'folder' as const, link, size: 0, modified: null })
    const read = new Map([
      ['/home/admin', { entries: [folder('code'), folder('work'), folder('latest', true)], more: 0, unnamed: 0 }],
      ['/home/admin/latest', { entries: [folder('site'), folder('notes')], more: 0, unnamed: 0 }],
      ['/home/admin/work/site', { entries: [folder('site')], more: 0, unnamed: 0 }],
    ])
    const can = (path: string) => canChangeEntry(path, home, ['site'], read)
    for (const path of [
      '/home/admin/work/site/main.rs', '/home/admin/work/site/site', '/home/admin/work/scratch', '/home/admin/latest',
      '/home/admin/latest/notes', '/home/admin/code/app', '/etc/hosts',
    ]) assert.ok(can(path), path)
    for (const path of [
      '/', '/tmp', home, '/home', '/home/admin/work', '/home/admin/work/site', '/home/admin/latest/site',
    ]) {
      assert.equal(can(path), false, path)
    }
  })
})
