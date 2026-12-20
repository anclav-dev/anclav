/* Settings → Terminal: how every terminal looks and behaves, kept by the core
   (`settings.json`) and applied at once to each open terminal, in the
   profile's page and in its own window. Lists, not free numbers: each value a
   terminal can take is one the list offers. */
import { useEffect, useMemo, useState, type ReactNode } from 'react'
import {
  ALargeSmallIcon, AppWindowIcon, BaselineIcon, BellIcon, BoldIcon, ChevronDownIcon, CopyIcon,
  MessageSquareWarningIcon, MousePointerClickIcon, OptionIcon, PaletteIcon, ScrollTextIcon, SlidersHorizontalIcon,
  SpaceIcon, SparklesIcon, TextCursorIcon, TextCursorInputIcon, TypeIcon, UnfoldVerticalIcon,
} from 'lucide-react'

import { DEFAULT_TERMINAL_SETTINGS, isMonospaced, TerminalPreview, THEME_IDS, THEME_LABELS, themeSwatch } from '~/features/terminal'
import { api, type TerminalSettings } from '~/shared/api'
import { num, t, tn } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { isMacPlatform } from '~/shared/lib/keybindings'
import { useLoad } from '~/shared/lib/use-load'
import { Button, InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { TerminalSettingsSkeleton } from '~/shared/ui/page-skeletons'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

/** The app's own font: the value `''` in the list. */
const OWN_FONT = ''

const range = (from: number, to: number, step = 1) =>
  Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step)

const numbers = (values: number[], label: (n: number) => string): SelectOption<string>[] =>
  values.map(n => ({ value: String(n), label: label(n) }))

const SIZES = numbers(range(9, 24), n => t('{n} pt', { n }))
const LINE_HEIGHTS = numbers(range(100, 180, 10), n => num(n / 100))
const SPACINGS = numbers(range(-1, 4), n => (n ? t('{n} px', { n: n > 0 ? `+${n}` : String(n) }) : t('Normal')))
const WEIGHT_NAMES: Record<number, string> = {
  100: t('Thin'), 200: t('Extra light'), 300: t('Light', undefined, 'weight'), 400: t('Regular'), 500: t('Medium'),
  600: t('Semibold'), 700: t('Bold'), 800: t('Extra bold'), 900: t('Black'),
}
const WEIGHTS = numbers(range(100, 900, 100), n => `${WEIGHT_NAMES[n]} · ${n}`)
const SCROLLBACKS = numbers([1000, 5000, 10000, 50000, 100000], n => tn(n, { one: '{n} line', other: '{n} lines' }))

const OPEN_IN: SelectOption<TerminalSettings['openIn']>[] = [
  { value: 'page', label: t('In the profile’s page') },
  { value: 'window', label: t('In a separate window') },
]
const CURSORS: SelectOption<TerminalSettings['cursorStyle']>[] = [
  { value: 'block', label: t('Block', undefined, 'cursor') },
  { value: 'bar', label: t('Bar') },
  { value: 'underline', label: t('Underline') },
]
const RIGHT_CLICK: SelectOption<TerminalSettings['rightClick']>[] = [
  { value: 'menu', label: t('Menu'), tip: t('Show a menu with copy, paste and more') },
  { value: 'paste', label: t('Paste'), tip: t('Paste the clipboard at once') },
  { value: 'copy-or-paste', label: t('Copy, or paste'), tip: t('Copy the selected text; with nothing selected, paste') },
]
const BELLS: SelectOption<TerminalSettings['bell']>[] = [
  { value: 'none', label: t('Off'), tip: t('Ignore a program\'s bell') },
  { value: 'visual', label: t('Flash'), tip: t('The terminal blinks when a program rings its bell') },
]

export function TerminalSettingsSection() {
  const { state, reload } = useLoad(() => Promise.all([api.terminalSettings(), api.terminalFonts()]), 'terminal-settings')
  const [changed, setChanged] = useState<TerminalSettings | null>(null)
  // Changed elsewhere (another window): shown here too.
  useEffect(() => api.onTerminalSettings(setChanged), [])
  if (state.status === 'error') {
    return (
      <div className="flex flex-col items-start gap-2 text-sm">
        <span className="text-foreground">{t("Couldn't load the settings")}</span>
        <span className="text-xs text-muted-foreground">{state.message}</span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    )
  }
  if (state.status !== 'ready') {
    return <TerminalSettingsSkeleton label={t('Loading the settings')} />
  }
  const [loaded, fonts] = state.value
  const value = changed ?? loaded
  const change = (next: Partial<TerminalSettings>) => {
    const wanted = { ...value, ...next }
    setChanged(wanted)
    api.setTerminalSettings(wanted).then(setChanged, (e: unknown) => { setChanged(value); showError(e) })
  }
  return <Rows value={value} fonts={fonts} change={change} reset={defaults => { change(defaults); showToast(t('Terminal settings — default')) }} />
}

function Rows({ value: s, fonts: listed, change, reset }: {
  value: TerminalSettings
  fonts: string[]
  change: (next: Partial<TerminalSettings>) => void
  reset: (defaults: Partial<TerminalSettings>) => void
}) {
  const [advancedOpen, setAdvancedOpen] = useState(false)
  // The system lists a family with any fixed-pitch face; only real ones are offered.
  const fonts = useMemo(() => listed.filter(isMonospaced), [listed])
  const fontOptions: SelectOption<string>[] = [
    { value: OWN_FONT, label: t('The app’s own') },
    ...fonts.map(f => ({ value: f, label: f, font: `"${f}"` })),
  ]
  // A font chosen once and since removed stays in the list, as chosen.
  if (s.fontFamily && !fonts.includes(s.fontFamily)) fontOptions.push({ value: s.fontFamily, label: s.fontFamily })
  const themes = THEME_IDS.map(id => ({ value: id, label: THEME_LABELS[id], icon: <Swatch colours={themeSwatch(id)} /> }))
  const list = <T extends string>(label: string, value: T, options: readonly SelectOption<T>[], set: (v: T) => void, wide = false) => (
    <OptionSelect<T> label={label} className={wide ? 'w-56' : 'w-40'} value={value} options={options} onChange={set} />
  )
  const number = (label: string, value: number, options: SelectOption<string>[], set: (n: number) => void) =>
    list(label, String(value), options, v => set(Number(v)))
  const toggle = (label: string, on: boolean, set: (on: boolean) => void) => (
    <Switch aria-label={label} checked={on} onCheckedChange={v => set(Boolean(v))} />
  )
  return (
    <div className="flex flex-col gap-4">
      <TerminalPreview settings={s} />
      <SettingsSection headerAction={
        <Button size="xs" variant="ghost" onClick={() => reset(DEFAULT_TERMINAL_SETTINGS)}>{t('Reset all')}</Button>
      }>
        <Row icon={<AppWindowIcon />} title={t('Open the terminal')}
          control={list(t('Open the terminal'), s.openIn, OPEN_IN, v => change({ openIn: v }), true)} />
        <Row icon={<PaletteIcon />} title={t('Colours')}
          control={list(t('Colours'), s.theme, themes, v => change({ theme: v }), true)} />
        <Row icon={<TypeIcon />} title={t('Font')} hint={t('Monospaced fonts installed on this computer.')}
          control={list(t('Font'), s.fontFamily ?? OWN_FONT, fontOptions, v => change({ fontFamily: v || null }), true)} />
        <Row icon={<ALargeSmallIcon />} title={t('Font size')}
          control={number(t('Font size'), s.fontSize, SIZES, n => change({ fontSize: n }))} />
        <Row icon={<CopyIcon />} title={t('Copy on select')} hint={t('Selected text goes to the clipboard at once.')}
          control={toggle(t('Copy on select'), s.copyOnSelect, on => change({ copyOnSelect: on }))} />
        {isMacPlatform() ? (
          <Row icon={<OptionIcon />} title={t('⌥ as Meta')} hint={t('For shortcuts like ⌥B and ⌥F in the shell; off, ⌥ types special characters.')}
            control={toggle(t('⌥ as Meta'), s.optionAsMeta, on => change({ optionAsMeta: on }))} />
        ) : null}
        <Row icon={<MousePointerClickIcon />} title={t('Right click')}
          hint={s.rightClick === 'copy-or-paste' ? t('Copies the selection; with nothing selected, pastes.') : undefined}
          control={list(t('Right click'), s.rightClick, RIGHT_CLICK, v => change({ rightClick: v }))} />
        <Row icon={<MessageSquareWarningIcon />} title={t('Ask before closing a running shell')}
          control={toggle(t('Ask before closing a running shell'), s.confirmClose, on => change({ confirmClose: on }))} />
        <Collapsible open={advancedOpen} onOpenChange={setAdvancedOpen} className="overflow-clip last:rounded-b-lg">
          <ListRowButton
            flush
            aria-expanded={advancedOpen}
            leading={<SlidersHorizontalIcon aria-hidden className="size-4 text-muted-foreground" />}
            label={t('Advanced')}
            description={t('Cursor, typography fine-tuning, scrollback, bell and greeting')}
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
              <Row icon={<TextCursorIcon />} title={t('Cursor')}
                control={list(t('Cursor'), s.cursorStyle, CURSORS, v => change({ cursorStyle: v }))} />
              <Row icon={<TextCursorInputIcon />} title={t('Blinking cursor')}
                control={toggle(t('Blinking cursor'), s.cursorBlink, on => change({ cursorBlink: on }))} />
              <Row icon={<UnfoldVerticalIcon />} title={t('Line height')}
                control={number(t('Line height'), s.lineHeight, LINE_HEIGHTS, n => change({ lineHeight: n }))} />
              <Row icon={<SpaceIcon />} title={t('Letter spacing')}
                control={number(t('Letter spacing'), s.letterSpacing, SPACINGS, n => change({ letterSpacing: n }))} />
              <Row icon={<BaselineIcon />} title={t('Font weight')} hint={t('A font without this weight shows its nearest.')}
                control={number(t('Font weight'), s.fontWeight, WEIGHTS, n => change({ fontWeight: n }))} />
              <Row icon={<BoldIcon />} title={t('Bold text weight')}
                control={number(t('Bold text weight'), s.boldWeight, WEIGHTS, n => change({ boldWeight: n }))} />
              <Row icon={<ScrollTextIcon />} title={t('Scrollback')} hint={t('Lines kept above the screen.')}
                control={number(t('Scrollback'), s.scrollback, SCROLLBACKS, n => change({ scrollback: n }))} />
              <Row icon={<BellIcon />} title={t('Bell')}
                control={list(t('Bell'), s.bell, BELLS, v => change({ bell: v }))} />
              <Row icon={<SparklesIcon />} title={t('Greeting when it opens')}
                hint={t('A new shell opens with a mark and a few facts of the profile; drawn here, never in the machine.')}
                control={toggle(t('Greeting when it opens'), s.greeting, on => change({ greeting: on }))} />
            </SettingsGroup>
          </CollapsiblePanel>
        </Collapsible>
      </SettingsSection>
    </div>
  )
}

function Row({ icon, title, hint, control }: { icon: ReactNode; title: string; hint?: string; control: ReactNode }) {
  return <SettingsRow icon={icon} title={title} description={hint} control={control} />
}

/** A theme's look in the list: its background with three of its colours. */
function Swatch({ colours }: { colours: string[] }) {
  return (
    <span aria-hidden className="flex shrink-0 overflow-hidden rounded-xs border border-border/60">
      {colours.map((c, i) => <span key={i} className="size-2" style={{ backgroundColor: c }} />)}
    </span>
  )
}
