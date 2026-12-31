/* Tab-only calm static theme-adaptive focus ring (`shared/lib/tab-focus.ts`,
   `styles/theme.css`, `styles/design-tokens.css`, `shared/color-math.ts`): zero
   outline on click or programmatic open, neutral gray `--ring-tab` (never
   accent/orange) revealed statically on `Tab` with no pulsing animation. */
import './dom.ts'
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import { appearanceVars, DEFAULT_APPEARANCE } from '../src/shared/appearance.ts'
import { derivedColorVars } from '../src/shared/color-math.ts'
import { installTabFocus } from '../src/shared/lib/tab-focus.ts'

function keyDown(init: KeyboardEventInit) {
  window.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }))
}

function pointerDown() {
  window.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }))
}

describe('tab-focus state machine', () => {
  let dispose: (() => void) | null = null

  afterEach(() => {
    dispose?.()
    dispose = null
    delete document.documentElement.dataset.tabFocus
  })

  it('starts off by default with no data-tab-focus attribute', () => {
    dispose = installTabFocus()
    assert.equal(document.documentElement.dataset.tabFocus, undefined)
  })

  it('sets data-tab-focus="on" when pressing Tab or Shift+Tab', () => {
    dispose = installTabFocus()

    keyDown({ key: 'Tab' })
    assert.equal(document.documentElement.dataset.tabFocus, 'on')

    delete document.documentElement.dataset.tabFocus
    keyDown({ key: 'Tab', shiftKey: true })
    assert.equal(document.documentElement.dataset.tabFocus, 'on')
  })

  it('clears data-tab-focus on pointerdown, window blur, and hidden visibilitychange', () => {
    dispose = installTabFocus()

    keyDown({ key: 'Tab' })
    assert.equal(document.documentElement.dataset.tabFocus, 'on')
    pointerDown()
    assert.equal(document.documentElement.dataset.tabFocus, undefined)

    keyDown({ key: 'Tab' })
    assert.equal(document.documentElement.dataset.tabFocus, 'on')
    window.dispatchEvent(new Event('blur'))
    assert.equal(document.documentElement.dataset.tabFocus, undefined)

    // visibilitychange clears only when document becomes hidden.
    const originalHidden = Object.getOwnPropertyDescriptor(document, 'hidden')
    try {
      keyDown({ key: 'Tab' })
      assert.equal(document.documentElement.dataset.tabFocus, 'on')
      Object.defineProperty(document, 'hidden', { configurable: true, get: () => false })
      document.dispatchEvent(new Event('visibilitychange'))
      assert.equal(document.documentElement.dataset.tabFocus, 'on')

      Object.defineProperty(document, 'hidden', { configurable: true, get: () => true })
      document.dispatchEvent(new Event('visibilitychange'))
      assert.equal(document.documentElement.dataset.tabFocus, undefined)
    } finally {
      if (originalHidden) Object.defineProperty(document, 'hidden', originalHidden)
      else delete (document as unknown as { hidden?: boolean }).hidden
    }
  })

  it('ignores Tab inside terminal (.xterm) and VNC (<canvas>) surfaces', () => {
    dispose = installTabFocus()

    const xterm = document.createElement('div')
    xterm.className = 'xterm'
    const xtermInput = document.createElement('textarea')
    xterm.appendChild(xtermInput)

    const canvas = document.createElement('canvas')
    document.body.append(xterm, canvas)

    try {
      xtermInput.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }))
      assert.equal(document.documentElement.dataset.tabFocus, undefined)

      canvas.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true }))
      assert.equal(document.documentElement.dataset.tabFocus, undefined)
    } finally {
      xterm.remove()
      canvas.remove()
    }
  })

  it('does not activate on non-Tab keys, command chords, or IME composition', () => {
    dispose = installTabFocus()

    keyDown({ key: 'k', code: 'KeyK', metaKey: true })
    keyDown({ key: 'a', code: 'KeyA' })
    keyDown({ key: 'Enter' })
    keyDown({ key: 'Escape' })
    keyDown({ key: 'ArrowDown' })
    keyDown({ key: 'Tab', metaKey: true })
    keyDown({ key: 'Tab', ctrlKey: true })
    keyDown({ key: 'Tab', altKey: true })
    keyDown({ key: 'Tab', isComposing: true })

    assert.equal(document.documentElement.dataset.tabFocus, undefined)
  })

  it('removes listeners and clears data-tab-focus on cleanup', () => {
    dispose = installTabFocus()
    keyDown({ key: 'Tab' })
    assert.equal(document.documentElement.dataset.tabFocus, 'on')

    dispose()
    dispose = null
    assert.equal(document.documentElement.dataset.tabFocus, undefined)

    keyDown({ key: 'Tab' })
    assert.equal(document.documentElement.dataset.tabFocus, undefined)
  })
})

describe('tab-focus CSS tokens, theme derivation, and reduced motion', () => {
  const read = (rel: string) => readFileSync(new URL(rel, import.meta.url), 'utf8')

  it('never maps --ring to --primary in theme.css or accent colour in color-math.ts', () => {
    const theme = read('../src/styles/theme.css')
    assert.match(theme, /--ring:\s*transparent;/)
    assert.doesNotMatch(theme, /--ring:\s*var\(--primary\)/)
    assert.match(theme, /--ring-tab:\s*color-mix\(/)

    // Custom accent alone must never override --ring or tint --ring-tab.
    const accentOnly = derivedColorVars({ background: '', surface: '', foreground: '', accent: '#10b981' }, false)
    assert.equal('--ring' in accentOnly, false)
    assert.equal(accentOnly['--ring-tab'], '')

    // Custom dark theme derives neutral gray from foreground, never accent.
    const dark = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#0d1117', surface: '', foreground: '#e6edf3', accent: '#c64a00' },
    }, false)
    assert.equal('--ring' in dark.vars, false)
    assert.equal(dark.vars['--ring-tab'], 'rgb(230 237 243 / 24%)')

    // Custom light theme with default light foreground safely falls back to dark neutral ink.
    const lightFallback = derivedColorVars({ background: '#f5f5f5', surface: '', foreground: '', accent: '#c64a00' }, false)
    assert.equal(lightFallback['--ring-tab'], 'rgb(0 0 0 / 28%)')

    // High-contrast mode strengthens neutral gray --ring-tab without accent tint.
    const moreContrast = derivedColorVars({ background: '', surface: '', foreground: '', accent: '#c64a00' }, true)
    assert.equal('--ring' in moreContrast, false)
    assert.equal(moreContrast['--ring-tab'], 'rgb(237 237 237 / 40%)')
  })

  it('activates a calm static --ring-tab on data-tab-focus="on" with no pulsing animation', () => {
    const tokens = read('../src/styles/design-tokens.css')
    const appearance = read('../src/styles/appearance.css')

    assert.match(tokens, /:root\[data-tab-focus="on"\]\s*\{[^}]*--ring:\s*var\(--ring-tab\);/)
    assert.doesNotMatch(tokens, /tab-focus-pulse/)
    assert.doesNotMatch(tokens, /@property\s+--ring-pulse/)
    assert.doesNotMatch(appearance, /data-tab-focus/)
  })

  it('installs tab-focus in every app window entrypoint', () => {
    for (const entry of [
      '../src/main.tsx',
      '../src/tray-main.tsx',
      '../src/terminal-main.tsx',
      '../src/browser-main.tsx',
    ]) {
      assert.match(read(entry), /installTabFocus\(\)/, `${entry} must mount installTabFocus()`)
    }
  })
})
