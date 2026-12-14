/* «Add model» dialog (ADR 0016): snug height, 1-click provider presets without
   inventing keys, password visibility toggle, model picker, and submit flow. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type EndpointDraft, type HarnessesView } from '../src/shared/api.ts'
import { AddModelDialog } from '../src/features/profile/AddModelDialog.tsx'
import { DIALOG_FIXED_SIZE_CLASS, DIALOG_MAX_SIZE_CLASS } from '../src/shared/ui/dialog-styles.ts'

const EMPTY_VIEW: HarnessesView = {
  harnesses: [],
  providers: [],
  endpoints: [],
  variables: [],
  claudeCode: null,
}

describe('AddModelDialog', () => {
  it('renders snugly without fixed height and fills presets without inventing keys', async () => {
    await act(async () => {
      renderUi(
        h(AddModelDialog, {
          profileId: 'personal',
          blocked: ['api.deepseek.com'],
          open: true,
          onClose: () => {},
          onAdded: () => {},
        }),
      )
    })

    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup, 'dialog popup renders')
    assert.equal(popup.classList.contains(DIALOG_MAX_SIZE_CLASS), true)
    assert.equal(popup.classList.contains(DIALOG_FIXED_SIZE_CLASS), false)

    const deepseekBtn = screen.getByRole('button', { name: 'DeepSeek' })
    const ollamaBtn = screen.getByRole('button', { name: 'Ollama' })
    const nameInput = screen.getByLabelText('Name') as HTMLInputElement
    const urlInput = screen.getByLabelText('URL') as HTMLInputElement
    const keyInput = screen.getByLabelText('API key', { selector: 'input' }) as HTMLInputElement

    await userClick(deepseekBtn)
    assert.equal(nameInput.value, 'deepseek')
    assert.equal(urlInput.value, 'https://api.deepseek.com/v1')
    assert.equal(keyInput.value, '', 'never invents an API key')
    assert.equal(deepseekBtn.getAttribute('aria-pressed'), 'true')
    assert.ok(screen.getByText(/api\.deepseek\.com is blocked for this profile/))

    await userClick(ollamaBtn)
    assert.equal(nameInput.value, 'ollama')
    assert.equal(urlInput.value, 'http://127.0.0.1:11434/v1')
    assert.equal(keyInput.value, '', 'still no fake key')
    assert.equal(ollamaBtn.getAttribute('aria-pressed'), 'true')
    assert.equal(deepseekBtn.getAttribute('aria-pressed'), 'false')
    assert.equal(keyInput.placeholder, 'Not needed')
  })

  it('toggles API key visibility and submits the draft with typed models', async () => {
    const calls: { id: string; draft: EndpointDraft }[] = []
    let added = 0
    let closed = 0
    const origAdd = api.addEndpoint
    api.addEndpoint = async (id, draft) => {
      calls.push({ id, draft })
      return EMPTY_VIEW
    }
    try {
      await act(async () => {
        renderUi(
          h(AddModelDialog, {
            profileId: 'work',
            blocked: [],
            open: true,
            onClose: () => { closed += 1 },
            onAdded: () => { added += 1 },
          }),
        )
      })

      await userClick(screen.getByRole('button', { name: 'LM Studio' }))
      const keyInput = screen.getByLabelText('API key', { selector: 'input' }) as HTMLInputElement
      assert.equal(keyInput.type, 'password')
      await act(async () => {
        fireEvent.change(keyInput, { target: { value: 'sk-test-123' } })
      })
      await userClick(screen.getByRole('button', { name: 'Show the API key' }))
      assert.equal(keyInput.type, 'text')
      await userClick(screen.getByRole('button', { name: 'Hide the API key' }))
      assert.equal(keyInput.type, 'password')

      const modelInput = screen.getByLabelText('Model id') as HTMLInputElement
      await act(async () => {
        fireEvent.change(modelInput, { target: { value: 'qwen2.5-coder' } })
      })
      await act(async () => {
        fireEvent.keyDown(modelInput, { key: 'Enter' })
      })
      assert.ok(screen.getByText('qwen2.5-coder'))

      await userClick(screen.getByRole('button', { name: 'Add' }))
      await waitFor(() => assert.equal(calls.length, 1))
      assert.deepEqual(calls[0], {
        id: 'work',
        draft: {
          name: 'lm-studio',
          kind: 'local',
          url: 'http://127.0.0.1:1234/v1',
          models: ['qwen2.5-coder'],
          key: 'sk-test-123',
        },
      })
      assert.equal(added, 1)
      assert.equal(closed, 1)
    } finally {
      api.addEndpoint = origAdd
    }
  })

  it('resets fetched model list when switching presets', async () => {
    const origFetch = api.fetchModels
    api.fetchModels = async () => ['deepseek-chat', 'deepseek-reasoner']
    try {
      await act(async () => {
        renderUi(
          h(AddModelDialog, {
            profileId: 'personal',
            blocked: [],
            open: true,
            onClose: () => {},
            onAdded: () => {},
          }),
        )
      })

      await userClick(screen.getByRole('button', { name: 'DeepSeek' }))
      await userClick(screen.getByRole('button', { name: 'Fetch the list' }))
      await waitFor(() => assert.ok(screen.getByLabelText('Filter the models')))

      await userClick(screen.getByRole('button', { name: 'Ollama' }))
      assert.equal(screen.queryByLabelText('Filter the models'), null, 'stale fetched models cleared on preset switch')
    } finally {
      api.fetchModels = origFetch
    }
  })
})
