/* Profile folders in the UI: Telegram-style Overview folder tabs, collapsible
   Sidebar folder groups (with persisted collapse state and right-click menu),
   and ⌘K ProfileSwitcher folder tags + folder-name matching. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ProfileSwitcher } from '../src/app/ProfileSwitcher.tsx'
import { MachinesSection } from '../src/features/profiles/OverviewMachines.tsx'
import { ProfilesSection } from '../src/features/profiles/index.ts'
import type { FolderColor, ProfileFolder, ProfileSummary } from '../src/shared/api-types.ts'
import { STORAGE_KEYS, readStored, removeStored } from '../src/shared/storage.ts'
import { ContextMenuHost } from '../src/shared/ui/context-menu.tsx'
import { FolderColorPicker } from '../src/shared/ui/folder-tag.tsx'

const noop = () => {}

const SAMPLE_FOLDERS: ProfileFolder[] = [
  { id: 'f00000000001', name: 'Work', color: 1 },
  { id: 'f00000000002', name: 'Personal', color: 3 },
]

const SAMPLE_PROFILES: ProfileSummary[] = [
  { id: 'client-a', name: 'Client A', state: 'running', exit: 'socks5', hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }, projects: 0, browserCap: 'ready', folder: 'f00000000001' },
  { id: 'personal', name: 'Personal', state: 'stopped', exit: 'wireguard', hardware: { cpu: 'Cortex-A76', cores: 4, memoryMib: 8192 }, projects: 0, browserCap: 'notInstalled', folder: 'f00000000002' },
  { id: 'scratch', name: 'Scratch', state: 'stopped', exit: 'none', hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }, projects: 0, browserCap: 'notInstalled' },
]

describe('profile folders', () => {
  afterEach(() => {
    removeStored(STORAGE_KEYS.sidebarCollapsedFolders)
  })

  it('filters Overview machines by folder tab and shows tags under All', async () => {
    renderUi(h(MachinesSection, {
      profiles: SAMPLE_PROFILES,
      folders: SAMPLE_FOLDERS,
      overview: null,
      stats: null,
      addresses: {},
      now: 1_700_000_000,
      sort: 'name',
      onSort: noop,
      onOpen: noop,
      onNew: noop,
    }))

    assert.ok(screen.getByRole('tab', { name: /All/ }))
    const workTab = screen.getByRole('tab', { name: /Work/ })
    assert.ok(workTab.querySelector('svg'), 'folder tab renders a FolderIcon instead of a square dot')
    assert.ok(screen.getByRole('button', { name: 'Client A' }))
    assert.ok(screen.getByRole('button', { name: 'Scratch' }))

    await userClick(workTab)
    assert.ok(screen.getByRole('button', { name: 'Client A' }))
    assert.equal(screen.queryByRole('button', { name: 'Scratch' }), null)
  })

  it('matches folder names in the ⌘K switcher and renders folder tags', async () => {
    renderUi(h(ProfileSwitcher, { open: true, onOpenChange: noop, onPick: noop }))
    await waitFor(() => assert.ok(screen.getByRole('option', { name: /Client A.*Work/ })), { timeout: 3000 })

    const input = screen.getByRole('textbox')
    await act(async () => {
      fireEvent.change(input, { target: { value: 'work' } })
    })

    const options = screen.getAllByRole('option')
    assert.equal(options.length, 1)
    assert.match(options[0].getAttribute('aria-label') ?? '', /Client A.*Work/)
  })

  it('collapses sidebar folder groups and persists collapsed ids to storage', async () => {
    renderUi(h('div', null, h(ContextMenuHost), h(ProfilesSection, { selectedId: null, onSelect: noop, onNew: noop })))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: /Work/ })), { timeout: 3000 })

    const toggle = screen.getByRole('button', { name: /Work/ })
    assert.equal(toggle.getAttribute('aria-expanded'), 'true')
    assert.ok(screen.getByRole('button', { name: 'Client A, Running' }))

    await userClick(toggle)
    assert.equal(toggle.getAttribute('aria-expanded'), 'false')
    assert.equal(screen.queryByRole('button', { name: 'Client A, Running' }), null)
    const saved = JSON.parse(readStored(STORAGE_KEYS.sidebarCollapsedFolders) ?? '[]') as string[]
    assert.equal(saved.length, 1)

    // Re-expand and verify right-click offers Move to folder.
    await userClick(toggle)
    const row = screen.getByRole('button', { name: 'Client A, Running' })
    const event = new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 20, clientY: 20 })
    await act(async () => { row.dispatchEvent(event) })
    assert.equal(event.defaultPrevented, true)
    assert.ok(await screen.findByRole('menuitem', { name: 'Move to folder' }))
  })

  it('supports roving tabindex and arrow-key navigation in FolderColorPicker', async () => {
    const picked: FolderColor[] = []
    function Harness() {
      const [color, setColor] = useState<FolderColor>(1)
      return h(FolderColorPicker, {
        value: color,
        onChange: next => { picked.push(next); setColor(next) },
        label: 'Folder colour',
      })
    }
    renderUi(h(Harness))
    const radios = screen.getAllByRole('radio')
    assert.equal(radios.length, 8)
    assert.equal(radios[0].getAttribute('tabindex'), '0')
    assert.equal(radios[1].getAttribute('tabindex'), '-1')

    await act(async () => {
      radios[0].focus()
      fireEvent.keyDown(radios[0], { key: 'ArrowRight' })
    })
    assert.deepEqual(picked, [2])
    assert.equal(document.activeElement, radios[1])
    assert.equal(radios[1].getAttribute('tabindex'), '0')
    assert.equal(radios[0].getAttribute('tabindex'), '-1')

    await act(async () => {
      fireEvent.keyDown(radios[1], { key: 'ArrowLeft' })
    })
    assert.deepEqual(picked, [2, 1])
    assert.equal(document.activeElement, radios[0])
  })
})
