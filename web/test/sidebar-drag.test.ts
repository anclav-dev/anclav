/* Sidebar profile drag-and-drop tests (WKWebView-safe HTML5 DnD):
   - outer row `<div>` carries `draggable` (not inner `<button>`), no click fired;
   - visual `draggingId` defers via `requestAnimationFrame` so `dragstart` never
     mutates DOM synchronously;
   - `dragenter` + `dragover` both call `preventDefault()` for valid targets;
   - dragging out of a folder onto ungrouped list, onto empty container space,
     and onto the explicit drop zone all call `onDropToFolder(id, null)`;
   - folder-to-folder and same-folder drags stop propagation so they never bubble
     to the outer ungrouped drop zone;
   - external drags (e.g. Finder files) are rejected everywhere. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, waitFor } from './render.ts'
import { SidebarProfileGroups } from '../src/features/profiles/SidebarProfileGroups.tsx'
import type { SidebarRowActions } from '../src/features/profiles/SidebarProfileRow.tsx'
import type { ProfileFolder, ProfileSummary } from '../src/shared/api-types.ts'
import { groupProfiles } from '../src/shared/profile-org.ts'

const noop = () => {}

const FOLDERS: ProfileFolder[] = [
  { id: 'f1', name: 'Work', color: 1 },
  { id: 'f2', name: 'Personal', color: 3 },
]

function profile(id: string, name: string, folder?: string): ProfileSummary {
  return {
    id,
    name,
    state: 'stopped',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 },
    projects: 0,
    browserCap: 'notInstalled',
    folder,
  }
}

const ACTIONS: SidebarRowActions = {
  pinned: new Set(),
  folders: FOLDERS,
  onTogglePin: noop,
  onRenameProfile: noop,
  onEditAppearance: noop,
  onCreateFolder: noop,
  onDeleteProfile: noop,
  onEditFolder: noop,
  onDeleteFolder: noop,
}

function makeDataTransfer(initial?: Record<string, string>) {
  const data = new Map<string, string>(Object.entries(initial ?? {}))
  return {
    effectAllowed: 'move',
    dropEffect: 'none',
    get types() { return [...data.keys()] },
    setData(type: string, value: string) { data.set(type, value) },
    getData(type: string) { return data.get(type) ?? '' },
  }
}

function makeDragEvent(type: string, dataTransfer: ReturnType<typeof makeDataTransfer>): Event {
  const ev = new Event(type, { bubbles: true, cancelable: true })
  Object.defineProperty(ev, 'dataTransfer', { value: dataTransfer })
  return ev
}

function mountGroups(
  profiles: ProfileSummary[],
  onDropToFolder: (profileId: string, folderId: string | null) => void,
  onSelect: () => void = noop,
) {
  const groups = groupProfiles(profiles, FOLDERS, 'folders', 'name')
  return renderUi(h(SidebarProfileGroups, {
    groups,
    groupBy: 'folders',
    folders: FOLDERS,
    collapsed: new Set<string>(),
    profileSlots: new Map<string, number>(),
    selectedId: null,
    actions: ACTIONS,
    onToggleGroup: noop,
    onSelect,
    onDropToFolder,
  }))
}

describe('SidebarProfileGroups drag-and-drop', () => {
  it('attaches draggable to the outer row div, defers drop-zone mount past dragstart, and drops onto ungrouped list', async () => {
    const drops: Array<[string, string | null]> = []
    let selects = 0
    mountGroups(
      [profile('a', 'Alpha', 'f1'), profile('b', 'Beta')],
      (id, folderId) => drops.push([id, folderId]),
      () => { selects += 1 },
    )

    const alphaRow = document.querySelector<HTMLElement>('[data-profile-id="a"]')
    assert.ok(alphaRow)
    assert.equal(alphaRow.getAttribute('draggable'), 'true')
    const alphaBtn = alphaRow.querySelector('button')
    assert.ok(alphaBtn)
    assert.equal(alphaBtn.getAttribute('draggable'), null, 'inner button must not be draggable')

    const dt = makeDataTransfer()
    await act(async () => {
      fireEvent.dragStart(alphaRow, { dataTransfer: dt })
    })
    // Drop zone mounts asynchronously via requestAnimationFrame, not synchronously inside dragstart.
    await waitFor(() => assert.ok(document.querySelector('[data-drop-zone="ungrouped"]')))

    const ungroupedList = document.querySelector<HTMLElement>('[data-drop-zone="ungrouped-list"]')
    assert.ok(ungroupedList)
    const enterEv = makeDragEvent('dragenter', dt)
    const overEv = makeDragEvent('dragover', dt)
    const dropEv = makeDragEvent('drop', dt)
    await act(async () => {
      ungroupedList.dispatchEvent(enterEv)
      ungroupedList.dispatchEvent(overEv)
      ungroupedList.dispatchEvent(dropEv)
      fireEvent.dragEnd(alphaRow, { dataTransfer: dt })
    })

    assert.equal(enterEv.defaultPrevented, true, 'dragenter must call preventDefault for WebKit')
    assert.equal(overEv.defaultPrevented, true, 'dragover must call preventDefault for WebKit')
    assert.equal(dt.dropEffect, 'move')
    assert.deepEqual(drops, [['a', null]])
    assert.equal(selects, 0)
  })

  it('allows dragging a foldered profile onto empty container space and onto the explicit remove drop zone', async () => {
    const drops: Array<[string, string | null]> = []
    // All profiles are inside folders (zero ungrouped profiles rendered).
    mountGroups(
      [profile('a', 'Alpha', 'f1'), profile('b', 'Beta', 'f2')],
      (id, folderId) => drops.push([id, folderId]),
    )

    const alphaRow = document.querySelector<HTMLElement>('[data-profile-id="a"]')
    const outerContainer = document.querySelector<HTMLElement>('[data-drop-zone="profiles-list"]')
    assert.ok(alphaRow && outerContainer)

    // 1. Drop directly on outer empty space below folders.
    const dt1 = makeDataTransfer()
    const enterOuter = makeDragEvent('dragenter', dt1)
    const overOuter = makeDragEvent('dragover', dt1)
    const dropOuter = makeDragEvent('drop', dt1)
    await act(async () => {
      fireEvent.dragStart(alphaRow, { dataTransfer: dt1 })
      outerContainer.dispatchEvent(enterOuter)
      outerContainer.dispatchEvent(overOuter)
      outerContainer.dispatchEvent(dropOuter)
      fireEvent.dragEnd(alphaRow, { dataTransfer: dt1 })
    })
    assert.equal(enterOuter.defaultPrevented, true)
    assert.equal(overOuter.defaultPrevented, true)
    assert.deepEqual(drops, [['a', null]])

    // 2. Drop on the explicit «Drop here to remove from folder» zone.
    const dt2 = makeDataTransfer()
    await act(async () => {
      fireEvent.dragStart(alphaRow, { dataTransfer: dt2 })
    })
    await waitFor(() => assert.ok(document.querySelector('[data-drop-zone="ungrouped"]')))
    const explicitZone = document.querySelector<HTMLElement>('[data-drop-zone="ungrouped"]')
    assert.ok(explicitZone)
    const enterZone = makeDragEvent('dragenter', dt2)
    const overZone = makeDragEvent('dragover', dt2)
    const dropZone = makeDragEvent('drop', dt2)
    await act(async () => {
      explicitZone.dispatchEvent(enterZone)
      explicitZone.dispatchEvent(overZone)
      explicitZone.dispatchEvent(dropZone)
      fireEvent.dragEnd(alphaRow, { dataTransfer: dt2 })
    })
    assert.equal(enterZone.defaultPrevented, true)
    assert.equal(overZone.defaultPrevented, true)
    assert.deepEqual(drops, [['a', null], ['a', null]])
  })

  it('moves folder-to-folder without bubbling and treats same-folder and external drags as no-ops', async () => {
    const drops: Array<[string, string | null]> = []
    mountGroups(
      [profile('a', 'Alpha', 'f1'), profile('b', 'Beta', 'f2'), profile('u', 'Ungrouped')],
      (id, folderId) => drops.push([id, folderId]),
    )

    const alphaRow = document.querySelector<HTMLElement>('[data-profile-id="a"]')
    const ungroupedRow = document.querySelector<HTMLElement>('[data-profile-id="u"]')
    const folder1 = document.querySelector<HTMLElement>('[data-drop-folder-id="f1"]')
    const folder2 = document.querySelector<HTMLElement>('[data-drop-folder-id="f2"]')
    const outer = document.querySelector<HTMLElement>('[data-drop-zone="profiles-list"]')
    const ungroupedList = document.querySelector<HTMLElement>('[data-drop-zone="ungrouped-list"]')
    assert.ok(alphaRow && ungroupedRow && folder1 && folder2 && outer && ungroupedList)

    // Folder A -> Folder B: fires once with 'f2', never bubbles to outer ungrouped zone.
    const dtMove = makeDataTransfer()
    const enterF2 = makeDragEvent('dragenter', dtMove)
    const overF2 = makeDragEvent('dragover', dtMove)
    const dropF2 = makeDragEvent('drop', dtMove)
    await act(async () => {
      fireEvent.dragStart(alphaRow, { dataTransfer: dtMove })
      folder2.dispatchEvent(enterF2)
      folder2.dispatchEvent(overF2)
      folder2.dispatchEvent(dropF2)
      fireEvent.dragEnd(alphaRow, { dataTransfer: dtMove })
    })
    assert.equal(enterF2.defaultPrevented, true)
    assert.equal(overF2.defaultPrevented, true)
    assert.deepEqual(drops, [['a', 'f2']])

    // Folder A -> Folder A (same folder): must NOT bubble to outer ungrouped zone and must NOT drop!
    const dtSame = makeDataTransfer()
    const overSame = makeDragEvent('dragover', dtSame)
    const dropSame = makeDragEvent('drop', dtSame)
    await act(async () => {
      fireEvent.dragStart(alphaRow, { dataTransfer: dtSame })
      folder1.dispatchEvent(overSame)
      folder1.dispatchEvent(dropSame)
      fireEvent.dragEnd(alphaRow, { dataTransfer: dtSame })
    })
    assert.equal(overSame.defaultPrevented, false)
    assert.deepEqual(drops, [['a', 'f2']])

    // Ungrouped -> Folder A works; hovering ungrouped list / outer is a no-op.
    const dtIn = makeDataTransfer()
    const overUngrouped = makeDragEvent('dragover', dtIn)
    const overF1 = makeDragEvent('dragover', dtIn)
    const dropF1 = makeDragEvent('drop', dtIn)
    await act(async () => {
      fireEvent.dragStart(ungroupedRow, { dataTransfer: dtIn })
      ungroupedList.dispatchEvent(overUngrouped)
      folder1.dispatchEvent(overF1)
      folder1.dispatchEvent(dropF1)
      fireEvent.dragEnd(ungroupedRow, { dataTransfer: dtIn })
    })
    assert.equal(overUngrouped.defaultPrevented, false)
    assert.equal(overF1.defaultPrevented, true)
    assert.deepEqual(drops, [['a', 'f2'], ['u', 'f1']])

    // External Finder drag is ignored everywhere.
    const dtExt = makeDataTransfer({ Files: 'foo.txt' })
    const extOuter = makeDragEvent('dragover', dtExt)
    const extFolder = makeDragEvent('dragover', dtExt)
    await act(async () => {
      outer.dispatchEvent(extOuter)
      folder1.dispatchEvent(extFolder)
    })
    assert.equal(extOuter.defaultPrevented, false)
    assert.equal(extFolder.defaultPrevented, false)
  })

  it('cancels pending requestAnimationFrame on early dragEnd, drop, unmount, and mid-drag canDrag flip', async () => {
    const origRaf = globalThis.requestAnimationFrame
    const origCancel = globalThis.cancelAnimationFrame
    let nextId = 1
    const scheduled = new Map<number, FrameRequestCallback>()
    const cancelled: number[] = []
    globalThis.requestAnimationFrame = cb => {
      const id = nextId++
      scheduled.set(id, cb)
      return id
    }
    globalThis.cancelAnimationFrame = id => {
      cancelled.push(id)
      scheduled.delete(id)
    }

    try {
      const drops: Array<[string, string | null]> = []
      const profiles = [profile('a', 'Alpha', 'f1'), profile('b', 'Beta')]
      const groups = groupProfiles(profiles, FOLDERS, 'folders', 'name')
      const makeProps = (bulkSelectedIds?: ReadonlySet<string>) => ({
        groups,
        groupBy: 'folders' as const,
        folders: FOLDERS,
        collapsed: new Set<string>(),
        profileSlots: new Map<string, number>(),
        selectedId: null,
        bulkSelectedIds,
        actions: ACTIONS,
        onToggleGroup: noop,
        onSelect: noop,
        onDropToFolder: (id: string, folderId: string | null) => drops.push([id, folderId]),
      })
      const view = renderUi(h(SidebarProfileGroups, makeProps()))
      const alphaRow = () => document.querySelector<HTMLElement>('[data-profile-id="a"]')!
      const outer = () => document.querySelector<HTMLElement>('[data-drop-zone="profiles-list"]')!

      // 1. dragEnd before rAF fires cancels the scheduled frame cleanly.
      const dt1 = makeDataTransfer()
      await act(async () => {
        fireEvent.dragStart(alphaRow(), { dataTransfer: dt1 })
        assert.equal(scheduled.size, 1)
        assert.equal(document.querySelector('[data-drop-zone="ungrouped"]'), null)
        fireEvent.dragEnd(alphaRow(), { dataTransfer: dt1 })
      })
      assert.equal(scheduled.size, 0)
      assert.deepEqual(cancelled, [1])

      // 2. drop before rAF fires cancels the scheduled frame and still delivers the drop.
      const dt2 = makeDataTransfer()
      await act(async () => {
        fireEvent.dragStart(alphaRow(), { dataTransfer: dt2 })
        assert.equal(scheduled.size, 1)
        outer().dispatchEvent(makeDragEvent('drop', dt2))
      })
      assert.equal(scheduled.size, 0)
      assert.deepEqual(cancelled, [1, 2])
      assert.deepEqual(drops, [['a', null]])

      // 3. canDrag flipping false mid-drag (entering bulk mode) clears draggingId/dropTarget & cancels rAF.
      const dt3 = makeDataTransfer()
      await act(async () => {
        fireEvent.dragStart(alphaRow(), { dataTransfer: dt3 })
        const cb = scheduled.get(3)
        scheduled.delete(3)
        cb?.(0)
      })
      assert.ok(document.querySelector('[data-drop-zone="ungrouped"]'))
      await act(async () => {
        view.rerender(h(SidebarProfileGroups, makeProps(new Set(['a']))))
      })
      assert.equal(document.querySelector('[data-drop-zone="ungrouped"]'), null)

      // 4. Re-enabling canDrag keeps drag state cleared; unmount before rAF cancels the pending frame.
      await act(async () => {
        view.rerender(h(SidebarProfileGroups, makeProps()))
      })
      assert.equal(document.querySelector('[data-drop-zone="ungrouped"]'), null)
      const dt4 = makeDataTransfer()
      await act(async () => {
        fireEvent.dragStart(alphaRow(), { dataTransfer: dt4 })
        assert.equal(scheduled.size, 1)
      })
      await act(async () => {
        view.unmount()
      })
      assert.equal(scheduled.size, 0)
      assert.equal(cancelled.at(-1), 4)
    } finally {
      globalThis.requestAnimationFrame = origRaf
      globalThis.cancelAnimationFrame = origCancel
    }
  })
})
