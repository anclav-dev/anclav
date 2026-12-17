/* Every button that turns a machine on is the shared `StartButton`: the play
   mark before its words, a spinner in its place while it starts. The sources
   are checked so a new «Start» cannot come without the mark. */
import { strict as assert } from 'node:assert'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, it } from 'node:test'

import { h, renderUi, screen } from './render.ts'
import { StartButton } from '../src/shared/ui/start-button.tsx'

const SRC = new URL('../src/', import.meta.url).pathname
const START_WORDS = /t\('(Start|Start machine|Start anyway|Start them)'\)/g

function files(dir: string): string[] {
  return readdirSync(dir).flatMap(name => {
    const path = join(dir, name)
    return statSync(path).isDirectory() ? files(path) : name.endsWith('.tsx') ? [path] : []
  })
}

describe('StartButton', () => {
  it('puts the play mark before its words, and a spinner while it starts', () => {
    const idle = renderUi(h(StartButton, { size: 'xs', variant: 'default' }))
    const button = screen.getByRole('button', { name: 'Start' })
    const first = button.firstElementChild
    assert.ok(first?.matches('svg[data-start-mark]'), 'the play mark comes first')
    assert.ok(first?.classList.contains('lucide-play'))
    assert.equal(first?.getAttribute('aria-hidden'), 'true')
    idle.unmount()

    renderUi(h(StartButton, { busy: true, disabled: true }, 'Starting'))
    const busy = screen.getByRole('button', { name: /Starting/ })
    assert.equal(busy.querySelector('[data-start-mark]'), null)
    assert.ok(busy.querySelector('[role="status"]'), 'a spinner stands in its place')
  })

  it('is the button of every «Start» in the app', () => {
    const plain: string[] = []
    for (const path of files(SRC).filter(path => !path.endsWith('shared/ui/start-button.tsx'))) {
      const text = readFileSync(path, 'utf8')
      for (const hit of text.matchAll(START_WORDS)) {
        const before = text.slice(0, hit.index)
        const opener = [...before.matchAll(/<(StartButton|IconButton|Button)\b/g)].at(-1)
        if (opener?.[1] === 'Button' && before.lastIndexOf('</Button>') < (opener.index ?? 0)) {
          plain.push(`${path.slice(SRC.length)}: ${hit[0]}`)
        }
      }
    }
    assert.deepEqual(plain, [], 'a start button without the play mark')
  })
})
