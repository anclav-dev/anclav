/* The Explorer (the profile's files pane) closes as every panel does
   (docs/DESIGN.md §17): «✕» at the far right of its bar goes back to the
   profile's page, and Esc does too — unless the focus is in a text field or
   the editor. The in-app browser's bar says only «Browser»: the profile's name
   is in the top bar already. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { BrowserWorkspace } from '../src/app/BrowserWorkspace.tsx'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { dropProfile, useWorkspace, workspaceNow, workspaces } from '../src/app/workspace-mode-store.ts'
import { api, type ProfileSummary } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

const ID = 'explorer-close'

const savedList = api.listProfiles

afterEach(() => {
  api.listProfiles = savedList
  dropProfile(ID)
  refreshProfiles()
})

function Harness() {
  const ws = useWorkspace(ID)
  return ws.surface === 'files'
    ? h(FilesWorkspace, { profile: ID, files: ws.files })
    : h('div', { 'data-hub': '' }, 'Hub')
}

const escapeOn = (target: EventTarget) => act(async () => {
  target.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
})

describe('Explorer close', () => {
  it('ends its bar with «✕», the last control, which goes back to the profile\'s page', async () => {
    await act(async () => { workspaces.toggleFiles(ID) })
    renderUi(h(Harness))
    const bar = document.querySelector('[data-files-tabbar]') as HTMLElement
    assert.ok(bar, 'the bar shows with no file open too')
    const close = screen.getByRole('button', { name: 'Close Explorer' })
    assert.ok([...bar.querySelectorAll('button')].at(-1) === close, '«✕» is at the far right')
    assert.equal(close.getAttribute('data-header-control'), 'close')
    assert.ok(!bar.querySelector('[data-header-control="expand"]'), 'nothing to expand: it fills the area')

    await userClick(close)
    assert.equal(workspaceNow(ID).surface, 'hub')
    assert.ok(document.querySelector('[data-hub]'))
  })

  it('closes on Esc, but leaves Esc to a text field or the editor', async () => {
    await act(async () => { workspaces.toggleFiles(ID) })
    renderUi(h(Harness))
    const section = document.querySelector('[data-files-workspace]') as HTMLElement

    const field = section.appendChild(document.createElement('input'))
    field.focus()
    await escapeOn(field)
    assert.equal(workspaceNow(ID).surface, 'files', 'Esc in a text field stays with the field')

    const editor = section.appendChild(document.createElement('div'))
    editor.contentEditable = 'true'
    Object.defineProperty(editor, 'isContentEditable', { value: true })
    await escapeOn(editor)
    assert.equal(workspaceNow(ID).surface, 'files', 'Esc in the editor stays with the editor')
    field.remove()
    editor.remove()

    await escapeOn(window)
    assert.equal(workspaceNow(ID).surface, 'hub')
  })
})

describe('In-app browser bar', () => {
  it('is titled just «Browser», never with the profile\'s name', async () => {
    api.listProfiles = async () => [{ id: ID, name: 'Named Box', state: 'stopped' } as unknown as ProfileSummary]
    refreshProfiles()
    renderUi(h(BrowserWorkspace, { profile: ID, browser: {} }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Start' })))
    const section = document.querySelector('[data-browser-workspace]') as HTMLElement
    assert.equal(section.getAttribute('aria-label'), 'Browser')
    const bar = section.querySelector('[data-browser-workspace-bar]') as HTMLElement
    assert.ok(bar.textContent?.startsWith('Browser'))
    assert.equal(bar.textContent?.includes('—'), false)
    assert.equal(document.body.textContent?.includes('Named Box'), false)
  })
})
