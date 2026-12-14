/* The password field's eye shows or masks the text that is in the field; it waits
   while the field is empty and masks again once the field empties. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'
import { useState, createElement as h } from 'react'

import { renderUi, screen, userClick, fireEvent, act } from './render.ts'
import { PasswordInput } from '../src/shared/ui/password-input.tsx'

function Field({ start }: { start: string }) {
  const [value, setValue] = useState(start)
  return h(PasswordInput, {
    'aria-label': 'Password', value, showLabel: 'Show the password', hideLabel: 'Hide the password',
    onChange: (e: { currentTarget: { value: string } }) => setValue(e.currentTarget.value),
  })
}

describe('password input', () => {
  it('shows and masks what is in the field', async () => {
    renderUi(h(Field, { start: 'hunter2' }))
    const input = screen.getByLabelText('Password') as HTMLInputElement
    assert.equal(input.type, 'password')
    await userClick(screen.getByRole('button', { name: 'Show the password' }))
    assert.equal(input.type, 'text')
    await userClick(screen.getByRole('button', { name: 'Hide the password' }))
    assert.equal(input.type, 'password')
  })

  it('waits while the field is empty and masks again when it empties', async () => {
    renderUi(h(Field, { start: '' }))
    const input = screen.getByLabelText('Password') as HTMLInputElement
    assert.equal((screen.getByRole('button', { name: 'Show the password' }) as HTMLButtonElement).disabled, true)
    await act(async () => { fireEvent.change(input, { target: { value: 'abc' } }) })
    await userClick(screen.getByRole('button', { name: 'Show the password' }))
    assert.equal(input.type, 'text')
    await act(async () => { fireEvent.change(input, { target: { value: '' } }) })
    assert.equal(input.type, 'password')
  })

  it('replaces the eye with a direct copy action when onCopySaved is provided for a kept password', async () => {
    let calls = 0
    renderUi(h(PasswordInput, {
      'aria-label': 'Password',
      value: '',
      placeholder: '••••••••',
      showLabel: 'Show the password',
      hideLabel: 'Hide the password',
      onCopySaved: async () => { calls += 1 },
    }))
    const input = screen.getByLabelText('Password') as HTMLInputElement
    assert.equal(screen.queryByRole('button', { name: 'Show the password' }), null)
    const copyBtn = screen.getByRole('button', { name: 'Copy password' }) as HTMLButtonElement
    assert.equal(copyBtn.disabled, false)

    await userClick(copyBtn)
    assert.equal(calls, 1)
    assert.equal(input.type, 'password')
    assert.equal(input.value, '')
  })
})
