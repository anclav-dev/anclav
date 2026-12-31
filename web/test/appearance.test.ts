/* Tests for Settings → Appearance: colour math (hex, RGB↔HSV, WCAG contrast),
   independent background & surface derivation, anclav default theme,
   and toastTimeout (interactive UI lives in `appearance-ui.test.ts`). */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import './dom.ts'
import {
  APPEARANCE_KEY, applyAppearance, appearanceVars, DEFAULT_APPEARANCE, installedFont,
  readAppearance, saveAppearance, toastTimeout,
} from '../src/shared/appearance.ts'
import {
  COLOR_PRESETS, contrastForeground, contrastRatio, DEFAULT_ACCENT, DEFAULT_BACKGROUND,
  DEFAULT_FIELD, DEFAULT_FOREGROUND, DEFAULT_SURFACE, effectiveColor, hexToHsv, hsvToHex, isValidHex,
  matchColorPreset, normalizeHex,
} from '../src/shared/color-math.ts'
import { observeVisibleAnimation } from '../src/shared/lib/visible-animation.ts'

afterEach(() => {
  window.localStorage.removeItem(APPEARANCE_KEY)
  applyAppearance(DEFAULT_APPEARANCE)
})

describe('color-math', () => {
  it('normalizes 3-digit and 6-digit hex and rejects CSS injection strings', () => {
    assert.equal(normalizeHex('#ABC'), '#aabbcc')
    assert.equal(normalizeHex(' f0a '), '#ff00aa')
    assert.equal(normalizeHex('#C64A00'), '#c64a00')
    assert.equal(DEFAULT_BACKGROUND, '#141414')
    assert.equal(DEFAULT_SURFACE, '#080808')
    assert.equal(DEFAULT_ACCENT, '#c64a00')
    assert.equal(COLOR_PRESETS[0]?.id, 'anclav')
    assert.equal(COLOR_PRESETS[0]?.label, 'anclav')
    assert.equal(normalizeHex('0b0f17'), '#0b0f17')
    assert.equal(normalizeHex('red'), null)
    assert.equal(normalizeHex('#12345'), null)
    assert.equal(normalizeHex('#000000; background: url(evil)'), null)
    assert.equal(isValidHex('rgb(0,0,0)'), false)
    assert.equal(isValidHex('#10b981'), true)
  })

  it('round-trips RGB ↔ HSV across primaries, neutrals and accent hues', () => {
    const samples = ['#000000', '#ffffff', '#ff0000', '#00ff00', '#0000ff', '#dd6300', '#38bdf8', '#8b5cf6']
    for (const hex of samples) {
      const hsv = hexToHsv(hex)
      const back = hsvToHex(hsv)
      for (const offset of [1, 3, 5]) {
        const a = Number.parseInt(hex.slice(offset, offset + 2), 16)
        const b = Number.parseInt(back.slice(offset, offset + 2), 16)
        assert.ok(Math.abs(a - b) <= 4, `${hex} -> ${JSON.stringify(hsv)} -> ${back}`)
      }
    }
  })

  it('computes WCAG contrast ratios and readable accent foregrounds', () => {
    assert.equal(Math.round(contrastRatio('#000000', '#ffffff')), 21)
    assert.ok(contrastRatio(DEFAULT_BACKGROUND, DEFAULT_FOREGROUND) > 15)
    assert.ok(contrastRatio(DEFAULT_SURFACE, DEFAULT_FOREGROUND) > 14)
    assert.ok(contrastRatio('#1e1e1e', '#8c8c8c') >= 4.5, 'placeholder on --field meets WCAG AA')
    assert.ok(contrastRatio(DEFAULT_ACCENT, '#ffffff') >= 4.5, 'default brand accent with white text meets WCAG AA')
    assert.equal(contrastForeground(DEFAULT_ACCENT), '#ffffff')
    assert.equal(contrastRatio('#123456', '#123456'), 1)
    assert.equal(contrastForeground('#facc15'), '#000000')
    assert.equal(contrastForeground('#38bdf8'), '#000000')
    assert.equal(contrastForeground('#1d4ed8'), '#ffffff')
    assert.equal(contrastForeground('#4c1d95'), '#ffffff')
  })
})

describe('appearance state and CSS variable derivation', () => {
  it('falls back cleanly on malformed JSON and strips invalid or default values', () => {
    assert.deepEqual(readAppearance('{broken json'), DEFAULT_APPEARANCE)
    assert.deepEqual(readAppearance('[]'), DEFAULT_APPEARANCE)
    assert.deepEqual(readAppearance(null), DEFAULT_APPEARANCE)

    const cleaned = readAppearance(JSON.stringify({
      colors: {
        background: DEFAULT_BACKGROUND,
        surface: DEFAULT_SURFACE,
        foreground: '#f4f1ea',
        accent: 'javascript:alert(1)',
      },
      uiFont: 'serif',
      codeTheme: 'dracula',
      uiSize: 99,
      codeFont: 'JetBrains Mono"; background: red',
      codeSize: 99,
      motion: 'reduce',
      contrast: 'more',
      popups: 'keep',
    }))
    assert.equal(cleaned.colors.background, '')
    assert.equal(cleaned.colors.surface, '')
    assert.equal(cleaned.colors.foreground, '#f4f1ea')
    assert.equal(cleaned.colors.accent, '')
    assert.equal(cleaned.uiFont, 'serif')
    assert.equal(cleaned.codeTheme, 'dracula')
    assert.equal(cleaned.uiSize, 17)
    assert.equal(cleaned.codeFont, '')
    assert.equal(cleaned.codeSize, DEFAULT_APPEARANCE.codeSize)
    assert.equal(cleaned.motion, 'reduce')
    assert.equal(cleaned.contrast, 'more')
    assert.equal(cleaned.popups, 'keep')
  })

  it('leaves theme.css and :root untouched for anclav defaults and derives full palette when customized', () => {
    const def = appearanceVars(DEFAULT_APPEARANCE, false)
    assert.equal(def.motion, '')
    assert.ok(Object.values(def.vars).every(v => v === ''), 'defaults must leave :root untouched')
    assert.equal(matchColorPreset(DEFAULT_APPEARANCE.colors), 'anclav')

    const custom = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#0b0f17', surface: '#121824', foreground: '#e6edf3', accent: '#38bdf8' },
      uiFont: 'rounded',
      codeFont: 'JetBrains Mono',
      codeSize: 14,
      motion: 'reduce',
      contrast: 'more',
    }, false)
    assert.equal(custom.motion, 'reduce')
    assert.equal(custom.vars['--background'], '#0b0f17')
    assert.equal(custom.vars['--app-chrome-background'], '#0b0f17')
    assert.equal(custom.vars['--card'], '#121824')
    assert.equal(custom.vars['--sidebar'], '#121824')
    assert.ok(custom.vars['--field'] && custom.vars['--field'] !== custom.vars['--popover'], '--field lifts above --popover')
    assert.equal(custom.vars['--foreground'], '#e6edf3')
    assert.equal(custom.vars['--sidebar-foreground'], '#e6edf3')
    assert.equal(custom.vars['--brand-accent'], '#38bdf8')
    assert.equal(custom.vars['--brand-accent-foreground'], '#000000')
    assert.equal(custom.vars['--primary'], '#38bdf8')
    assert.equal(custom.vars['--primary-foreground'], '#000000')
    assert.equal(custom.vars['--ring'], undefined)
    assert.equal(custom.vars['--ring-tab'], 'rgb(230 237 243 / 40%)')
    assert.equal(custom.vars['--code-font-size'], '14px')
    assert.ok(custom.vars['--font-mono'].startsWith('"JetBrains Mono"'))
    assert.ok(custom.vars['--font-sans'].includes('ui-rounded'))
  })

  it('keeps background and sidebar/panels customization completely independent', () => {
    // Surface-only override leaves outer canvas on theme.css default.
    const surfaceOnly = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '', surface: '#1e2030', foreground: '', accent: '' },
    }, false)
    assert.equal(surfaceOnly.vars['--background'], '')
    assert.equal(surfaceOnly.vars['--app-chrome-background'], '')
    assert.equal(surfaceOnly.vars['--card'], '#1e2030')
    assert.equal(surfaceOnly.vars['--sidebar'], '#1e2030')
    assert.ok(surfaceOnly.vars['--popover'] && surfaceOnly.vars['--popover'] !== '#1e2030')
    assert.ok(surfaceOnly.vars['--field'] && surfaceOnly.vars['--field'] !== surfaceOnly.vars['--popover'])
    assert.ok(surfaceOnly.vars['--border'] && surfaceOnly.vars['--hairline'] === surfaceOnly.vars['--border'])

    // Background-only override changes ONLY outer canvas, leaving sidebar & panels untouched.
    const bgOnly = readAppearance(JSON.stringify({
      colors: { background: '#a32c2c', foreground: '#e6edf3', accent: '#38bdf8' },
    }))
    assert.equal(bgOnly.colors.surface, '')
    const bgOnlyVars = appearanceVars(bgOnly, false)
    assert.equal(bgOnlyVars.vars['--background'], '#a32c2c')
    assert.equal(bgOnlyVars.vars['--app-chrome-background'], '#a32c2c')
    assert.equal(bgOnlyVars.vars['--card'], '')
    assert.equal(bgOnlyVars.vars['--sidebar'], '')
    assert.equal(bgOnlyVars.vars['--popover'], '')
    assert.equal(bgOnlyVars.vars['--border'], '')
    assert.equal(effectiveColor(bgOnly.colors, 'surface'), DEFAULT_SURFACE)

    // Custom background paired with explicit default charcoal surface normalizes surface to default.
    const paired = readAppearance(JSON.stringify({
      colors: { background: '#000000', surface: DEFAULT_SURFACE, foreground: '', accent: '' },
    }))
    assert.equal(paired.colors.surface, '')
    const pairedVars = appearanceVars(paired, false)
    assert.equal(pairedVars.vars['--background'], '#000000')
    assert.equal(pairedVars.vars['--card'], '')
    assert.equal(pairedVars.vars['--sidebar'], '')
  })

  it('applies vars and data-motion to :root and wires toastTimeout to popups preference', () => {
    saveAppearance({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#0d1117', surface: '#161b22', foreground: '', accent: '#10b981' },
      uiSize: 19,
      motion: 'reduce',
      popups: 'keep',
    })
    assert.equal(document.documentElement.style.getPropertyValue('--background'), '#0d1117')
    assert.equal(document.documentElement.style.getPropertyValue('--sidebar'), '#161b22')
    assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), '#10b981')
    assert.equal(document.documentElement.style.fontSize, '19px')
    assert.equal(document.documentElement.dataset.motion, 'reduce')
    assert.equal(toastTimeout(3500), 0)

    saveAppearance(DEFAULT_APPEARANCE)
    assert.equal(document.documentElement.style.getPropertyValue('--background'), '')
    assert.equal(document.documentElement.style.getPropertyValue('--sidebar'), '')
    assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), '')
    assert.equal(document.documentElement.style.fontSize, '17px')
    assert.equal(document.documentElement.dataset.motion, undefined)
    assert.equal(toastTimeout(3500), 3500)
  })

  it('detects installed fonts via width difference and rejects invalid names', () => {
    const fakeMeasure = (font: string) => (font.includes('"JetBrains Mono"') ? 142 : 120)
    assert.equal(installedFont('JetBrains Mono', fakeMeasure), true)
    assert.equal(installedFont('Missing Font', fakeMeasure), false)
    assert.equal(installedFont('Bad";font', fakeMeasure), false)
    assert.equal(installedFont('   ', fakeMeasure), false)
  })

  it('derives scrollbar and selection tokens on slate and light backgrounds and leaves defaults untouched', () => {
    const accentOnly = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '', surface: '', foreground: '', accent: '#10b981' },
      contrast: 'more',
    }, false)
    assert.equal(accentOnly.vars['--app-scrollbar-thumb'], '')
    assert.equal(accentOnly.vars['--app-scrollbar-thumb-hover'], '')
    assert.equal(accentOnly.vars['--selection-background'], '')

    const slate = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#1e2430', surface: '', foreground: '', accent: '' },
    }, false)
    assert.equal(slate.vars['--app-scrollbar-thumb'], 'rgb(237 237 237 / 18%)')
    assert.equal(slate.vars['--app-scrollbar-thumb-hover'], 'rgb(237 237 237 / 36%)')
    assert.equal(slate.vars['--selection-background'], 'rgb(237 237 237 / 22%)')

    const lightWithDarkFg = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#f5f5f5', surface: '', foreground: '#171717', accent: '' },
    }, false)
    assert.equal(lightWithDarkFg.vars['--app-scrollbar-thumb'], 'rgb(23 23 23 / 22%)')
    assert.equal(lightWithDarkFg.vars['--app-scrollbar-thumb-hover'], 'rgb(23 23 23 / 40%)')
    assert.equal(lightWithDarkFg.vars['--selection-background'], 'rgb(23 23 23 / 18%)')

    const lightHighContrast = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#f5f5f5', surface: '', foreground: '#171717', accent: '' },
      contrast: 'more',
    }, false)
    assert.equal(lightHighContrast.vars['--app-scrollbar-thumb'], 'rgb(23 23 23 / 32%)')
    assert.equal(lightHighContrast.vars['--app-scrollbar-thumb-hover'], 'rgb(23 23 23 / 50%)')
    assert.equal(lightHighContrast.vars['--selection-background'], 'rgb(23 23 23 / 24%)')

    const lightDefaultFg = appearanceVars({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#f5f5f5', surface: '', foreground: '', accent: '' },
    }, false)
    assert.equal(lightDefaultFg.vars['--app-scrollbar-thumb'], 'rgb(0 0 0 / 22%)')
    assert.equal(lightDefaultFg.vars['--app-scrollbar-thumb-hover'], 'rgb(0 0 0 / 40%)')
    assert.equal(lightDefaultFg.vars['--selection-background'], 'rgb(0 0 0 / 18%)')
  })

  it('keeps --placeholder WCAG AA (>= 4.5:1) against --field across presets, OLED black and light themes', () => {
    const cases = [
      ...COLOR_PRESETS.map(p => ({ label: p.id, colors: p.colors })),
      { label: 'oled-black', colors: { background: '#000000', surface: '', foreground: '', accent: '' } },
      { label: 'light', colors: { background: '#f5f5f5', surface: '#ebebeb', foreground: '#171717', accent: '' } },
    ]
    for (const c of cases) {
      const { vars } = appearanceVars({ ...DEFAULT_APPEARANCE, colors: c.colors }, false)
      const field = vars['--field'] || DEFAULT_FIELD
      const placeholder = vars['--placeholder'] || '#8c8c8c'
      assert.ok(
        contrastRatio(field, placeholder) >= 4.5,
        `${c.label}: placeholder ${placeholder} on field ${field} contrast ${contrastRatio(field, placeholder).toFixed(2)} < 4.5`,
      )
    }
  })

  it('keeps hovered menu --popup-accent readable (>= 4.5:1) under increased contrast across themes', () => {
    const cases = [
      ...COLOR_PRESETS.map(p => ({ label: p.id, colors: p.colors })),
      { label: 'oled-black', colors: { background: '#000000', surface: '', foreground: '', accent: '' } },
      { label: 'light', colors: { background: '#f5f5f5', surface: '#ebebeb', foreground: '#171717', accent: '' } },
    ]
    for (const c of cases) {
      const normal = appearanceVars({ ...DEFAULT_APPEARANCE, colors: c.colors, contrast: 'normal' }, false)
      const high = appearanceVars({ ...DEFAULT_APPEARANCE, colors: c.colors, contrast: 'more' }, false)
      const fg = effectiveColor(c.colors, 'foreground')
      const popupAccent = high.vars['--popup-accent']
      const muted = high.vars['--muted-foreground']
      assert.ok(popupAccent, `${c.label}: --popup-accent should be set under increased contrast`)
      assert.ok(
        contrastRatio(fg, popupAccent) >= 4.5,
        `${c.label}: fg ${fg} on --popup-accent ${popupAccent} contrast ${contrastRatio(fg, popupAccent).toFixed(2)} < 4.5`,
      )
      assert.ok(
        contrastRatio(muted, popupAccent) >= 4.5,
        `${c.label}: muted ${muted} on --popup-accent ${popupAccent} contrast ${contrastRatio(muted, popupAccent).toFixed(2)} < 4.5`,
      )
      if (normal.vars['--popup-accent']) {
        assert.equal(popupAccent, normal.vars['--popup-accent'], `${c.label}: increased contrast must not lighten --popup-accent`)
      }
    }
  })

  it('derives --dialog-shadow ring from var(--hairline-strong) in design-tokens.css', () => {
    const css = readFileSync(new URL('../src/styles/design-tokens.css', import.meta.url), 'utf8')
    const match = /--dialog-shadow:\s*([^;]+);/.exec(css)
    assert.ok(match, '--dialog-shadow declaration should exist')
    assert.ok(match[1].includes('var(--hairline-strong)'), 'dialog ring should use var(--hairline-strong)')
    assert.ok(!match[1].includes('#2e2e2e'), 'dialog ring must not hardcode #2e2e2e')
  })

  it('pauses visible animations live when in-app data-motion="reduce" toggles', () => {
    const originalIO = globalThis.IntersectionObserver
    let notify: IntersectionObserverCallback | null = null
    let instance: IntersectionObserver | null = null
    class FakeIO {
      constructor(cb: IntersectionObserverCallback) {
        notify = cb
        instance = this as unknown as IntersectionObserver
      }
      observe() {}
      unobserve() {}
      disconnect() {}
    }
    globalThis.IntersectionObserver = FakeIO as unknown as typeof IntersectionObserver

    const el = document.createElement('div')
    document.body.appendChild(el)
    let stop: (() => void) | undefined
    try {
      stop = observeVisibleAnimation(el)
      assert.ok(notify && instance)
      notify([{ target: el, isIntersecting: true } as unknown as IntersectionObserverEntry], instance)
      assert.equal(el.style.getPropertyValue('--visible-animation-state'), 'running')
      saveAppearance({ ...DEFAULT_APPEARANCE, motion: 'reduce' })
      assert.equal(el.style.getPropertyValue('--visible-animation-state'), 'paused')
      saveAppearance(DEFAULT_APPEARANCE)
      assert.equal(el.style.getPropertyValue('--visible-animation-state'), 'running')
    } finally {
      stop?.()
      el.remove()
      globalThis.IntersectionObserver = originalIO
    }
  })
})
