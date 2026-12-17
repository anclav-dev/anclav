/* The «Projects» card shows at most five rows — projects and folders only in
   the machine together — and a quiet «N more projects» under them (the shared
   `MoreList`) that unfolds the rest in place («Collapse» folds them back). */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick } from './render.ts'
import { ProjectList } from '../src/features/profile/ProjectList.tsx'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { MORE_LIST_SHOWN } from '../src/shared/ui/more-list.tsx'
import type { ProjectView } from '../src/shared/api.ts'

const project = (name: string) => ({ name }) as unknown as ProjectView
const row = (p: ProjectView) => h('div', { key: p.name, 'data-row': p.name }, p.name)
const machineRow = (name: string) => h('div', { key: `m-${name}`, 'data-row': `m-${name}` }, name)
const shown = () => [...document.querySelectorAll('[data-row]')].map(el => el.getAttribute('data-row'))

function list(projects: number, inMachine: number) {
  const ps = Array.from({ length: projects }, (_, i) => project(`p${i + 1}`))
  return h(ProjectList, {
    projects: ps,
    state: { status: 'ready', value: ps },
    reload: () => {},
    row,
    onlyInMachine: Array.from({ length: inMachine }, (_, i) => machineRow(`f${i + 1}`)),
  })
}

describe('project list', () => {
  it('shows up to five rows with no fold row', () => {
    renderUi(list(3, 2))
    assert.equal(MORE_LIST_SHOWN, 5)
    assert.deepEqual(shown(), ['p1', 'p2', 'p3', 'm-f1', 'm-f2'])
    assert.ok(!document.querySelector('[data-more-list-fold]'), 'nothing to unfold')
  })

  it('shows one more when there are six', () => {
    renderUi(list(6, 0))
    assert.ok(screen.getByRole('button', { name: '1 more project' }))
  })

  it('shows five of six or more, counting the folders only in the machine, and «N more projects»', async () => {
    renderUi(list(4, 3))
    assert.deepEqual(shown(), ['p1', 'p2', 'p3', 'p4', 'm-f1'])
    const more = screen.getByRole('button', { name: '2 more projects' })
    assert.equal(more.getAttribute('aria-expanded'), 'false')
    await userClick(more)
    assert.deepEqual(shown(), ['p1', 'p2', 'p3', 'p4', 'm-f1', 'm-f2', 'm-f3'])
    const less = screen.getByRole('button', { name: 'Collapse' })
    assert.equal(less.getAttribute('aria-expanded'), 'true')
    await userClick(less)
    assert.equal(shown().length, 5)
    assert.ok(screen.getByRole('button', { name: '2 more projects' }))
  })

  it('says «Ещё N проектов» with the right Russian form', () => {
    setLangForTests('ru', ru)
    try {
      const one = renderUi(list(6, 0))
      assert.ok(screen.getByRole('button', { name: 'Ещё 1 проект' }))
      one.unmount()
      const few = renderUi(list(7, 0))
      assert.ok(screen.getByRole('button', { name: 'Ещё 2 проекта' }))
      few.unmount()
      renderUi(list(10, 0))
      assert.ok(screen.getByRole('button', { name: 'Ещё 5 проектов' }))
    } finally {
      setLangForTests('en')
    }
  })

  it('never folds away a project that waits for the person', () => {
    const ps = Array.from({ length: 8 }, (_, i) => project(`p${i + 1}`))
    ps[6] = { ...ps[6], conflictCount: 2 } as ProjectView
    ps[7] = { ...ps[7], state: 'error' } as ProjectView
    renderUi(h(ProjectList, { projects: ps, state: { status: 'ready', value: ps }, reload: () => {}, row, onlyInMachine: [] }))
    assert.deepEqual(shown(), ['p7', 'p8', 'p1', 'p2', 'p3'], 'the conflict and the error come first; the rest keep their order')
  })

  it('shows every project that waits, even more than five', () => {
    const ps = Array.from({ length: 9 }, (_, i) => ({ ...project(`p${i + 1}`), conflictCount: i < 7 ? 1 : 0 }) as ProjectView)
    renderUi(h(ProjectList, { projects: ps, state: { status: 'ready', value: ps }, reload: () => {}, row, onlyInMachine: [] }))
    assert.deepEqual(shown(), ['p1', 'p2', 'p3', 'p4', 'p5', 'p6', 'p7'])
    assert.ok(screen.getByRole('button', { name: '2 more projects' }))
  })

  it('says so when there is nothing at all', () => {
    renderUi(list(0, 0))
    assert.ok(screen.getByText('No projects yet.'))
  })
})
