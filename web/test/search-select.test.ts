/* A long list typed to narrow it (Device → time zone, language): typing filters
   the list anywhere in an item, and picking one hands it over. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { SearchSelect } from '../src/shared/ui/search-select.tsx'
import { revealTop, visibleRows } from '../src/shared/lib/visible-rows.ts'

describe('search select', () => {
  it('narrows the list as the person types and hands over the item picked', async () => {
    const picked: string[] = []
    renderUi(h(SearchSelect, {
      label: 'Time zone', value: 'UTC', empty: 'No such time zone',
      options: ['America/New_York', 'Europe/Berlin', 'Europe/Moscow', 'UTC'],
      onChange: (v: string) => { picked.push(v) },
    }))
    const input = screen.getByRole('combobox', { name: 'Time zone' }) as HTMLInputElement
    assert.equal(input.value, 'UTC')
    await userClick(screen.getByRole('button', { name: 'Show the list' }))
    await act(async () => {
      fireEvent.change(input, { target: { value: 'mos' } })
    })
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Europe/Moscow' })))
    assert.equal(screen.queryByRole('option', { name: 'Europe/Berlin' }), null)
    await userClick(screen.getByRole('option', { name: 'Europe/Moscow' }))
    assert.deepEqual(picked, ['Europe/Moscow'])
  })

  it('draws only the rows in view of a list of hundreds, and still finds any by typing', async () => {
    const zones = Array.from({ length: 480 }, (_, i) => `Zone/${String(i).padStart(3, '0')}`)
    renderUi(h(SearchSelect, { label: 'Time zone', value: 'Zone/000', empty: 'None', options: zones, onChange: () => {} }))
    const input = screen.getByRole('combobox', { name: 'Time zone' }) as HTMLInputElement
    await userClick(screen.getByRole('button', { name: 'Show the list' }))
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Zone/000' })))
    const drawn = screen.getAllByRole('option').length
    assert.ok(drawn > 0 && drawn < 40, `${drawn} rows drawn of 480`)
    await act(async () => {
      fireEvent.change(input, { target: { value: '479' } })
    })
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Zone/479' })))
  })

  it('draws the rows the list is scrolled to, not only the first screenful', async () => {
    const zones = Array.from({ length: 480 }, (_, i) => `Zone/${String(i).padStart(3, '0')}`)
    renderUi(h(SearchSelect, { label: 'Time zone', value: 'Zone/000', empty: 'None', options: zones, onChange: () => {} }))
    await userClick(screen.getByRole('button', { name: 'Show the list' }))
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Zone/000' })))
    const list = screen.getByRole('listbox')
    await act(async () => {
      list.scrollTop = 28 * 300
      list.dispatchEvent(new Event('scroll'))
    })
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Zone/300' })))
    assert.equal(screen.queryByRole('option', { name: 'Zone/000' }), null)
  })

  it('shows the value chosen first, then the others in order', async () => {
    renderUi(h(SearchSelect, {
      label: 'Time zone', value: 'Europe/Moscow', empty: 'None',
      options: ['UTC', 'Europe/Moscow', 'America/New_York', 'Europe/Berlin'], onChange: () => {},
    }))
    await userClick(screen.getByRole('button', { name: 'Show the list' }))
    await waitFor(() => assert.ok(screen.getByRole('option', { name: 'Europe/Moscow' })))
    assert.deepEqual(
      screen.getAllByRole('option').map(o => o.textContent),
      ['Europe/Moscow', 'America/New_York', 'Europe/Berlin', 'UTC'],
    )
  })

  it('a row out of view is drawn once scrolled to, and arrow keys move the view a row at a time', () => {
    assert.deepEqual(visibleRows(0, 280, 28, 480), { first: 0, last: 16 })
    assert.deepEqual(visibleRows(28 * 200, 280, 28, 480), { first: 194, last: 216 })
    assert.deepEqual(visibleRows(28 * 478, 280, 28, 480), { first: 472, last: 480 })
    assert.deepEqual(visibleRows(0, 0, 28, 3), { first: 0, last: 3 }, 'before layout: the first screenful')
    assert.equal(revealTop(5, 0, 280, 28), 0, 'in view: stays')
    assert.equal(revealTop(10, 0, 280, 28), 28, 'one below: one row down')
    assert.equal(revealTop(3, 280, 280, 28), 84, 'above: to its top')
  })
})
