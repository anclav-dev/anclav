/* A profile's «Events» (ADR 0026): paginated 5-row list on its Overview with a
   compact Geist pagination bar underneath, each row a sentence with its time
   and, when it has them, details behind «More»; read again when the core says
   the list changed, clamping or resetting the page so an empty out-of-range
   page never appears. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type MachineEventRow } from '../src/shared/api.ts'
import { EventsSection } from '../src/features/profile/EventsSection.tsx'
import {
  clampPage, PAGE_SIZE, pageCount, paginationTokens, slicePage,
} from '../src/features/profile/events-pagination.ts'
import { eventTime, eventTone, eventWords } from '../src/features/profile/event-words.ts'

const NOW = 1_765_000_000

/** Serves `eventsByProfile` and hands back «the list changed». */
function serving(eventsByProfile: Record<string, MachineEventRow[]>) {
  const original = { list: api.machineEvents, on: api.onMachineEvents }
  let listener: ((id: string) => void) | null = null
  const state: Record<string, MachineEventRow[]> = { ...eventsByProfile }
  api.machineEvents = (id, limit) => Promise.resolve((state[id] ?? []).slice(0, limit))
  api.onMachineEvents = l => {
    listener = l
    return () => { listener = null }
  }
  return {
    change(id: string, next: MachineEventRow[]) {
      state[id] = next
      listener?.(id)
    },
    restore() {
      api.machineEvents = original.list
      api.onMachineEvents = original.on
    },
  }
}

describe('events pagination helpers', () => {
  it('computes page counts, clamps out-of-range pages, and slices without empty pages', () => {
    assert.equal(PAGE_SIZE, 10)
    assert.equal(pageCount(0), 1)
    assert.equal(pageCount(10), 1)
    assert.equal(pageCount(11), 2)
    assert.equal(pageCount(35), 4)

    assert.equal(clampPage(0, 4), 1)
    assert.equal(clampPage(-3, 4), 1)
    assert.equal(clampPage(99, 4), 4)

    const empty = slicePage([], 3)
    assert.deepEqual(empty, { items: [], page: 1, totalPages: 1, from: 0, to: 0 })

    const rows = Array.from({ length: 35 }, (_, i) => i + 1)
    assert.deepEqual(slicePage(rows, 1), { items: [1, 2, 3, 4, 5, 6, 7, 8, 9, 10], page: 1, totalPages: 4, from: 1, to: 10 })
    assert.deepEqual(slicePage(rows, 4), { items: [31, 32, 33, 34, 35], page: 4, totalPages: 4, from: 31, to: 35 })
    // Out-of-range page clamps to the last valid page instead of returning an empty slice.
    assert.deepEqual(slicePage(rows, 9), { items: [31, 32, 33, 34, 35], page: 4, totalPages: 4, from: 31, to: 35 })

    // Shrinking rows clamps cleanly to the new last page.
    const shrunk = slicePage(rows.slice(0, 12), 4)
    assert.deepEqual(shrunk, { items: [11, 12], page: 2, totalPages: 2, from: 11, to: 12 })
  })

  it('produces fixed-slot pagination tokens so Previous/Next controls never shift horizontally', () => {
    assert.deepEqual(paginationTokens(1, 1), [1])
    assert.deepEqual(paginationTokens(2, 5), [1, 2, 3, 4, 5])
    assert.deepEqual(paginationTokens(4, 7), [1, 2, 3, 4, 5, 6, 7])
    assert.deepEqual(paginationTokens(1, 10), [1, 2, 3, 4, 5, 'ellipsis', 10])
    assert.deepEqual(paginationTokens(4, 10), [1, 2, 3, 4, 5, 'ellipsis', 10])
    assert.deepEqual(paginationTokens(5, 10), [1, 'ellipsis', 4, 5, 6, 'ellipsis', 10])
    assert.deepEqual(paginationTokens(6, 10), [1, 'ellipsis', 5, 6, 7, 'ellipsis', 10])
    assert.deepEqual(paginationTokens(7, 10), [1, 'ellipsis', 6, 7, 8, 9, 10])
    assert.deepEqual(paginationTokens(10, 10), [1, 'ellipsis', 6, 7, 8, 9, 10])
    for (let p = 1; p <= 10; p++) {
      assert.equal(paginationTokens(p, 10).length, 7, `page ${p} of 10 keeps 7 fixed slots`)
    }
  })
})

describe('machine events', () => {
  it('paginates 10 rows per page, clamps when rows shrink, and resets when profileId changes', async () => {
    const core = serving({
      work: [{ at: NOW, kind: 'started', facts: { by: 'you' } }],
      other: Array.from({ length: 12 }, (_, i) => ({ at: NOW - i, kind: 'restarted' })),
    })
    try {
      const view = renderUi(h(EventsSection, { profileId: 'work' }))
      await waitFor(() => assert.ok(screen.getByText('Machine started')))
      assert.equal(screen.queryByRole('navigation', { name: 'Events pages' }), null)

      // 23 events -> 3 pages (10 + 10 + 3).
      const many: MachineEventRow[] = Array.from({ length: 22 }, (_, i) => ({ at: NOW - i, kind: 'exit_back' }))
      await act(async () => {
        core.change('work', [{ at: NOW + 1, kind: 'stopped', facts: { by: 'idle' } }, ...many])
      })
      await waitFor(() => assert.ok(screen.getByText('1–10 / 23')))
      assert.ok(screen.getByText('Machine stopped: nothing in it was used for a while'))
      assert.equal(screen.getAllByText('The exit connects again').length, 9)

      const prevBtn = screen.getByRole('button', { name: 'Previous page' }) as HTMLButtonElement
      const nextBtn = screen.getByRole('button', { name: 'Next page' }) as HTMLButtonElement
      assert.equal(prevBtn.disabled, true)
      assert.equal(nextBtn.disabled, false)
      assert.equal(screen.getByRole('button', { name: 'Page 1' }).getAttribute('aria-current'), 'page')

      // Jump to page 3 (last page: 3 rows).
      await userClick(screen.getByRole('button', { name: 'Page 3' }))
      assert.ok(screen.getByText('21–23 / 23'))
      assert.equal(screen.getAllByText('The exit connects again').length, 3)
      assert.equal(prevBtn.disabled, false)
      assert.equal(nextBtn.disabled, true)
      assert.equal(screen.getByRole('button', { name: 'Page 3' }).getAttribute('aria-current'), 'page')

      // Shrink list from 23 to 12 events -> clamps from page 3 to page 2 (never an empty page).
      await act(async () => {
        core.change('work', many.slice(0, 12))
      })
      await waitFor(() => assert.ok(screen.getByText('11–12 / 12')))
      assert.equal(screen.getAllByText('The exit connects again').length, 2)
      assert.equal(screen.getByRole('button', { name: 'Page 2' }).getAttribute('aria-current'), 'page')

      // Switch profile -> resets to page 1.
      view.rerender(h(EventsSection, { profileId: 'other' }))
      await waitFor(() => assert.ok(screen.getByText('1–10 / 12')))
      assert.equal(screen.getAllByText('Machine restarted').length, 10)
      assert.equal(screen.getByRole('button', { name: 'Page 1' }).getAttribute('aria-current'), 'page')
    } finally {
      core.restore()
    }
  })

  it('folds the details out under «More» without leaking open state across pages', async () => {
    const rows: MachineEventRow[] = Array.from({ length: 11 }, (_, i) => ({
      at: NOW, kind: 'start_failed', detail: `detail-${i + 1}`,
    }))
    const core = serving({ work: rows })
    try {
      renderUi(h(EventsSection, { profileId: 'work' }))
      await waitFor(() => assert.ok(screen.getByText('1–10 / 11')))
      assert.equal(screen.queryByText('detail-1'), null)
      await userClick(screen.getAllByText('More')[0])
      assert.ok(screen.getByText('detail-1'))

      // Switching to page 2 must NOT carry over row 0's expanded state.
      await userClick(screen.getByRole('button', { name: 'Next page' }))
      assert.ok(screen.getByText('11–11 / 11'))
      assert.equal(screen.queryByText('detail-11'), null)
    } finally {
      core.restore()
    }
  })

  it('says when nothing happened yet', async () => {
    const core = serving({ work: [] })
    try {
      renderUi(h(EventsSection, { profileId: 'work' }))
      await waitFor(() => assert.ok(screen.getByText('Nothing has happened yet.')))
    } finally {
      core.restore()
    }
  })

  it('exposes hidden BiDi characters in tool_ran event detail via VisibleText', async () => {
    const core = serving({
      work: [{
        at: NOW,
        kind: 'tool_ran',
        facts: { tool: 'cargo', project: 'demo', result: 'succeeded' },
        detail: 'build \u202E--release',
      }],
    })
    try {
      renderUi(h(EventsSection, { profileId: 'work' }))
      await waitFor(() => assert.ok(screen.getByText('More')))
      await userClick(screen.getByText('More'))
      assert.ok(screen.getByText('U+202E'))
    } finally {
      core.restore()
    }
  })
})

describe('event words', () => {
  it('word every kind with its facts', () => {
    assert.equal(eventWords({ at: 0, kind: 'harness_updated', facts: { harness: 'Claude Code', version: '1.0.31' } }),
      'Claude Code updated to 1.0.31')
    assert.equal(eventWords({ at: 0, kind: 'sync_conflict', facts: { project: 'app', count: '2' } }),
      'app: 2 files changed on both sides')
    assert.equal(eventWords({ at: 0, kind: 'memory_returned', count: 3 }), 'Gave memory back to the computer 3 times')
    assert.equal(eventWords({ at: 0, kind: 'exit_changed', facts: { exit: 'socks5', later: 'yes' } }),
      'Exit changed to SOCKS5 proxy: applies after a restart')
    assert.equal(eventWords({ at: 0, kind: 'started', facts: { by: 'ssh' } }), 'SSH connection started the machine')
    assert.equal(eventWords({ at: 0, kind: 'started', facts: { by: 'cli' } }), 'Machine started from the command line')
    assert.equal(eventWords({ at: 0, kind: 'started', facts: { by: 'outside' } }), 'Machine started')
    assert.equal(eventWords({ at: 0, kind: 'started', facts: { by: 'you' } }), 'Machine started')
    assert.equal(eventWords({ at: 0, kind: 'started' }), 'Machine started')
    assert.equal(eventWords({ at: 0, kind: 'stopped', facts: { by: 'crash' } }), 'Machine stopped after a crash')
  })

  it('colour only what reports a problem', () => {
    assert.equal(eventTone({ at: 0, kind: 'stopped', facts: { by: 'crash' } }), 'destructive')
    assert.equal(eventTone({ at: 0, kind: 'stopped', facts: { by: 'idle' } }), 'plain')
    assert.equal(eventTone({ at: 0, kind: 'exit_down', facts: { why: 'refused' } }), 'warning')
    assert.equal(eventTone({ at: 0, kind: 'privacy_checked', facts: { findings: '0' } }), 'plain')
  })

  it('give the clock today, «yesterday» before, the date earlier', () => {
    const now = new Date(2026, 11, 10, 15, 0)
    const at = (d: Date) => d.getTime() / 1000
    assert.equal(eventTime(at(new Date(2026, 11, 10, 9, 5)), now), '09:05')
    assert.equal(eventTime(at(new Date(2026, 11, 9, 23, 59)), now), 'yesterday 23:59')
    assert.match(eventTime(at(new Date(2026, 11, 1, 8, 0)), now), /Dec.*08:00/)
  })
})
