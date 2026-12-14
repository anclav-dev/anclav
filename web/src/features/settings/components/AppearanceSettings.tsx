/* Settings → Appearance: colours (background, sidebar & panels, foreground,
   accent with presets), interface typography, code (syntax theme with live
   preview, code font, code size) and accessibility (motion, contrast, pop-up
   messages). Persisted locally (`shared/appearance`) and applied immediately
   to `:root`. */
import { useState } from 'react'
import {
  ALargeSmallIcon, BellIcon, ChevronDownIcon, ContrastIcon, PaintBucketIcon, PaletteIcon, PanelLeftIcon,
  SlidersHorizontalIcon, SparklesIcon, SquareDashedIcon, TriangleAlertIcon, TypeIcon, WindIcon,
} from 'lucide-react'

import { api } from '~/shared/api'
import {
  DEFAULT_APPEARANCE, saveAppearance, UI_FONT_PREVIEWS, UI_SIZES, type Appearance, type Contrast,
  type Motion, type Popups, type UiFont,
} from '~/shared/appearance'
import {
  COLOR_PRESETS, contrastRatio, DEFAULT_COLORS, effectiveColor, hasCustomColors,
  matchColorPreset, type AppearanceColors,
} from '~/shared/color-math'
import { num, t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { useAppearance } from '~/shared/useAppearance'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { showError } from '~/shared/ui/error-toast'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'

import { CodeAppearanceSection } from './CodeAppearanceSection'
import { ColorPickerRow } from './ColorPickerRow'

const WCAG_AA_RATIO = 4.5

function uiFontOptions(): SelectOption<UiFont>[] {
  return [
    { value: 'geist', label: t('Geist'), font: UI_FONT_PREVIEWS.geist },
    { value: 'system', label: t('System', undefined, 'font'), font: UI_FONT_PREVIEWS.system },
    { value: 'rounded', label: t('Rounded'), font: UI_FONT_PREVIEWS.rounded },
    { value: 'serif', label: t('Serif'), font: UI_FONT_PREVIEWS.serif },
    { value: 'mono', label: t('Monospace'), font: UI_FONT_PREVIEWS.mono },
  ]
}

function motionOptions(): SelectOption<Motion>[] {
  return [
    { value: 'system', label: t('Match system') },
    { value: 'reduce', label: t('Reduce motion') },
  ]
}

function contrastOptions(): SelectOption<Contrast>[] {
  return [
    { value: 'system', label: t('Match system') },
    { value: 'more', label: t('Increased') },
    { value: 'normal', label: t('Normal', undefined, 'contrast') },
  ]
}

function popupOptions(): SelectOption<Popups>[] {
  return [
    { value: 'auto', label: t('Go away by themselves') },
    { value: 'keep', label: t('Until I close them') },
  ]
}

function presetLabel(id: string): string {
  switch (id) {
    case 'anclav': return 'anclav'
    case 'midnight': return t('Midnight')
    case 'obsidian': return t('Obsidian')
    case 'graphite': return t('Graphite')
    case 'emerald': return t('Emerald')
    case 'violet': return t('Violet')
    default: return id
  }
}

export function AppearanceSettings() {
  const look = useAppearance()
  const set = (patch: Partial<Appearance>) => {
    const next = { ...look, ...patch }
    saveAppearance(next)
    if (patch.uiSize !== undefined) {
      api.setUiSize(next.uiSize).catch((e: unknown) => showError(e))
    }
  }
  return (
    <>
      <ColorsSection colors={look.colors} onChange={colors => set({ colors })} />
      <TypographySection look={look} onChange={set} />
      <CodeAppearanceSection look={look} onChange={set} />
      <AccessibilitySection look={look} onChange={set} />
    </>
  )
}

function ColorsSection({ colors, onChange }: {
  colors: AppearanceColors
  onChange: (colors: AppearanceColors) => void
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const setColor = (key: keyof AppearanceColors, value: string) => onChange({ ...colors, [key]: value })
  const fg = effectiveColor(colors, 'foreground')
  const bgRatio = contrastRatio(effectiveColor(colors, 'background'), fg)
  const surfaceRatio = contrastRatio(effectiveColor(colors, 'surface'), fg)
  const lowContrast = Math.min(bgRatio, surfaceRatio) < WCAG_AA_RATIO
  const surfaceFallback = effectiveColor({ ...colors, surface: '' }, 'surface')
  const contrastLine = (
    <span className={cn('inline-flex items-center gap-1.5 tabular-nums',
      lowContrast ? 'text-warning-foreground' : 'text-muted-foreground')}>
      {lowContrast ? <TriangleAlertIcon aria-hidden className="size-3.5 shrink-0 text-warning-foreground" /> : null}
      <span>{t('Contrast {bg}:1 canvas · {surface}:1 panels', { bg: num(bgRatio, 1), surface: num(surfaceRatio, 1) })}</span>
      {lowContrast ? <span>· {t('low contrast, text may be hard to read')}</span> : null}
    </span>
  )

  return (
    <SettingsSection
      title={t('Colours')}
      icon={<PaletteIcon />}
      headerAction={hasCustomColors(colors) ? (
        <Button size="xs" variant="ghost" onClick={() => onChange({ ...DEFAULT_COLORS })}>
          {t('Reset colours')}
        </Button>
      ) : undefined}
    >
      <ColorPresetsRow colors={colors} onPick={onChange} />
      <Collapsible open={advancedOpen} onOpenChange={setAdvancedOpen} className="overflow-clip last:rounded-b-lg">
        <ListRowButton
          flush
          aria-expanded={advancedOpen}
          leading={<SlidersHorizontalIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={t('Advanced')}
          description={lowContrast ? contrastLine : t('Custom hex colours for background, panels, text and accent')}
          trailing={(
            <ChevronDownIcon aria-hidden className={cn(
              'size-4 text-muted-foreground transition-transform duration-hover ease-out motion-reduce:transition-none',
              advancedOpen && 'rotate-180',
            )} />
          )}
          onClick={() => setAdvancedOpen(v => !v)}
        />
        <CollapsiblePanel>
          <SettingsGroup variant="fold">
            <ColorPickerRow
              role="background"
              title={t('Background')}
              icon={<PaintBucketIcon />}
              description={t('Outer canvas of the app window.')}
              value={colors.background}
              onChange={v => setColor('background', v)}
            />
            <ColorPickerRow
              role="surface"
              title={t('Sidebar & panels')}
              icon={<PanelLeftIcon />}
              description={t('Sidebar, cards, dialogs and popup surfaces.')}
              value={colors.surface}
              defaultHex={surfaceFallback}
              onChange={v => setColor('surface', v)}
            />
            <ColorPickerRow
              role="foreground"
              title={t('Foreground')}
              icon={<TypeIcon />}
              description={t('Primary text colour; muted captions and labels follow automatically.')}
              status={contrastLine}
              value={colors.foreground}
              onChange={v => setColor('foreground', v)}
            />
            <ColorPickerRow
              role="accent"
              title={t('Accent')}
              icon={<SparklesIcon />}
              description={t('Primary buttons and active highlights.')}
              value={colors.accent}
              onChange={v => setColor('accent', v)}
            />
          </SettingsGroup>
        </CollapsiblePanel>
      </Collapsible>
    </SettingsSection>
  )
}

function TypographySection({ look, onChange }: {
  look: Appearance
  onChange: (patch: Partial<Appearance>) => void
}) {
  const customTypography = look.uiFont !== DEFAULT_APPEARANCE.uiFont
    || look.uiSize !== DEFAULT_APPEARANCE.uiSize
  const resetTypography = () => onChange({
    uiFont: DEFAULT_APPEARANCE.uiFont,
    uiSize: DEFAULT_APPEARANCE.uiSize,
  })
  return (
    <SettingsSection
      title={t('Typography')}
      icon={<TypeIcon />}
      headerAction={customTypography ? (
        <Button size="xs" variant="ghost" onClick={resetTypography}>
          {t('Reset typography')}
        </Button>
      ) : undefined}
    >
      <SettingsRow
        title={t('Interface font')}
        icon={<TypeIcon />}
        control={
          <OptionSelect<UiFont>
            label={t('Interface font')}
            className="w-48"
            value={look.uiFont}
            options={uiFontOptions()}
            onChange={uiFont => onChange({ uiFont })}
          />
        }
      />
      <SettingsRow
        title={t('Interface size')}
        icon={<ALargeSmallIcon />}
        description={t('Scales text, spacing and icons across every window.')}
        control={
          <OptionSelect<string>
            label={t('Interface size')}
            className="w-48"
            value={String(look.uiSize)}
            options={UI_SIZES.map(n => ({
              value: String(n),
              label: n === DEFAULT_APPEARANCE.uiSize ? t('Default · {n} px', { n }) : t('{n} px', { n }),
            }))}
            onChange={v => onChange({ uiSize: Number(v) })}
          />
        }
      />
    </SettingsSection>
  )
}

function AccessibilitySection({ look, onChange }: {
  look: Appearance
  onChange: (patch: Partial<Appearance>) => void
}) {
  return (
    <SettingsSection title={t('Accessibility')} icon={<ContrastIcon />}>
      <SettingsRow
        title={t('Motion')}
        icon={<WindIcon />}
        description={t('Fewer animations in the app, or match this computer.')}
        control={
          <OptionSelect<Motion>
            label={t('Motion')}
            className="w-56"
            value={look.motion}
            options={motionOptions()}
            onChange={motion => onChange({ motion })}
          />
        }
      />
      <SettingsRow
        title={t('Contrast')}
        icon={<ContrastIcon />}
        description={t('Stronger text and borders, or match this computer.')}
        control={
          <OptionSelect<Contrast>
            label={t('Contrast')}
            className="w-56"
            value={look.contrast}
            options={contrastOptions()}
            onChange={contrast => onChange({ contrast })}
          />
        }
      />
      <SettingsRow
        title={t('Pop-up messages')}
        icon={<BellIcon />}
        description={t('Keep them on screen until you close them; otherwise they go away after a few seconds.')}
        control={
          <OptionSelect<Popups>
            label={t('Pop-up messages')}
            className="w-56"
            value={look.popups}
            options={popupOptions()}
            onChange={popups => onChange({ popups })}
          />
        }
      />
    </SettingsSection>
  )
}

function ColorPresetsRow({ colors, onPick }: {
  colors: AppearanceColors
  onPick: (next: AppearanceColors) => void
}) {
  const activeId = matchColorPreset(colors)
  return (
    <SettingsRow title={t('Presets')} icon={<SquareDashedIcon />}>
      <div className="flex flex-wrap gap-1.5 pt-2 pb-2" role="group" aria-label={t('Colour presets')}>
        {COLOR_PRESETS.map(preset => {
          const active = preset.id === activeId
          return (
            <Button key={preset.id} size="xs" variant={active ? 'outline' : 'surface'}
              aria-pressed={active}
              data-pressed={active ? '' : undefined}
              onClick={() => onPick({ ...preset.colors })}>
              <span aria-hidden className="flex shrink-0 overflow-hidden rounded-xs border border-border/60">
                <span className="size-2.5" style={{ backgroundColor: preset.preview.background }} />
                <span className="size-2.5" style={{ backgroundColor: preset.preview.surface }} />
                <span className="size-2.5" style={{ backgroundColor: preset.preview.foreground }} />
                <span className="size-2.5" style={{ backgroundColor: preset.preview.accent }} />
              </span>
              <span>{presetLabel(preset.id)}</span>
            </Button>
          )
        })}
      </div>
    </SettingsRow>
  )
}
