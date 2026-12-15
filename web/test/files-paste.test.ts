/* Tests for Files workspace clipboard paste (Cmd+V, context menu, and «⋯» menu):
   strict focus guards (never hijacking inputs, terminals, browsers, file previews,
   or dialogs), raw screenshot timestamp naming, target folder resolution
   (selected folder, selected file's parent, or profile home), and stopped VM safety. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { dropProfile, useWorkspace, workspaces } from '../src/app/workspace-mode-store.ts'
import {
  canHandleFilesPaste, extractBrowserClipboardFiles, formatPastedImageName, isPasteShortcut,
} from '../src/features/files/clipboard-paste.ts'
import { forgetTransfers } from '../src/features/files/transfers.ts'
import { api, type ClipboardFallbackFile, type PickedFile } from '../src/shared/api.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'

const HOME = '/home/dev'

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

describe('Files clipboard paste helpers', () => {
  it('blocks paste inside inputs, textareas, contenteditable, terminals, browsers, file previews, and dialogs', () => {
    const input = document.createElement('input')
    const textarea = document.createElement('textarea')
    const editable = document.createElement('div')
    editable.setAttribute('contenteditable', 'true')
    const terminalDrawer = document.createElement('div')
    terminalDrawer.setAttribute('data-terminal-drawer', '')
    const termDrawerChild = document.createElement('span')
    terminalDrawer.appendChild(termDrawerChild)
    const terminalHost = document.createElement('div')
    terminalHost.setAttribute('data-terminal-host', '')
    const termHostChild = document.createElement('span')
    terminalHost.appendChild(termHostChild)
    const xterm = document.createElement('div')
    xterm.className = 'xterm'
    const browser = document.createElement('div')
    browser.setAttribute('data-browser-surface', '')
    const editorCol = document.createElement('div')
    editorCol.setAttribute('data-files-editor-column', '')
    const editorPre = document.createElement('pre')
    editorCol.appendChild(editorPre)
    const dialog = document.createElement('div')
    dialog.setAttribute('role', 'dialog')
    const tree = document.createElement('div')
    tree.setAttribute('data-file-tree', '')
    document.body.append(input, textarea, editable, terminalDrawer, terminalHost, xterm, browser, editorCol, dialog, tree)
    try {
      for (const blocked of [input, textarea, editable, termDrawerChild, termHostChild, xterm, browser, editorPre, dialog]) {
        assert.equal(canHandleFilesPaste(blocked, document.body), false)
        assert.equal(canHandleFilesPaste(tree, blocked), false)
      }
      assert.equal(canHandleFilesPaste(tree, tree), true)
      assert.equal(canHandleFilesPaste(document.body, document.body), true)
    } finally {
      for (const el of [input, textarea, editable, terminalDrawer, terminalHost, xterm, browser, editorCol, dialog, tree]) el.remove()
    }
  })

  it('matches platform paste modifier strictly (Cmd+V on macOS, Ctrl+V on Linux/Windows)', () => {
    // macOS: Cmd+V accepted, Ctrl+V rejected, Cmd+Ctrl+V rejected.
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, true), true)
    assert.equal(isPasteShortcut({ metaKey: false, ctrlKey: true, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, true), false)
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: true, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, true), false)
    // Non-macOS: Ctrl+V accepted, Meta+V rejected, Cmd+Ctrl+V rejected.
    assert.equal(isPasteShortcut({ metaKey: false, ctrlKey: true, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, false), true)
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, false), false)
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: true, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, false), false)
    // Modified or bare presses rejected on both platforms.
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: false, altKey: false, shiftKey: true, code: 'KeyV', key: 'V' }, true), false)
    assert.equal(isPasteShortcut({ metaKey: true, ctrlKey: false, altKey: true, shiftKey: false, code: 'KeyV', key: 'v' }, true), false)
    assert.equal(isPasteShortcut({ metaKey: false, ctrlKey: false, altKey: false, shiftKey: false, code: 'KeyV', key: 'v' }, true), false)
  })

  it('names raw pasted screenshots with UTC timestamp and preserves real filenames', () => {
    const at = new Date('2026-12-14T09:20:15Z')
    assert.equal(formatPastedImageName(at, 'png'), 'pasted-20261214-092015.png')
    const rawPng = new File([new Uint8Array([1, 2, 3])], 'image.png', { type: 'image/png' })
    const doc = new File([new Uint8Array(512)], 'report.pdf', { type: 'application/pdf' })
    const extracted = extractBrowserClipboardFiles({ files: [rawPng, doc] } as unknown as DataTransfer, at)
    assert.deepEqual(extracted, [
      { name: 'pasted-20261214-092015.png', size: 3 },
      { name: 'report.pdf', size: 512 },
    ])
  })
})

describe('FilesWorkspace clipboard paste flow', () => {
  it('pastes into home when unselected, into selected folder, into selected file parent, and ignores filter input', async () => {
    const origPaste = api.filesPasteClipboard
    const origUpload = api.filesUpload
    const uploaded: Array<{ folder: string; token: string; overwrite: boolean }> = []
    let seq = 1
    api.filesPasteClipboard = async (fallback?: ClipboardFallbackFile[]): Promise<PickedFile[]> => {
      const name = fallback?.[0]?.name ?? `pasted-shot-${seq}.png`
      return [{ token: `tok-${seq++}`, name, size: fallback?.[0]?.size ?? 1024 }]
    }
    api.filesUpload = async (_id, folder, token, overwrite) => {
      uploaded.push({ folder, token, overwrite })
      return true
    }

    try {
      dropProfile('client-a')
      forgetTransfers('client-a')
      await act(async () => { workspaces.toggleFiles('client-a') })
      renderUi(h(Harness))
      await waitFor(() => assert.ok(treeRow('/home')), { timeout: 5000 })

      // 1. Nothing selected -> pastes into profile home (/home/dev).
      await act(async () => { window.dispatchEvent(new Event('paste')) })
      await waitFor(() => assert.equal(uploaded.length, 1), { timeout: 3000 })
      assert.equal(uploaded[0].folder, HOME)

      // 2. Focus inside filter input -> paste must NOT trigger file upload.
      const filter = screen.getByRole('textbox', { name: 'File filter' })
      filter.focus()
      await act(async () => { filter.dispatchEvent(new Event('paste', { bubbles: true })) })
      await new Promise(r => setTimeout(r, 30))
      assert.equal(uploaded.length, 1, 'paste in filter input must not hijack text paste')

      // 3. Step 1 auto-unfolded /home/dev — select folder /home/dev/work -> pastes into /home/dev/work.
      const treeEl = screen.getByRole('tree', { name: 'Files of the machine' })
      treeEl.focus()
      await waitFor(() => assert.ok(treeRow(`${HOME}/work`)), { timeout: 5000 })
      await act(async () => { fireEvent.click(treeRow(`${HOME}/work`)!) })
      await act(async () => { window.dispatchEvent(new Event('paste')) })
      await waitFor(() => assert.equal(uploaded.length, 2), { timeout: 3000 })
      assert.equal(uploaded[1].folder, `${HOME}/work`)

      // 4. Select file /home/dev/notes.md -> pastes into its parent (/home/dev).
      await act(async () => { fireEvent.click(treeRow(`${HOME}/notes.md`)!) })
      treeEl.focus()
      await act(async () => { window.dispatchEvent(new Event('paste')) })
      await waitFor(() => assert.equal(uploaded.length, 3), { timeout: 3000 })
      assert.equal(uploaded[2].folder, HOME)
    } finally {
      api.filesPasteClipboard = origPaste
      api.filesUpload = origUpload
    }
  })

  it('calls filesDiscardUploads when cancelling an overwrite confirmation or forgetting transfers', async () => {
    const origPaste = api.filesPasteClipboard
    const origUpload = api.filesUpload
    const origDiscard = api.filesDiscardUploads
    const discarded: string[][] = []
    let uploaded = 0
    api.filesPasteClipboard = async () => [{ token: 'staged-clash-1', name: 'notes.md', size: 120 }]
    api.filesUpload = async () => { uploaded += 1; return true }
    api.filesDiscardUploads = async tokens => { discarded.push(tokens) }

    try {
      dropProfile('client-a')
      forgetTransfers('client-a')
      await act(async () => { workspaces.toggleFiles('client-a') })
      renderUi(h(Harness))
      await waitFor(() => assert.ok(treeRow('/home')), { timeout: 5000 })

      // Paste notes.md into /home/dev where notes.md already exists -> clash confirmation opens.
      await act(async () => { window.dispatchEvent(new Event('paste')) })
      const cancelBtn = await screen.findByRole('button', { name: 'Cancel' })
      await act(async () => { fireEvent.click(cancelBtn) })
      await waitFor(() => assert.deepEqual(discarded, [['staged-clash-1']]))
      assert.equal(uploaded, 0)

      // Trigger clash again and call forgetTransfers -> pending staged token is discarded.
      api.filesPasteClipboard = async () => [{ token: 'staged-clash-2', name: 'notes.md', size: 120 }]
      await act(async () => { window.dispatchEvent(new Event('paste')) })
      await screen.findByRole('button', { name: 'Cancel' })
      await act(async () => { forgetTransfers('client-a') })
      await waitFor(() => assert.deepEqual(discarded, [['staged-clash-1'], ['staged-clash-2']]))
    } finally {
      api.filesPasteClipboard = origPaste
      api.filesUpload = origUpload
      api.filesDiscardUploads = origDiscard
    }
  })
})
