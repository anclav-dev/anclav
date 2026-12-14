/* Tests for Settings → Appearance → Code: curated dark syntax themes,
   `--code-*` CSS custom property application/cleanup, `.hljs-*` + `syntaxStyle`
   wiring, live `CodeThemePreview` rendering, and cross-window codeFont sync. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen } from './render.ts'
import {
  APPEARANCE_KEY, applyAppearance, appearanceVars, DEFAULT_APPEARANCE,
  readAppearance, saveAppearance,
} from '../src/shared/appearance.ts'
import {
  CODE_THEMES, codeThemeVars, DEFAULT_CODE_THEME, getCodeTheme, isCodeTheme,
} from '../src/shared/code-themes.ts'
import { isValidHex } from '../src/shared/color-math.ts'
import { syntaxStyle } from '../src/shared/ui/syntax-theme.ts'
import { AppearanceSettings } from '../src/features/settings/components/AppearanceSettings.tsx'
import { CodeThemePreview } from '../src/features/settings/components/CodeThemePreview.tsx'

afterEach(() => {
  window.localStorage.removeItem(APPEARANCE_KEY)
  applyAppearance(DEFAULT_APPEARANCE)
})

describe('code themes', () => {
  it('defines all 17 curated dark themes with valid hex tokens', () => {
    assert.equal(DEFAULT_CODE_THEME, 'anclav-dark')
    assert.equal(CODE_THEMES.length, 17)
    assert.equal(CODE_THEMES[0]?.id, 'anclav-dark')
    assert.equal(CODE_THEMES[0]?.label, 'anclav dark')

    for (const entry of CODE_THEMES) {
      assert.equal(isCodeTheme(entry.id), true)
      for (const [token, hex] of Object.entries(entry.tokens)) {
        assert.equal(isValidHex(hex), true, `${entry.id}.${token} = ${hex}`)
      }
    }
    assert.equal(isCodeTheme('unknown-theme'), false)
    assert.equal(isCodeTheme(42), false)
  })

  it('leaves :root clean for anclav-dark, sets --code-* for custom themes, and cleans up on revert', () => {
    const defVars = codeThemeVars(DEFAULT_CODE_THEME)
    assert.equal(Object.keys(defVars).length, 14)
    assert.ok(Object.values(defVars).every(v => v === ''), 'default codeTheme must emit empty strings')
    assert.ok(Object.values(appearanceVars(DEFAULT_APPEARANCE, false).vars).every(v => v === ''))

    const dracula = getCodeTheme('dracula')
    saveAppearance({ ...DEFAULT_APPEARANCE, codeTheme: 'dracula' })
    assert.equal(document.documentElement.style.getPropertyValue('--code-surface'), dracula.tokens.bg)
    assert.equal(document.documentElement.style.getPropertyValue('--code-fg'), dracula.tokens.fg)
    assert.equal(document.documentElement.style.getPropertyValue('--code-keyword'), dracula.tokens.keyword)
    assert.equal(document.documentElement.style.getPropertyValue('--code-string'), dracula.tokens.string)
    assert.equal(document.documentElement.style.getPropertyValue('--code-added-bg'), dracula.tokens.addedBg)
    assert.equal(document.documentElement.style.getPropertyValue('--code-removed-bg'), dracula.tokens.removedBg)

    const stored = readAppearance(window.localStorage.getItem(APPEARANCE_KEY))
    assert.equal(stored.codeTheme, 'dracula')
    assert.equal(readAppearance(JSON.stringify({ codeTheme: 'bogus' })).codeTheme, DEFAULT_CODE_THEME)

    // Reverting from dracula back to anclav-dark removes every --code-* property from :root.
    saveAppearance({ ...DEFAULT_APPEARANCE, codeTheme: DEFAULT_CODE_THEME })
    for (const key of Object.keys(defVars)) {
      assert.equal(document.documentElement.style.getPropertyValue(key), '', `${key} must be removed`)
    }
  })

  it('wires both syntaxStyle and .hljs-* CSS rules to --code-* variables with semantic fallbacks', () => {
    assert.equal(syntaxStyle(['keyword'])?.color, 'var(--code-keyword, #ff678d)')
    assert.equal(syntaxStyle(['string'])?.color, 'var(--code-string, #5ecc71)')
    assert.equal(syntaxStyle(['comment'])?.color, 'var(--code-comment, #737373)')
    assert.equal(syntaxStyle(['title'])?.color, 'var(--code-title, #9d6afb)')
    assert.equal(syntaxStyle(['params'])?.color, 'var(--code-fg, var(--foreground))')

    const css = readFileSync(new URL('../src/styles/appearance.css', import.meta.url), 'utf8')
    for (const sel of ['.hljs', '.hljs-comment', '.hljs-keyword', '.hljs-string', '.hljs-number', '.hljs-title', '.hljs-type', '.hljs-attr', '.hljs-meta', '.hljs-addition', '.hljs-deletion']) {
      assert.ok(css.includes(sel), `appearance.css should style ${sel}`)
    }
    assert.ok(css.includes('var(--code-surface, var(--card))'))
    assert.ok(css.includes('var(--code-comment, var(--muted-foreground))'))
    assert.ok(css.includes('var(--code-added-bg, transparent)'))
    assert.ok(css.includes('var(--code-removed-bg, var(--error-surface))'))
  })

  it('renders live 4-line syntax + diff preview using semantic tokens for default and theme hex for custom', () => {
    const view = renderUi(h(CodeThemePreview, { theme: DEFAULT_CODE_THEME }))
    const defPreview = document.querySelector('[data-slot="code-theme-preview"]') as HTMLElement | null
    assert.ok(defPreview, 'default CodeThemePreview should mount')
    assert.equal(defPreview.style.backgroundColor, 'var(--card)')
    assert.equal(defPreview.style.color, 'var(--foreground)')

    view.rerender(h(CodeThemePreview, { theme: 'nord' }))
    const preview = document.querySelector('[data-slot="code-theme-preview"]') as HTMLElement | null
    assert.ok(preview)
    assert.equal(preview.dataset.codeTheme, 'nord')
    assert.equal(preview.querySelectorAll('[data-diff]').length, 4)
    assert.equal(preview.querySelectorAll('[data-diff="removed"]').length, 1)
    assert.equal(preview.querySelectorAll('[data-diff="added"]').length, 1)
    assert.ok(preview.style.fontFamily.includes('--font-mono'))
    assert.ok(preview.style.fontSize.includes('--code-font-size'))
  })

  it('shows the Code section and syncs custom code font when updated externally', async () => {
    renderUi(h(AppearanceSettings))
    assert.ok(screen.getByText('Code'))
    assert.ok(screen.getByText('Code theme'))
    assert.ok(screen.getByText('Code font'))
    assert.ok(screen.getByText('Code size'))
    assert.ok(document.querySelector('[data-slot="code-theme-preview"]'))
    assert.equal(screen.queryByLabelText('Font name'), null)

    await act(async () => {
      saveAppearance({ ...DEFAULT_APPEARANCE, codeFont: 'Custom Mono Test' })
    })
    const input = screen.getByLabelText('Font name') as HTMLInputElement
    assert.equal(input.value, 'Custom Mono Test')

    await act(async () => {
      saveAppearance({ ...DEFAULT_APPEARANCE, codeFont: '' })
    })
    assert.equal(screen.queryByLabelText('Font name'), null)
  })
})
