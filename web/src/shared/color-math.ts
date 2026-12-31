/* Pure colour math, WCAG contrast helpers, curated swatches, presets and
   surface-variable derivation for Settings → Appearance. No React, no DOM —
   tested directly in Node. All colour literals live here (design.ts). */

export type Rgb = { r: number; g: number; b: number }
export type Hsv = { h: number; s: number; v: number }
export type ColorRole = 'background' | 'surface' | 'foreground' | 'accent'

export type AppearanceColors = {
  background: string
  surface: string
  foreground: string
  accent: string
}

export type ColorPreset = {
  id: string
  label: string
  colors: AppearanceColors
  preview: AppearanceColors
}

/** anclav Carbon dark default reference hex values (`styles/theme.css`). */
export const DEFAULT_BACKGROUND = '#141414'
export const DEFAULT_SURFACE = '#080808'
export const DEFAULT_FIELD = '#1e1e1e'
export const DEFAULT_FOREGROUND = '#ededed'
/** sRGB equivalent of `oklch(0.57 0.175 45)` (`--brand-accent`, WCAG AA 4.79:1 with `#ffffff`). */
export const DEFAULT_ACCENT = '#c64a00'

export const DEFAULT_COLORS: AppearanceColors = { background: '', surface: '', foreground: '', accent: '' }

export const ROLE_DEFAULTS: Record<ColorRole, string> = {
  background: DEFAULT_BACKGROUND, surface: DEFAULT_SURFACE, foreground: DEFAULT_FOREGROUND, accent: DEFAULT_ACCENT,
}

const WHITE = '#ffffff'
const BLACK = '#000000'

/** Hue bar background (0..360 deg). Inline style keeps static css-census untouched. */
export const HUE_SPECTRUM_GRADIENT =
  'linear-gradient(to right, #ff0000 0%, #ffff00 17%, #00ff00 33%, #00ffff 50%, #0000ff 67%, #ff00ff 83%, #ff0000 100%)'

/** High-contrast thumb styling for the 2D palette and hue bar. */
export const PICKER_THUMB_BORDER = WHITE
export const PICKER_THUMB_SHADOW = '0 0 0 1px rgba(0, 0, 0, 0.72), 0 1px 3px rgba(0, 0, 0, 0.6)'

/** Curated quick swatches tailored to each colour role. */
export const ROLE_SWATCHES: Record<ColorRole, readonly string[]> = {
  background: ['#141414', '#111111', '#080808', '#000000', '#0d1117', '#121316', '#0e0b16', '#07110d'],
  surface: ['#080808', '#0e0e0e', '#111111', '#171717', '#161b22', '#1a1c21', '#171324', '#0e1d17'],
  foreground: ['#ededed', '#ffffff', '#e4e4e7', '#d4d4d8', '#f4f1ea', '#e2e8f0', '#dbeafe', '#d1fae5'],
  accent: ['#c64a00', '#10b981', '#06b6d4', '#6366f1', '#8b5cf6', '#f43f5e', '#f59e0b', '#a1a1aa'],
}

const preset = (id: string, label: string, colors: AppearanceColors): ColorPreset =>
  ({ id, label, colors, preview: colors })

/** One-click colour presets; `anclav` clears overrides back to `theme.css`. */
export const COLOR_PRESETS: readonly ColorPreset[] = [
  {
    id: 'anclav',
    label: 'anclav',
    colors: { ...DEFAULT_COLORS },
    preview: { background: DEFAULT_BACKGROUND, surface: DEFAULT_SURFACE, foreground: DEFAULT_FOREGROUND, accent: DEFAULT_ACCENT },
  },
  preset('midnight', 'Midnight', { background: '#0b0f17', surface: '#121824', foreground: '#e6edf3', accent: '#38bdf8' }),
  preset('obsidian', 'Obsidian', { background: '#0d1117', surface: '#161b22', foreground: '#e6edf3', accent: '#c64a00' }),
  preset('graphite', 'Graphite', { background: '#121316', surface: '#1a1c21', foreground: '#eceef2', accent: '#a1a1aa' }),
  preset('emerald', 'Emerald', { background: '#07110d', surface: '#0e1d17', foreground: '#e6f4ee', accent: '#10b981' }),
  preset('violet', 'Violet', { background: '#0e0b16', surface: '#171324', foreground: '#eeeaf8', accent: '#8b5cf6' }),
]

const HEX_SHORT = /^#?([0-9a-fA-F]{3})$/
const HEX_FULL = /^#?([0-9a-fA-F]{6})$/
const LIGHT_LUMINANCE_THRESHOLD = 0.35
const MIN_INK_CONTRAST = 3
const MIN_TEXT_CONTRAST = 4.5

const clamp = (n: number, min: number, max: number) => Math.min(max, Math.max(min, n))

/** Normalize `#rgb`, `rgb`, `#rrggbb`, or `rrggbb` to lowercase `#rrggbb`.
 *  Returns `null` for anything else (blocks CSS injection strings). */
export function normalizeHex(raw: string): string | null {
  const clean = raw.trim()
  const full = HEX_FULL.exec(clean)
  if (full) return `#${full[1].toLowerCase()}`
  const short = HEX_SHORT.exec(clean)
  if (!short) return null
  const [r, g, b] = short[1].toLowerCase()
  return `#${r}${r}${g}${g}${b}${b}`
}

export function isValidHex(raw: string): boolean { return normalizeHex(raw) !== null }

export function hexToRgb(hex: string): Rgb | null {
  const norm = normalizeHex(hex)
  if (!norm) return null
  return {
    r: Number.parseInt(norm.slice(1, 3), 16),
    g: Number.parseInt(norm.slice(3, 5), 16),
    b: Number.parseInt(norm.slice(5, 7), 16),
  }
}

export function rgbToHex({ r, g, b }: Rgb): string {
  const part = (v: number) => Math.round(clamp(v, 0, 255)).toString(16).padStart(2, '0')
  return `#${part(r)}${part(g)}${part(b)}`
}

/** RGB (0..255) → HSV (h: 0..360, s: 0..100, v: 0..100). */
export function rgbToHsv({ r, g, b }: Rgb): Hsv {
  const rn = clamp(r, 0, 255) / 255
  const gn = clamp(g, 0, 255) / 255
  const bn = clamp(b, 0, 255) / 255
  const max = Math.max(rn, gn, bn)
  const min = Math.min(rn, gn, bn)
  const delta = max - min
  let h = 0
  if (delta > 0) {
    if (max === rn) h = 60 * (((gn - bn) / delta) % 6)
    else if (max === gn) h = 60 * ((bn - rn) / delta + 2)
    else h = 60 * ((rn - gn) / delta + 4)
  }
  if (h < 0) h += 360
  return { h: Math.round(h) % 360, s: Math.round(max === 0 ? 0 : (delta / max) * 100), v: Math.round(max * 100) }
}

/** HSV (h: 0..360, s: 0..100, v: 0..100) → RGB (0..255). */
export function hsvToRgb({ h, s, v }: Hsv): Rgb {
  const hue = ((h % 360) + 360) % 360
  const sat = clamp(s, 0, 100) / 100
  const val = clamp(v, 0, 100) / 100
  const c = val * sat
  const x = c * (1 - Math.abs(((hue / 60) % 2) - 1))
  const m = val - c
  let r1 = 0
  let g1 = 0
  let b1 = 0
  if (hue < 60) { r1 = c; g1 = x }
  else if (hue < 120) { r1 = x; g1 = c }
  else if (hue < 180) { g1 = c; b1 = x }
  else if (hue < 240) { g1 = x; b1 = c }
  else if (hue < 300) { r1 = x; b1 = c }
  else { r1 = c; b1 = x }
  return {
    r: Math.round((r1 + m) * 255),
    g: Math.round((g1 + m) * 255),
    b: Math.round((b1 + m) * 255),
  }
}

export function hexToHsv(hex: string): Hsv {
  const rgb = hexToRgb(hex)
  return rgb ? rgbToHsv(rgb) : { h: 0, s: 0, v: 0 }
}

export function hsvToHex(hsv: Hsv): string { return rgbToHex(hsvToRgb(hsv)) }

/** 2D saturation / value background for a given hue (0..360). */
export function svPaletteBackground(hue: number): string {
  const pure = hsvToHex({ h: hue, s: 100, v: 100 })
  return `linear-gradient(to top, ${BLACK}, transparent), linear-gradient(to right, ${WHITE}, ${pure})`
}

/** Linear sRGB mix: `weightA` in 0..1 gives how much of `hexA` to keep. */
export function mixHex(hexA: string, hexB: string, weightA: number): string {
  const a = hexToRgb(hexA)
  const b = hexToRgb(hexB)
  if (!a || !b) return normalizeHex(hexA) ?? normalizeHex(hexB) ?? BLACK
  const w = clamp(weightA, 0, 1)
  return rgbToHex({
    r: a.r * w + b.r * (1 - w),
    g: a.g * w + b.g * (1 - w),
    b: a.b * w + b.b * (1 - w),
  })
}

const srgbChannel = (v: number): number => {
  const c = clamp(v, 0, 255) / 255
  return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4
}

/** WCAG 2.x relative luminance in [0, 1]. */
export function relativeLuminance(hex: string): number {
  const rgb = hexToRgb(hex)
  if (!rgb) return 0
  return 0.2126 * srgbChannel(rgb.r) + 0.7152 * srgbChannel(rgb.g) + 0.0722 * srgbChannel(rgb.b)
}

/** WCAG contrast ratio between two hex colours in [1, 21]. */
export function contrastRatio(hexA: string, hexB: string): number {
  const l1 = relativeLuminance(hexA)
  const l2 = relativeLuminance(hexB)
  const hi = Math.max(l1, l2)
  const lo = Math.min(l1, l2)
  return (hi + 0.05) / (lo + 0.05)
}

/** Crisp readable text colour (`#ffffff` or `#000000`) on top of `accentHex`. */
export function contrastForeground(accentHex: string): string {
  return contrastRatio(accentHex, WHITE) >= contrastRatio(accentHex, BLACK) ? WHITE : BLACK
}

/** Effective resolved hex for a colour role (falls back to anclav defaults). */
export function effectiveColor(colors: AppearanceColors, role: ColorRole): string {
  return normalizeHex(colors[role]) ?? ROLE_DEFAULTS[role]
}

/** Clean a single role's colour: empty when invalid or equal to anclav default. */
export function cleanRoleColor(raw: unknown, role: ColorRole): string {
  if (typeof raw !== 'string') return ''
  const norm = normalizeHex(raw)
  return !norm || norm === ROLE_DEFAULTS[role] ? '' : norm
}

/** Clean `surface`: independent of `background`, empty when invalid or default. */
export function cleanSurfaceColor(raw: unknown, _hasCustomBackground = false): string {
  return cleanRoleColor(raw, 'surface')
}

export function hasCustomColors(colors: AppearanceColors): boolean {
  return Boolean(colors.background || colors.surface || colors.foreground || colors.accent)
}

/** The matching preset id if all four effective colours match a preset. */
export function matchColorPreset(colors: AppearanceColors): string | null {
  const bg = effectiveColor(colors, 'background')
  const sf = effectiveColor(colors, 'surface')
  const fg = effectiveColor(colors, 'foreground')
  const ac = effectiveColor(colors, 'accent')
  const found = COLOR_PRESETS.find(
    p => p.preview.background === bg && p.preview.surface === sf
      && p.preview.foreground === fg && p.preview.accent === ac,
  )
  return found?.id ?? null
}

const SURFACE_KEYS = [
  '--background', '--app-chrome-background', '--card', '--popover', '--popup',
  '--field', '--secondary', '--muted', '--accent', '--popup-accent', '--border', '--input',
  '--popup-border', '--hairline', '--hairline-strong', '--sidebar',
  '--sidebar-row-hover', '--sidebar-row-active', '--sidebar-row-selected',
  '--sidebar-border', '--sidebar-control-surface',
  '--app-scrollbar-thumb', '--app-scrollbar-thumb-hover',
] as const

const FOREGROUND_KEYS = [
  '--foreground', '--card-foreground', '--popover-foreground',
  '--secondary-foreground', '--accent-foreground', '--muted-foreground',
  '--placeholder', '--secondary-label', '--sidebar-foreground',
  '--sidebar-muted-foreground', '--selection-background',
  '--ring-tab', '--warning-foreground', '--success-foreground',
] as const

const ACCENT_KEYS = [
  '--brand-accent', '--brand-accent-foreground', '--brand-accent-text',
  '--primary', '--primary-foreground', '--info', '--info-foreground',
] as const

const rgbAlpha = (rgb: Rgb, alphaPercent: number): string =>
  `rgb(${rgb.r} ${rgb.g} ${rgb.b} / ${alphaPercent}%)`

function emptyVars(): Record<string, string> {
  const vars: Record<string, string> = {}
  for (const key of [...SURFACE_KEYS, ...FOREGROUND_KEYS, ...ACCENT_KEYS]) vars[key] = ''
  return vars
}

/** Step a `mixHex(fg, base, weight)` colour toward `fg` until it meets `minRatio`
 *  against `against` (when `fg` itself can reach it). */
function mixWithMinContrast(fg: string, base: string, start: number, against: string, minRatio: number): string {
  const initial = mixHex(fg, base, start)
  if (contrastRatio(initial, against) >= minRatio || contrastRatio(fg, against) < minRatio) return initial
  let lo = start
  let hi = 1
  for (let i = 0; i < 8; i++) {
    const mid = (lo + hi) / 2
    if (contrastRatio(mixHex(fg, base, mid), against) >= minRatio) hi = mid
    else lo = mid
  }
  return mixHex(fg, base, hi)
}

/** Derive harmonious `:root` CSS variables from custom colours + contrast boost.
 *  Empty string values tell `applyAppearance` to remove the property so `theme.css`
 *  defaults stay untouched. */
export function derivedColorVars(colors: AppearanceColors, moreContrast: boolean): Record<string, string> {
  const vars = emptyVars()
  const customBg = cleanRoleColor(colors.background, 'background')
  const customSurface = cleanRoleColor(colors.surface, 'surface')
  const customFg = cleanRoleColor(colors.foreground, 'foreground')
  const customAccent = cleanRoleColor(colors.accent, 'accent')
  if (!customBg && !customSurface && !customFg && !customAccent && !moreContrast) return vars

  const bg = customBg || DEFAULT_BACKGROUND
  const surface = customSurface || DEFAULT_SURFACE
  const fg = customFg || DEFAULT_FOREGROUND
  const refTone = customBg ? bg : surface

  if (customBg) {
    vars['--background'] = bg
    vars['--app-chrome-background'] = bg
  }
  if (customSurface || moreContrast) {
    const surfaceLum = relativeLuminance(surface)
    const bgLum = relativeLuminance(bg)
    const isDarkSurface = surfaceLum < LIGHT_LUMINANCE_THRESHOLD
    const lift = isDarkSurface ? WHITE : BLACK
    // When sidebar/surface is darker than a dark canvas (e.g. #080808 rail + #141414 canvas),
    // lift dialogs, popups, fields, controls and borders above the canvas instead of sinking below it.
    const controlBase = isDarkSurface && bgLum < LIGHT_LUMINANCE_THRESHOLD && bgLum > surfaceLum ? bg : surface
    const raised = mixHex(controlBase, lift, 0.96)
    const elevated = mixHex(controlBase, lift, 0.92)
    const popupAccent = mixHex(controlBase, lift, 0.85)
    const border = mixHex(controlBase, lift, moreContrast ? 0.78 : 0.89)
    const strong = mixHex(controlBase, lift, moreContrast ? 0.70 : 0.82)

    if (customSurface) {
      vars['--card'] = surface
      vars['--sidebar'] = surface
      vars['--popover'] = raised
      vars['--popup'] = elevated
      vars['--field'] = elevated
      vars['--secondary'] = raised
      vars['--muted'] = raised
      vars['--accent'] = elevated
      vars['--sidebar-row-hover'] = mixHex(surface, lift, 0.95)
      vars['--sidebar-row-active'] = mixHex(surface, lift, 0.92)
      vars['--sidebar-row-selected'] = mixHex(surface, lift, 0.91)
      vars['--sidebar-control-surface'] = mixHex(surface, lift, 0.96)
    }
    vars['--border'] = border
    vars['--input'] = strong
    vars['--popup-border'] = strong
    vars['--popup-accent'] = popupAccent
    vars['--hairline'] = border
    vars['--hairline-strong'] = strong
    vars['--sidebar-border'] = border
  }

  const isLight = relativeLuminance(refTone) >= LIGHT_LUMINANCE_THRESHOLD

  if (customFg || customBg || customSurface || moreContrast) {
    const field = vars['--field'] || (isLight ? refTone : DEFAULT_FIELD)
    const muted = mixWithMinContrast(fg, refTone, moreContrast ? 0.80 : 0.68, field, MIN_TEXT_CONTRAST)
    const subtle = mixWithMinContrast(fg, refTone, moreContrast ? 0.66 : 0.52, field, MIN_TEXT_CONTRAST)
    if (customFg) {
      vars['--foreground'] = fg
      vars['--card-foreground'] = fg
      vars['--popover-foreground'] = fg
      vars['--secondary-foreground'] = fg
      vars['--accent-foreground'] = fg
      vars['--sidebar-foreground'] = fg
    }
    vars['--muted-foreground'] = muted
    vars['--sidebar-muted-foreground'] = muted
    vars['--placeholder'] = subtle
    vars['--secondary-label'] = subtle
  }

  if (customBg || customSurface || customFg || moreContrast) {
    const ink = contrastRatio(fg, refTone) >= MIN_INK_CONTRAST ? fg : (isLight ? BLACK : WHITE)
    const inkRgb = hexToRgb(ink)
    if (inkRgb) {
      vars['--ring-tab'] = rgbAlpha(inkRgb, (isLight ? 28 : 24) + (moreContrast ? 16 : 0))
      if (customBg || customSurface || customFg) {
        vars['--app-scrollbar-thumb'] = rgbAlpha(inkRgb, (isLight ? 22 : 18) + (moreContrast ? 10 : 0))
        vars['--app-scrollbar-thumb-hover'] = rgbAlpha(inkRgb, (isLight ? 40 : 36) + (moreContrast ? 10 : 0))
        vars['--selection-background'] = rgbAlpha(inkRgb, (isLight ? 18 : 22) + (moreContrast ? 6 : 0))
      }
    }
    if (isLight) {
      vars['--warning-foreground'] = mixWithMinContrast(ink, '#b45309', 0.12, refTone, MIN_TEXT_CONTRAST)
      vars['--success-foreground'] = mixWithMinContrast(ink, '#15803d', 0.10, refTone, MIN_TEXT_CONTRAST)
      if (!customAccent) {
        const lightAccentText = mixWithMinContrast(ink, DEFAULT_ACCENT, 0.15, refTone, MIN_TEXT_CONTRAST)
        vars['--brand-accent-text'] = lightAccentText
        vars['--info-foreground'] = lightAccentText
      }
    }
  }

  if (customAccent) {
    const onAccent = contrastForeground(customAccent)
    const accentText = mixWithMinContrast(fg, customAccent, 0.28, refTone, MIN_TEXT_CONTRAST)
    vars['--brand-accent'] = customAccent
    vars['--brand-accent-foreground'] = onAccent
    vars['--brand-accent-text'] = accentText
    vars['--primary'] = customAccent
    vars['--primary-foreground'] = onAccent
    vars['--info'] = customAccent
    vars['--info-foreground'] = accentText
  }

  return vars
}
