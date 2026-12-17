/* «New variable» keeps the typed secret until it is actually kept. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { VariablesSection } from '../src/features/profile/VariablesSection.tsx'
import type { Work } from '../src/features/profile/providers-work.ts'
import type { HarnessesView } from '../src/shared/api.ts'

function workAnswering(ok: boolean, asked: string[]): Work {
  return {
    busy: null,
    failed: () => undefined,
    harness: () => {},
    key: () => {},
    preset: () => {},
    change: async part => { asked.push(part); return ok },
  }
}

const view = { variables: [] } as unknown as HarnessesView

async function typeAndSave(work: Work) {
  renderUi(h(VariablesSection, { profileId: 'vars', view, work }))
  const name = screen.getByLabelText('Variable name') as HTMLInputElement
  const value = screen.getByLabelText('Value') as HTMLInputElement
  fireEvent.change(name, { target: { value: 'HF_TOKEN' } })
  fireEvent.change(value, { target: { value: 'hf_secret_value' } })
  await act(async () => { await userClick(screen.getByRole('button', { name: 'Save' })) })
  return { name, value }
}

describe('a new variable', () => {
  it('keeps the typed value when the save fails', async () => {
    const asked: string[] = []
    const { name, value } = await typeAndSave(workAnswering(false, asked))
    assert.deepEqual(asked, ['var:new'])
    assert.equal(name.value, 'HF_TOKEN')
    assert.equal(value.value, 'hf_secret_value', 'the secret is still there to try again')
  })

  it('clears the fields once the value is kept', async () => {
    const asked: string[] = []
    const { name, value } = await typeAndSave(workAnswering(true, asked))
    assert.deepEqual(asked, ['var:new'])
    await waitFor(() => assert.equal(value.value, ''))
    assert.equal(name.value, '')
  })
})
