/* Settings → Appearance: colours (background, surface, foreground, accent),
   typography (interface font), code (syntax theme, code font, code size) and
   accessibility (motion, contrast, pop-up messages). Persisted in `localStorage`
   under `anclav.appearance` (`shared/storage`), applied synchronously to `:root`
   before the first frame so there is zero flash. Pure rules, tested in Node. */
import {
  codeThemeVars, DEFAULT_CODE_THEME, isCodeTheme, type CodeThemeId,
} from '~/shared/code-themes'
import {
  cleanRoleColor, cleanSurfaceColor, DEFAULT_COLORS, derivedColorVars, type AppearanceColors,
} from '~/shared/color-math'
import { readStored, STORAGE_KEYS, writeStoredJson } from '~/shared/storage'

export type UiFont = 'geist' | 'system' | 'rounded' | 'serif' | 'mono'
export type Motion = 'system' | 'reduce'
export type Contrast = 'system' | 'more' | 'normal'
export type Popups = 'auto' | 'keep'

export type Appearance = {
  colors: AppearanceColors
  uiFont: UiFont
  /** Curated syntax theme id (`shared/code-themes`). */
  codeTheme: CodeThemeId
  /** Root interface font size in px (`14..=20`, default `17`). */
  uiSize: number
  /** Custom installed monospace font name; empty keeps Geist Mono. */
  codeFont: string
  /** Code size in px (files, code samples). */
  codeSize: number
  motion: Motion
  contrast: Contrast
  popups: Popups
}

export const APPEARANCE_KEY = STORAGE_KEYS.appearance.name
export const APPEARANCE_EVENT = 'anclav:appearance'

export const UI_SIZES = [14, 15, 16, 17, 18, 19, 20] as const
export const DEFAULT_UI_SIZE = 17

export const DEFAULT_APPEARANCE: Appearance = {
  colors: { ...DEFAULT_COLORS },
  uiFont: 'geist',
  codeTheme: DEFAULT_CODE_THEME,
  uiSize: DEFAULT_UI_SIZE,
  codeFont: '',
  codeSize: 12,
  motion: 'system',
  contrast: 'system',
  popups: 'auto',
}

export const CODE_SIZES = [11, 12, 13, 14, 15, 16] as const

export function normalizeUiSize(raw: unknown): number {
  const n = Number(raw)
  return (UI_SIZES as readonly number[]).includes(n) ? n : DEFAULT_UI_SIZE
}

/** Safe font family name: letters, digits, space, dot, underscore, hyphen — no CSS injection. */
const FONT_NAME = /^[\p{L}\p{N} ._-]{1,60}$/u

const GEIST_PREVIEW = '"Geist", -apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif'
const SYSTEM_STACK = '-apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif, "Apple Color Emoji", "Segoe UI Emoji", "Noto Color Emoji"'
const ROUNDED_STACK = 'ui-rounded, "SF Pro Rounded", -apple-system, BlinkMacSystemFont, system-ui, sans-serif'
const SERIF_STACK = 'ui-serif, "New York", "Iowan Old Style", Georgia, serif'
const MONO_FALLBACK = '"Geist Mono", ui-monospace, "SF Mono", "SFMono-Regular", Menlo, Consolas, "Liberation Mono", monospace'

export const UI_FONT_VALUES: readonly UiFont[] = ['geist', 'system', 'rounded', 'serif', 'mono']
export const MOTION_VALUES: readonly Motion[] = ['system', 'reduce']
export const CONTRAST_VALUES: readonly Contrast[] = ['system', 'more', 'normal']
export const POPUP_VALUES: readonly Popups[] = ['auto', 'keep']

/** Font stacks for rendering each Interface font option in its own face. */
export const UI_FONT_PREVIEWS: Record<UiFont, string> = {
  geist: GEIST_PREVIEW,
  system: SYSTEM_STACK,
  rounded: ROUNDED_STACK,
  serif: SERIF_STACK,
  mono: MONO_FALLBACK,
}

const UI_FONT_STACK: Record<UiFont, string> = {
  geist: '',
  system: SYSTEM_STACK,
  rounded: ROUNDED_STACK,
  serif: SERIF_STACK,
  mono: 'var(--font-mono)',
}

const pick = <T extends string>(value: unknown, list: readonly T[], fallback: T): T =>
  typeof value === 'string' && (list as readonly string[]).includes(value) ? value as T : fallback

function readColors(raw: unknown): AppearanceColors {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return { ...DEFAULT_COLORS }
  const obj = raw as Record<string, unknown>
  const background = cleanRoleColor(obj.background, 'background')
  return {
    background,
    surface: cleanSurfaceColor(obj.surface, Boolean(background)),
    foreground: cleanRoleColor(obj.foreground, 'foreground'),
    accent: cleanRoleColor(obj.accent, 'accent'),
  }
}

export function readAppearance(raw: string | null | undefined): Appearance {
  let got: Record<string, unknown> = {}
  try {
    const parsed = raw ? JSON.parse(raw) as unknown : {}
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) {
      got = parsed as Record<string, unknown>
    }
  } catch {
    // Malformed record: fall back to the default anclav appearance.
  }
  const codeSize = Number(got.codeSize)
  return {
    colors: readColors(got.colors),
    uiFont: pick(got.uiFont, UI_FONT_VALUES, DEFAULT_APPEARANCE.uiFont),
    codeTheme: isCodeTheme(got.codeTheme) ? got.codeTheme : DEFAULT_APPEARANCE.codeTheme,
    uiSize: normalizeUiSize(got.uiSize),
    codeFont: typeof got.codeFont === 'string' && FONT_NAME.test(got.codeFont.trim()) ? got.codeFont.trim() : '',
    codeSize: (CODE_SIZES as readonly number[]).includes(codeSize) ? codeSize : DEFAULT_APPEARANCE.codeSize,
    motion: pick(got.motion, MOTION_VALUES, DEFAULT_APPEARANCE.motion),
    contrast: pick(got.contrast, CONTRAST_VALUES, DEFAULT_APPEARANCE.contrast),
    popups: pick(got.popups, POPUP_VALUES, DEFAULT_APPEARANCE.popups),
  }
}

/** CSS variables (empty string removes the override) and `data-motion` mark for `:root`. */
export function appearanceVars(a: Appearance, systemMoreContrast: boolean): {
  vars: Record<string, string>
  motion: string
} {
  const more = a.contrast === 'more' || (a.contrast === 'system' && systemMoreContrast)
  return {
    vars: {
      ...derivedColorVars(a.colors, more),
      ...codeThemeVars(a.codeTheme),
      '--font-sans': UI_FONT_STACK[a.uiFont],
      '--font-mono': a.codeFont && FONT_NAME.test(a.codeFont)
        ? `"${a.codeFont}", ${MONO_FALLBACK}`
        : '',
      '--code-font-size': a.codeSize !== DEFAULT_APPEARANCE.codeSize ? `${a.codeSize}px` : '',
    },
    motion: a.motion === 'reduce' ? 'reduce' : '',
  }
}

export function loadAppearance(): Appearance {
  try {
    return readAppearance(readStored(STORAGE_KEYS.appearance))
  } catch {
    return DEFAULT_APPEARANCE
  }
}

export function applyAppearance(a: Appearance = loadAppearance(), root: HTMLElement = document.documentElement): void {
  const more = typeof window !== 'undefined'
    && typeof window.matchMedia === 'function'
    && window.matchMedia('(prefers-contrast: more)').matches
  const { vars, motion } = appearanceVars(a, more)
  for (const [name, value] of Object.entries(vars)) {
    if (value) root.style.setProperty(name, value)
    else root.style.removeProperty(name)
  }
  root.style.fontSize = `${normalizeUiSize(a.uiSize)}px`
  if (motion) root.dataset.motion = motion
  else delete root.dataset.motion
}

/** Sync `:root` when another window updates appearance or OS contrast preference changes. */
export function watchAppearance(): () => void {
  const refresh = () => applyAppearance()
  const onStorage = (e: StorageEvent) => { if (e.key === APPEARANCE_KEY || e.key === null) refresh() }
  window.addEventListener('storage', onStorage)
  const mq = typeof window.matchMedia === 'function' ? window.matchMedia('(prefers-contrast: more)') : null
  mq?.addEventListener('change', refresh)
  return () => {
    window.removeEventListener('storage', onStorage)
    mq?.removeEventListener('change', refresh)
  }
}

export function saveAppearance(next: Appearance): void {
  const clean: Appearance = {
    ...next,
    colors: readColors(next.colors),
    codeTheme: isCodeTheme(next.codeTheme) ? next.codeTheme : DEFAULT_CODE_THEME,
    uiSize: normalizeUiSize(next.uiSize),
    codeFont: FONT_NAME.test(next.codeFont.trim()) ? next.codeFont.trim() : '',
  }
  writeStoredJson(STORAGE_KEYS.appearance, clean)
  applyAppearance(clean)
  window.dispatchEvent(new CustomEvent(APPEARANCE_EVENT))
}

/** Syncs `uiSize` from the core (`settings.json` / `ui-size` event) into this
 *  window's root font-size and local appearance cache. */
export function syncUiSizeFromCore(uiSize: number): void {
  const next = normalizeUiSize(uiSize)
  const current = loadAppearance()
  if (current.uiSize !== next) {
    saveAppearance({ ...current, uiSize: next })
  } else {
    document.documentElement.style.fontSize = `${next}px`
  }
}

/** Pop-up message timeout in ms; `0` keeps the message open until dismissed. */
export function toastTimeout(auto: number): number {
  return loadAppearance().popups === 'keep' ? 0 : auto
}

/** Common monospace fonts offered when installed on this computer (`installedFont`). */
export const KNOWN_CODE_FONTS = [
  'SF Mono', 'Menlo', 'Monaco', 'JetBrains Mono', 'Fira Code', 'Fira Mono', 'Cascadia Code',
  'Cascadia Mono', 'Source Code Pro', 'IBM Plex Mono', 'Hack', 'Iosevka', 'Ubuntu Mono',
  'Roboto Mono', 'Inconsolata', 'Victor Mono', 'Geist Mono', 'Commit Mono', 'Monaspace Neon',
  'Monaspace Argon', 'Berkeley Mono', 'Input Mono', 'Operator Mono', 'Consolas', 'Courier New',
  'PT Mono', 'DejaVu Sans Mono', 'Liberation Mono', 'Noto Sans Mono', 'Space Mono',
] as const

/** Detect whether `name` is installed on this computer by comparing canvas glyph widths. */
export function installedFont(name: string, measure: (font: string) => number = canvasWidth): boolean {
  const clean = name.trim()
  if (!clean || !FONT_NAME.test(clean)) return false
  return ['monospace', 'serif'].some(base => measure(`16px "${clean}", ${base}`) !== measure(`16px ${base}`))
}

let canvas: HTMLCanvasElement | null = null
function canvasWidth(font: string): number {
  canvas ||= document.createElement('canvas')
  const ctx = canvas.getContext('2d')
  if (!ctx) return 0
  ctx.font = font
  return ctx.measureText('mmmmmmmmmmlli0O{}=>WwQ@#').width
}
