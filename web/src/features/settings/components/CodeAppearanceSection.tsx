/* Settings → Appearance → Code: syntax theme with live 4-line code + diff
   preview, installed monospace font picker with custom «Other…» input, and
   code size (11..16 px). Matches veil's Code section layout. */
import { useMemo, useState } from 'react'
import { ALargeSmallIcon, CodeIcon, PaletteIcon } from 'lucide-react'

import {
  CODE_SIZES, DEFAULT_APPEARANCE, installedFont, KNOWN_CODE_FONTS, type Appearance,
} from '~/shared/appearance'
import { CODE_THEMES, type CodeThemeId } from '~/shared/code-themes'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'

import { CodeThemePreview } from './CodeThemePreview'

const OTHER_FONT = '__other'
const FONT_SAMPLE = '0O 1lI {} => !== fn(x)'

function codeThemeOptions(): SelectOption<CodeThemeId>[] {
  return CODE_THEMES.map(entry => ({
    value: entry.id,
    label: entry.id === 'anclav-dark' ? t('anclav dark') : entry.label,
  }))
}

export function CodeAppearanceSection({ look, onChange }: {
  look: Appearance
  onChange: (patch: Partial<Appearance>) => void
}) {
  return (
    <SettingsSection title={t('Code')} icon={<CodeIcon />}>
      <SettingsRow
        title={t('Code theme')}
        icon={<PaletteIcon />}
        control={
          <OptionSelect<CodeThemeId>
            label={t('Code theme')}
            className="w-56"
            value={look.codeTheme}
            options={codeThemeOptions()}
            onChange={codeTheme => onChange({ codeTheme })}
          />
        }
      >
        <div className="pt-2 pb-2 ps-6">
          <CodeThemePreview theme={look.codeTheme} />
        </div>
      </SettingsRow>
      <CodeFontRow current={look.codeFont} onPick={codeFont => onChange({ codeFont })} />
      <SettingsRow
        title={t('Code size')}
        icon={<ALargeSmallIcon />}
        description={t('Files, diff and code blocks.')}
        control={
          <OptionSelect<string>
            label={t('Code size')}
            className="w-48"
            value={String(look.codeSize)}
            options={CODE_SIZES.map(n => ({
              value: String(n),
              label: n === DEFAULT_APPEARANCE.codeSize ? t('Default · {n} px', { n }) : t('{n} px', { n }),
            }))}
            onChange={v => onChange({ codeSize: Number(v) })}
          />
        }
      />
    </SettingsSection>
  )
}

/** Installed monospace fonts on this computer, each drawn in its own face,
 *  plus «Other…» with found/not-found feedback and a live glyph sample. */
function CodeFontRow({ current, onPick }: { current: string; onPick: (font: string) => void }) {
  const found = useMemo(() => KNOWN_CODE_FONTS.filter(name => installedFont(name)), [])
  const listed = !current || (found as readonly string[]).includes(current)
  const [other, setOther] = useState(!listed)
  const [typed, setTyped] = useState(listed ? '' : current)
  const [tracked, setTracked] = useState(current)

  if (tracked !== current) {
    setTracked(current)
    setOther(!listed)
    setTyped(listed ? '' : current)
  }

  const options: SelectOption<string>[] = [
    { value: '', label: t('Standard') },
    ...found.map(name => ({ value: name, label: name, font: `"${name}", monospace` })),
    { value: OTHER_FONT, label: t('Other…') },
  ]
  const typedFound = typed.trim() ? installedFont(typed) : null

  return (
    <SettingsRow
      title={t('Code font')}
      icon={<CodeIcon />}
      control={
        <OptionSelect<string>
          label={t('Code font')}
          className="w-56"
          value={other ? OTHER_FONT : current}
          options={options}
          onChange={v => {
            if (v === OTHER_FONT) { setOther(true); return }
            setOther(false)
            onPick(v)
          }}
        />
      }
    >
      <div className="flex flex-col gap-2 pt-2 pb-2 ps-6">
        {other ? (
          <div className="flex flex-wrap items-center gap-2">
            <Input
              value={typed}
              placeholder={t('Font name, as in Font Book')}
              aria-label={t('Font name')}
              className="w-64"
              onChange={e => setTyped(e.currentTarget.value)}
              onBlur={() => { if (typedFound) onPick(typed.trim()) }}
              onKeyDown={e => { if (e.key === 'Enter' && typedFound) onPick(typed.trim()) }}
            />
            {typedFound === null ? null : (
              <span className={cn('text-xs', typedFound ? 'text-success-foreground' : 'text-warning-foreground')}>
                {typedFound ? t('found on this computer') : t('not found on this computer; the standard font stays')}
              </span>
            )}
          </div>
        ) : null}
        <code
          className="w-fit rounded-md border border-border/60 bg-muted px-2.5 py-1 text-xs text-foreground"
          style={{ fontFamily: 'var(--font-mono)', fontSize: 'var(--code-font-size, var(--text-xs))' }}
        >
          {FONT_SAMPLE}
        </code>
      </div>
    </SettingsRow>
  )
}
