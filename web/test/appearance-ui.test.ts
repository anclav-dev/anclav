/* Interactive UI tests for Settings → Appearance (`AppearanceSettings`,
   `ColorPickerRow`, presets, low-contrast warnings, and routing). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import {
  APPEARANCE_KEY, applyAppearance, DEFAULT_APPEARANCE, saveAppearance,
} from '../src/shared/appearance.ts'
import {
  COLOR_PRESETS, DEFAULT_ACCENT, DEFAULT_SURFACE,
} from '../src/shared/color-math.ts'
import { AppearanceSettings } from '../src/features/settings/components/AppearanceSettings.tsx'
import { sectionFromHash, searchSections } from '../src/features/settings/model.ts'

afterEach(() => {
  window.localStorage.removeItem(APPEARANCE_KEY)
  applyAppearance(DEFAULT_APPEARANCE)
})

describe('Settings → Appearance UI', () => {
  it('routes #settings/appearance and finds Appearance via section search', () => {
    assert.equal(sectionFromHash('#settings/appearance'), 'appearance')
    assert.ok(searchSections('palette').some(item => item.id === 'appearance'))
    assert.ok(searchSections('sidebar').some(item => item.id === 'appearance'))
    assert.ok(searchSections('syntax').some(item => item.id === 'appearance'))
  })

  it('edits background, sidebar & panels, accent, applies presets and resets colours', async () => {
    renderUi(h(AppearanceSettings))

    // Default preset is strictly lowercase `anclav`, and custom hex inputs start tucked under Advanced.
    const anclavBtn = screen.getByRole('button', { name: 'anclav' })
    assert.equal(anclavBtn.getAttribute('aria-pressed'), 'true')
    const advancedBtn = screen.getByRole('button', { name: /Advanced/ })
    assert.equal(advancedBtn.getAttribute('aria-expanded'), 'false')
    await userClick(advancedBtn)
    assert.equal(advancedBtn.getAttribute('aria-expanded'), 'true')

    // Edit Sidebar & panels independently: updates --sidebar / --card without touching --background.
    const surfaceTrigger = screen.getByRole('button', {
      name: `Sidebar & panels colour: ${DEFAULT_SURFACE.toUpperCase()}`,
    })
    await userClick(surfaceTrigger)
    const surfaceHex = await screen.findByLabelText('Sidebar & panels hex colour')
    await act(async () => {
      fireEvent.change(surfaceHex, { target: { value: '#1c2030' } })
    })
    await waitFor(() => {
      assert.equal(document.documentElement.style.getPropertyValue('--sidebar'), '#1c2030')
      assert.equal(document.documentElement.style.getPropertyValue('--card'), '#1c2030')
      assert.equal(document.documentElement.style.getPropertyValue('--background'), '')
    })

    // Open Accent picker, verify validation & live update.
    const accentTrigger = screen.getByRole('button', {
      name: `Accent colour: ${DEFAULT_ACCENT.toUpperCase()}`,
    })
    await userClick(accentTrigger)
    const hexInput = await screen.findByLabelText('Accent hex colour')
    await act(async () => {
      fireEvent.change(hexInput, { target: { value: '#zzzzzz' } })
      fireEvent.blur(hexInput)
    })
    assert.ok(screen.getByRole('alert'))
    await act(async () => {
      fireEvent.change(hexInput, { target: { value: '#10b981' } })
    })
    await waitFor(() => {
      assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), '#10b981')
    })

    // Clicking Midnight preset applies all 4 colours.
    const midnight = COLOR_PRESETS.find(p => p.id === 'midnight')!
    await userClick(screen.getByRole('button', { name: 'Midnight' }))
    assert.equal(document.documentElement.style.getPropertyValue('--background'), midnight.colors.background)
    assert.equal(document.documentElement.style.getPropertyValue('--sidebar'), midnight.colors.surface)
    assert.equal(document.documentElement.style.getPropertyValue('--foreground'), midnight.colors.foreground)
    assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), midnight.colors.accent)

    // Clicking Reset colours restores anclav defaults.
    await userClick(screen.getByRole('button', { name: 'Reset colours' }))
    assert.equal(document.documentElement.style.getPropertyValue('--background'), '')
    assert.equal(document.documentElement.style.getPropertyValue('--sidebar'), '')
    assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), '')
  })

  it('warns when foreground contrast against background or surface drops below 4.5:1', () => {
    saveAppearance({
      ...DEFAULT_APPEARANCE,
      colors: { background: '#0f0f0f', surface: '#d8d8d8', foreground: '#ededed', accent: '' },
    })
    renderUi(h(AppearanceSettings))
    assert.ok(screen.getByText(/low contrast/))
  })

  it('ignores right-click and external pointer drags and resets stale draft when closing popover', async () => {
    renderUi(h(AppearanceSettings))
    await userClick(screen.getByRole('button', { name: /Advanced/ }))
    const accentTrigger = screen.getByRole('button', {
      name: `Accent colour: ${DEFAULT_ACCENT.toUpperCase()}`,
    })
    await userClick(accentTrigger)

    const svPlane = await screen.findByLabelText('Accent saturation and brightness')
    const hueBar = screen.getByLabelText('Accent hue')
    svPlane.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 100, right: 200, bottom: 100, x: 0, y: 0, toJSON: () => ({}) })
    hueBar.getBoundingClientRect = () => ({ left: 0, top: 0, width: 200, height: 14, right: 200, bottom: 14, x: 0, y: 0, toJSON: () => ({}) })

    await act(async () => {
      fireEvent.pointerDown(svPlane, { button: 2, clientX: 10, clientY: 90 })
      fireEvent.pointerMove(svPlane, { buttons: 1, clientX: 10, clientY: 90 })
      fireEvent.pointerDown(hueBar, { button: 2, clientX: 120 })
      fireEvent.pointerMove(hueBar, { buttons: 1, clientX: 120 })
    })
    assert.equal(document.documentElement.style.getPropertyValue('--brand-accent'), '')

    const hexInput = screen.getByLabelText('Accent hex colour') as HTMLInputElement
    await act(async () => {
      fireEvent.change(hexInput, { target: { value: '#zzzzzz' } })
      fireEvent.blur(hexInput)
    })
    assert.ok(screen.getByRole('alert'))

    await userClick(accentTrigger)
    await userClick(accentTrigger)
    const reopenedInput = await screen.findByLabelText('Accent hex colour') as HTMLInputElement
    assert.equal(reopenedInput.value, DEFAULT_ACCENT.toUpperCase())
    assert.equal(screen.queryByRole('alert'), null)
  })
})
