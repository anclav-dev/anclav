/* Integration of `FilesWorkspace`, `TerminalDrawer`, `CloseGuard`, and
   `ProfileTopBar` over the sample core: opening files from the tree,
   splitting/maximizing terminals in the bottom drawer, stopped-machine
   placeholder, asking before ending a running shell, and clean `ProfileTopBar`
   with zero background tab pill clutter. */
import { strict as assert } from 'node:assert'
import { after, before, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { CloseGuard } from '../src/app/CloseGuard.tsx'
import { FilesWorkspace } from '../src/app/FilesWorkspace.tsx'
import { ProfileTopBar } from '../src/app/ProfileTopBar.tsx'
import { TerminalDrawer } from '../src/app/TerminalDrawer.tsx'
import {
  closeTerminalTab, dropProfile, useWorkspace, workspaceNow, workspaces,
} from '../src/app/workspace-mode-store.ts'
import { ControlHubModules } from '../src/features/profile/ControlHubModules.tsx'
import { runningShells } from '../src/features/terminal/registry.ts'
import { api } from '../src/shared/api.ts'

const HOME = '/home/dev'

const observer = Object.getOwnPropertyDescriptor(globalThis, 'IntersectionObserver')
before(() => { Reflect.deleteProperty(globalThis, 'IntersectionObserver') })
after(() => { if (observer) Object.defineProperty(globalThis, 'IntersectionObserver', observer) })

function Shell({ profile }: { profile: string }) {
  const ws = useWorkspace(profile)
  return h('div', null,
    ws.surface === 'files' ? h(FilesWorkspace, { profile, files: ws.files }) : null,
    ws.terminal.open ? h(TerminalDrawer, { profile, terminal: ws.terminal }) : null,
    h(CloseGuard),
  )
}

describe('FilesWorkspace, TerminalDrawer, and CloseGuard', () => {
  it('opens files in FilesWorkspace with preview/pinning, Reveal in tree, and empty hint on close', async () => {
    dropProfile('client-a')
    await act(async () => { workspaces.toggleFiles('client-a') })
    renderUi(h(Shell, { profile: 'client-a' }))

    await waitFor(() => assert.ok(document.querySelector('[data-tree-path="/home"]')), { timeout: 5000 })
    await act(async () => { fireEvent.click(document.querySelector('[data-tree-path="/home"]')!) })
    await waitFor(() => assert.ok(document.querySelector(`[data-tree-path="${HOME}"]`)), { timeout: 5000 })
    await act(async () => { fireEvent.click(document.querySelector(`[data-tree-path="${HOME}"]`)!) })
    await waitFor(() => assert.ok(document.querySelector(`[data-tree-path="${HOME}/main.rs"]`)), { timeout: 5000 })

    await act(async () => { fireEvent.click(document.querySelector(`[data-tree-path="${HOME}/main.rs"]`)!) })
    await waitFor(() => assert.ok(screen.getByRole('tab', { name: 'main.rs' })), { timeout: 5000 })
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Reveal in tree' })), { timeout: 5000 })
    assert.ok(screen.getByRole('button', { name: 'Copy to this computer…' }))
    assert.ok(document.querySelector(`[data-file-tab="${HOME}/main.rs"] .italic`))

    await act(async () => { fireEvent.doubleClick(screen.getByRole('tab', { name: 'main.rs' })) })
    assert.equal(document.querySelector(`[data-file-tab="${HOME}/main.rs"] .italic`), null)
    await act(async () => { fireEvent.click(document.querySelector(`[data-tree-path="${HOME}/config.json"]`)!) })
    await waitFor(() => assert.ok(screen.getByRole('tab', { name: 'config.json' })), { timeout: 5000 })

    await userClick(screen.getByRole('button', { name: 'Reveal in tree' }))
    await waitFor(() => assert.equal(document.querySelector(`[data-tree-path="${HOME}/config.json"]`)?.getAttribute('aria-selected'), 'true'), { timeout: 5000 })

    await act(async () => { workspaces.closeFile('client-a', `${HOME}/config.json`) })
    await userClick(screen.getByRole('button', { name: 'Close “main.rs”' }))
    await waitFor(() => assert.ok(screen.getByText('Select a file to preview or edit')))
    assert.deepEqual(workspaceNow('client-a').files.tabs, [])
  })

  it('splits into 2 side-by-side terminals in 1 click, unsplits preserving tabs, and maximizes/restores', async () => {
    dropProfile('client-b')
    renderUi(h(Shell, { profile: 'client-b' }))
    await act(async () => { workspaces.toggleTerminal('client-b') })
    assert.ok(screen.getByRole('tab', { name: 'Terminal 1' }))

    // 1-click Split creates Terminal 2 and renders both side-by-side.
    await userClick(screen.getByRole('button', { name: 'Split terminal' }))
    assert.equal(workspaceNow('client-b').terminal.splitSlot, 2)
    assert.ok(document.querySelector('[data-terminal-split]'))
    assert.ok(screen.getByRole('tab', { name: 'Terminal 2' }))

    // Unsplit returns to single pane while keeping Terminal 2 in the tab strip.
    await userClick(screen.getByRole('button', { name: 'Unsplit terminal' }))
    assert.equal(workspaceNow('client-b').terminal.splitSlot, null)
    assert.deepEqual(workspaceNow('client-b').terminal.tabs, [1, 2])

    // Maximize & Restore toggle cleanly.
    await userClick(screen.getByRole('button', { name: 'Maximize terminal' }))
    assert.equal(workspaceNow('client-b').terminal.maximized, true)
    await userClick(screen.getByRole('button', { name: 'Restore terminal size' }))
    assert.equal(workspaceNow('client-b').terminal.maximized, false)
    dropProfile('client-b')
  })

  it('shows a calm stopped-machine placeholder inside FilesWorkspace', async () => {
    dropProfile('personal')
    await act(async () => { workspaces.toggleFiles('personal') })
    renderUi(h(Shell, { profile: 'personal' }))
    await waitFor(() => assert.ok(screen.getByText('Machine is stopped')), { timeout: 3000 })
    assert.ok(screen.getByRole('button', { name: 'Start' }))
  })

  it('asks before a running shell ends with its terminal tab', async () => {
    dropProfile('client-c')
    renderUi(h(CloseGuard))
    await act(async () => { workspaces.toggleTerminal('client-c') })
    runningShells.add('client-c')
    await act(async () => { closeTerminalTab('client-c', 1) })
    assert.ok(await screen.findByText('End the shell?'))
    await userClick(screen.getByRole('button', { name: 'End the shell' }))
    await waitFor(() => assert.deepEqual(workspaceNow('client-c').terminal.tabs, []))
    runningShells.delete('client-c')
  })

  it('shows active profile modules in ControlHubModules and keeps ProfileTopBar free of background tab pills', async () => {
    const detail = await api.getProfile('client-a')
    const picked: string[] = []
    const modView = renderUi(h(ControlHubModules, { profile: detail, running: true, onOpen: s => picked.push(s) }))
    assert.equal(screen.queryByRole('button', { name: 'Terminal' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Explorer' }), null)
    await userClick(within(modView.container).getByRole('button', { name: /AI Agents/ }))
    assert.deepEqual(picked, ['providers'])
    modView.unmount()

    const pBar = renderUi(h(ProfileTopBar, {
      profileId: 'client-a',
      profile: detail,
      surface: 'files',
      terminalOpen: true,
      onFiles: () => {},
      onTerminal: () => {},
    }))
    assert.equal(within(pBar.container).queryByRole('group', { name: 'Open tabs' }), null, 'no background tab pills in ProfileTopBar')
    assert.equal(within(pBar.container).getByRole('button', { name: 'Explorer' }).getAttribute('aria-pressed'), 'true')
    assert.equal(within(pBar.container).getByRole('button', { name: /Terminal/ }).getAttribute('aria-pressed'), 'true')
    pBar.unmount()
  })
})
