/* The «Custom value…» field of a size row: it opens with the current number
   selected (typing replaces it, it is not glued to it), takes MB or GB with a
   switch inside the field, and shows what the core refuses under the field. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { CoresRow, DiskRow, MemoryRow } from '../src/shared/size-rows.tsx'

const GIB = 1024
const sizes = {
  maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16 * GIB, comfortableMemoryMib: 12 * GIB,
  minDiskMib: 8 * GIB, comfortableDiskMib: 460 * GIB, maxDiskMib: 2048 * GIB,
}

type Row = typeof DiskRow | typeof MemoryRow | typeof CoresRow

/** Renders a row and opens its list's «Custom value…». */
async function openCustom(Row: Row, label: string, value: number, onSave: (v: number) => Promise<unknown>) {
  renderUi(h(Row, { sizes, value, onSave }))
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  const item = await screen.findByText('Custom value…')
  await act(async () => {
    fireEvent.pointerDown(item, { pointerType: 'mouse', button: 0 })
    fireEvent.click(item)
  })
  return (await screen.findByRole('textbox', { name: label })) as HTMLInputElement
}

const type = (input: HTMLInputElement, text: string) => act(async () => { fireEvent.change(input, { target: { value: text } }) })
const leave = (input: HTMLInputElement) => act(async () => { fireEvent.blur(input) })

describe('the custom value of a size', () => {
  it('opens with the current number selected, so typing replaces it', async () => {
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async () => {})
    assert.equal(input.value, '64')
    assert.equal(document.activeElement, input)
    assert.deepEqual([input.selectionStart, input.selectionEnd], [0, 2], 'all of it is selected')
    assert.ok(screen.getByRole('button', { name: 'Unit: GB' }))
    assert.ok(screen.getByText('From 8 GB to 2,048 GB'))
  })

  it('saves what is typed in the unit chosen, in MiB', async () => {
    const saved: number[] = []
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async v => { saved.push(v) })
    await type(input, '100,5')
    await leave(input)
    await waitFor(() => assert.deepEqual(saved, [100.5 * GIB]))
    assert.ok(screen.queryByRole('combobox', { name: 'Disk' }), 'the list is back')
  })

  it('a unit written after the number switches the field to it', async () => {
    const saved: number[] = []
    const input = await openCustom(MemoryRow, 'Memory', 4 * GIB, async v => { saved.push(v) })
    await type(input, '1536 MB')
    assert.ok(screen.getByRole('button', { name: 'Unit: MB' }))
    await leave(input)
    await waitFor(() => assert.deepEqual(saved, [1536]))
  })

  it('the unit button converts the number and keeps the size', async () => {
    const saved: number[] = []
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async v => { saved.push(v) })
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Unit: GB' })) })
    assert.equal(input.value, '65536')
    assert.ok(screen.getByRole('button', { name: 'Unit: MB' }))
    await type(input, '70000')
    await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Unit: MB' })) })
    assert.equal(input.value, '68.3594', 'the same size in GB')
    await leave(input)
    await waitFor(() => assert.deepEqual(saved, [70000]), 'round-trips to the same MiB')
  })

  it('moving to the unit button does not save', async () => {
    const saved: number[] = []
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async v => { saved.push(v) })
    await type(input, '100')
    const unit = screen.getByRole('button', { name: 'Unit: GB' })
    await act(async () => { fireEvent.blur(input, { relatedTarget: unit }) })
    assert.deepEqual(saved, [])
    assert.ok(screen.getByRole('textbox', { name: 'Disk' }), 'still typing')
  })

  it('what the core refuses shows under the field and the text stays', async () => {
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async () => { throw new Error('The disk must be between 8 GB and 460 GB.') })
    await type(input, '999')
    await leave(input)
    assert.ok(await screen.findByRole('alert'))
    assert.equal(screen.getByRole('alert').textContent, 'The disk must be between 8 GB and 460 GB.')
    assert.equal((screen.getByRole('textbox', { name: 'Disk' }) as HTMLInputElement).value, '999')
  })

  it('out of the range is said short, here, and saves nothing', async () => {
    const saved: number[] = []
    const input = await openCustom(DiskRow, 'Disk', 64 * GIB, async v => { saved.push(v) })
    await type(input, '9999')
    await leave(input)
    assert.ok(await screen.findByRole('alert'))
    assert.equal(screen.getByRole('alert').textContent, 'At most 2,048 GB')
    assert.deepEqual(saved, [])
  })

  it('a text that is not a size is said so and saves nothing', async () => {
    const saved: number[] = []
    const input = await openCustom(MemoryRow, 'Memory', 4 * GIB, async v => { saved.push(v) })
    await type(input, 'lots')
    await leave(input)
    assert.equal((await screen.findByRole('alert')).textContent, 'Enter a number.')
    assert.deepEqual(saved, [])
  })

  it('cores are a whole number, with no unit to switch', async () => {
    const saved: number[] = []
    const input = await openCustom(CoresRow, 'Cores', 4, async v => { saved.push(v) })
    assert.equal(screen.queryByRole('button', { name: /Unit/ }), null)
    await type(input, '2.5')
    await leave(input)
    assert.equal((await screen.findByRole('alert')).textContent, 'Enter a whole number.')
    await type(input, '6')
    await leave(input)
    await waitFor(() => assert.deepEqual(saved, [6]))
  })
})
