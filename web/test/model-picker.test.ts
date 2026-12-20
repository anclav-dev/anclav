/* ModelPicker & NearView regression tests: all 65+ offered models remain
   accessible (not collapsed to only top Claude rows), filterable, and
   selectable; NearView wrappers keep `shrink-0` and honor an explicit `root`. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { ModelPicker } from '../src/features/profile/ModelPicker.tsx'
import { NearView } from '../src/shared/ui/near-view.tsx'

function buildNearAiCatalog(): string[] {
  const models: string[] = []
  for (let i = 0; i < 13; i += 1) {
    models.push(`anthropic/claude-sonnet-4-${i}`)
  }
  models.push(
    'deepseek-ai/DeepSeek-R1',
    'google/gemini-2.5-pro',
    'openai/gpt-5',
    'Qwen/Qwen3-235B',
    'x-ai/grok-4',
    'z-ai/glm-5',
  )
  for (let i = models.length; i < 65; i += 1) {
    models.push(`provider-${i}/model-${i}`)
  }
  return models
}

type ObservedEntry = {
  el: Element
  opts?: IntersectionObserverInit
  disconnected: boolean
  notify: (hit: boolean) => void
}

function installFakeObserver(): { observed: ObservedEntry[]; restore: () => void } {
  const originalIO = globalThis.IntersectionObserver
  const observed: ObservedEntry[] = []
  class FakeIO {
    private cb: IntersectionObserverCallback
    private opts?: IntersectionObserverInit
    private mine: ObservedEntry[] = []
    constructor(cb: IntersectionObserverCallback, opts?: IntersectionObserverInit) {
      this.cb = cb
      this.opts = opts
    }
    observe(el: Element) {
      const entry: ObservedEntry = {
        el,
        opts: this.opts,
        disconnected: false,
        notify: hit => this.cb(
          [{ target: el, isIntersecting: hit } as unknown as IntersectionObserverEntry],
          this as unknown as IntersectionObserver,
        ),
      }
      this.mine.push(entry)
      observed.push(entry)
    }
    unobserve() {}
    disconnect() {
      for (const e of this.mine) e.disconnected = true
    }
    takeRecords(): IntersectionObserverEntry[] { return [] }
  }
  globalThis.IntersectionObserver = FakeIO as unknown as typeof IntersectionObserver
  return {
    observed,
    restore: () => { globalThis.IntersectionObserver = originalIO },
  }
}

describe('ModelPicker', () => {
  it('renders, filters, and selects all 65 Near AI models without collapsing non-Claude rows', async () => {
    const catalog = buildNearAiCatalog()
    assert.equal(catalog.length, 65)
    let selected: string[] = []

    await act(async () => {
      renderUi(
        h(ModelPicker, {
          models: selected,
          onChange: next => { selected = next },
          fetch: async () => catalog,
        }),
      )
    })

    await userClick(screen.getByRole('button', { name: 'Fetch the list' }))
    const filterInput = await waitFor(() => screen.getByLabelText('Filter the models') as HTMLInputElement)

    // Non-Claude models throughout the 65-item catalog must all be rendered, not collapsed.
    for (const id of ['anthropic/claude-sonnet-4-0', 'deepseek-ai/DeepSeek-R1', 'openai/gpt-5', 'z-ai/glm-5']) {
      assert.ok(screen.getByText(id), `expected ${id} to be rendered`)
    }

    const scrollBox = document.querySelector<HTMLElement>('.overflow-y-auto')
    assert.ok(scrollBox, 'scroll container renders')
    assert.equal(scrollBox.classList.contains('flex-col'), false, 'scroll box uses block layout so rows never flex-shrink')

    // Filtering finds non-Claude models and selecting updates `onChange`.
    await act(async () => {
      fireEvent.change(filterInput, { target: { value: 'glm-5' } })
    })
    assert.ok(screen.getByText('z-ai/glm-5'))
    assert.equal(screen.queryByText('anthropic/claude-sonnet-4-0'), null)

    const glmLabel = screen.getByText('z-ai/glm-5').closest('label')
    const checkbox = glmLabel?.querySelector('[data-slot="checkbox"]')
    assert.ok(checkbox, 'checkbox renders inside model row')
    await userClick(checkbox)
    assert.deepEqual(selected, ['z-ai/glm-5'])
  })

  it('keeps shrink-0 on NearView placeholders and passes root to IntersectionObserver', async () => {
    const { observed, restore } = installFakeObserver()
    try {
      const rootEl = document.createElement('div')
      await act(async () => {
        renderUi(h(NearView, { estimate: 140, root: rootEl }, h('span', null, 'Chunk content')))
      })
      assert.equal(observed.length, 1)
      const first = observed[0]
      assert.equal(first.opts?.root, rootEl, 'NearView forwards root to IntersectionObserver')
      assert.equal(first.el.classList.contains('shrink-0'), true, 'unmounted placeholder has shrink-0')
      assert.equal((first.el as HTMLElement).style.height, '140px')
      assert.equal(screen.queryByText('Chunk content'), null)

      await act(async () => { first.notify(true) })
      assert.ok(screen.getByText('Chunk content'))
      assert.equal(first.el.classList.contains('shrink-0'), true, 'mounted wrapper keeps shrink-0')
    } finally {
      restore()
    }
  })

  it('chunks large catalogs (>200) with NearView anchored to the scroll container', async () => {
    const { observed, restore } = installFakeObserver()
    try {
      const largeCatalog = Array.from({ length: 225 }, (_, i) => `vendor/model-${i}`)
      await act(async () => {
        renderUi(
          h(ModelPicker, {
            models: [],
            onChange: () => {},
            fetch: async () => largeCatalog,
          }),
        )
      })
      await userClick(screen.getByRole('button', { name: 'Fetch the list' }))
      await waitFor(() => assert.ok(screen.getByLabelText('Filter the models')))
      const scrollBox = document.querySelector<HTMLElement>('.overflow-y-auto')
      assert.ok(scrollBox)
      const active = observed.filter(o => !o.disconnected)
      assert.equal(active.length, 9, '225 models split into nine 25-row NearView chunks')
      assert.ok(active.every(o => o.el.classList.contains('shrink-0')))
      assert.ok(active.every(o => o.opts?.root === scrollBox), 'chunks observe against scroll container root')
    } finally {
      restore()
    }
  })
})
