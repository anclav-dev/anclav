/* Fingerprint tab for the profile's «Browser» section (`BrowserSection.tsx`):
   everyday device, place, and noise-mode controls stay up front, while expert
   knobs (WebGL, font groups, speech voices, manual geolocation coordinates,
   and per-channel noise toggles) live under a collapsible «Advanced
   fingerprint» disclosure. */
import { useState, type ReactNode } from 'react'
import {
  AudioLinesIcon, ChevronDownIcon, ClockIcon, CpuIcon, EyeOffIcon, FingerprintIcon, ImageIcon, LanguagesIcon,
  LayersIcon, LocateIcon, MapPinIcon, MicIcon, MonitorIcon, RadioTowerIcon, SlidersHorizontalIcon, SpeechIcon,
  SunMoonIcon, TypeIcon, WholeWordIcon,
} from 'lucide-react'

import type {
  BrowserChange, BrowserFindingRow, BrowserOs, BrowserSettingsView, FontSystem, NoisePreset, Setting,
} from '~/shared/api'
import { findingWords, fontGroupName, fontStatusWords } from '~/shared/browser-words'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { Dot } from '~/shared/ui/dot'
import { ListRowButton } from '~/shared/ui/list-row'
import { Menu, MenuCheckboxItem, MenuPopup, MenuTrigger } from '~/shared/ui/menu'
import { OptionSelect } from '~/shared/ui/option-select'
import { SearchSelect } from '~/shared/ui/search-select'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { SavedField } from './BrowserControls'

export type BrowserRowKey = BrowserChange['setting']

export type BrowserRowsCtx = {
  view: BrowserSettingsView
  save: (c: BrowserChange) => void
  refused: { row: BrowserRowKey; text: string } | null
}

const AUTO = 'auto'
const SYSTEM_NAMES: Record<BrowserOs, string> = { linux: 'Linux', windows: 'Windows', macos: 'macOS' }

const NOISE_DESC: Record<'canvas' | 'audio' | 'text', string> = {
  canvas: t('Slight noise in drawn images: their fingerprint is this profile’s own.'),
  audio: t('Slight noise in generated sound: its fingerprint is this profile’s own.'),
  text: t('Slight noise in measured text: its fingerprint is this profile’s own.'),
}

function autoLabel(what: string | number): string {
  return t('Auto · {value}', { value: what })
}

function custom<T>(s: Setting<T>): T | null {
  return s === 'auto' ? null : s.custom
}

function browserRowStatus(rows: BrowserRowsCtx, row: BrowserRowKey, findingRow?: BrowserFindingRow): ReactNode {
  if (rows.refused?.row === row) {
    return <span role="alert" className="text-destructive-foreground"><VisibleText text={rows.refused.text} /></span>
  }
  const found = rows.view.findings.filter(f => f.setting === findingRow)
  if (found.length === 0) return undefined
  return found.map(f => (
    <span key={f.code} className="flex items-center gap-1.5">
      <Dot tone={f.level === 'block' ? 'broken' : 'attention'} aria-hidden />
      <span className={f.level === 'block' ? 'text-destructive-foreground' : undefined}>{findingWords(f)}</span>
    </span>
  ))
}

export function BrowserFingerprintTab({ rows, zones, tags, takeFonts }: {
  rows: BrowserRowsCtx
  zones: string[] | null
  tags: string[] | null
  takeFonts?: (system: FontSystem) => void
}) {
  return (
    <div className="flex flex-col gap-8 pt-5">
      <DeviceCard rows={rows} takeFonts={takeFonts} />
      <PlaceCard rows={rows} zones={zones} tags={tags} />
      <FingerprintCard rows={rows} />
    </div>
  )
}

function DeviceCard({ rows, takeFonts }: { rows: BrowserRowsCtx; takeFonts?: (system: FontSystem) => void }) {
  const { settings: s, resolved: r, choices: c, fonts } = rows.view
  const cores = custom(s.cores)
  const media = custom(s.media)
  const mediaValue = !media ? AUTO : media.cams > 0 ? 'camera' : media.mics + media.speakers === 0 ? 'none' : 'sound'
  const os = custom(s.os)
  return (
    <SettingsSection title={t('Device')} icon={<MonitorIcon aria-hidden />}>
      <SettingsRow title={t('System')} icon={<MonitorIcon />} status={browserRowStatus(rows, 'os', 'system')}
        control={<OptionSelect label={t('System')} className="w-48" value={os ?? AUTO}
          options={[{ value: AUTO, label: autoLabel('Linux') },
            ...(['windows', 'macos'] as const).map(o => ({ value: o, label: SYSTEM_NAMES[o] }))]}
          onChange={v => rows.save({ setting: 'os', value: v === AUTO ? 'auto' : { custom: v as BrowserOs } })} />} />
      {fonts && takeFonts ? (
        <SettingsRow title={t('Fonts of {system}', { system: SYSTEM_NAMES[fonts.os] })} icon={<TypeIcon />}
          status={<span className="flex items-center gap-1.5">
            {!fonts.taken || fonts.missing.length > 0 ? <Dot tone="attention" aria-hidden /> : null}
            <span>{fontStatusWords(fonts)}</span>
          </span>}
          control={<Button size="sm" variant="outline" onClick={() => takeFonts(fonts.os)}>
            {fonts.os === 'macos' && desktopPlatform() === 'mac' ? t('Take from this computer') : t('Choose a folder…')}
          </Button>} />
      ) : null}
      <SettingsRow title={t('Screen')} icon={<MonitorIcon />} status={browserRowStatus(rows, 'screen')}
        description={t('Sites see this screen and a browser window of its own on it; you see that window.')}
        control={<OptionSelect label={t('Screen')} className="w-48" value={`${s.width}x${s.height}`}
          options={c.screens.map(([w, h]) => ({ value: `${w}x${h}`, label: `${w} × ${h}` }))}
          onChange={v => { const [w, h] = v.split('x').map(Number); rows.save({ setting: 'screen', value: [w, h] }) }} />} />
      <SettingsRow title={t('Theme')} icon={<SunMoonIcon />}
        control={<OptionSelect label={t('Theme')} className="w-48" value={s.theme}
          options={[{ value: 'dark', label: t('Dark') }, { value: 'light', label: t('Light') }]}
          onChange={v => rows.save({ setting: 'theme', value: v })} />} />
      <SettingsRow title={t('Cores')} icon={<LayersIcon />} status={browserRowStatus(rows, 'cores', 'cores')}
        description={t('What sites count; never more than the machine has.')}
        control={<OptionSelect label={t('Cores')} className="w-48" value={cores === null ? AUTO : String(cores)}
          options={[{ value: AUTO, label: autoLabel(c.machineCores) },
            ...Array.from({ length: c.machineCores }, (_, i) => ({ value: String(i + 1), label: String(i + 1) }))]}
          onChange={v => rows.save({ setting: 'cores', value: v === AUTO ? 'auto' : { custom: Number(v) } })} />} />
      <SettingsRow title={t('Microphones, cameras, speakers')} icon={<MicIcon />} status={browserRowStatus(rows, 'media')}
        description={t('The devices sites can list; none of them is real.')}
        control={<OptionSelect label={t('Microphones, cameras, speakers')} className="w-48" value={mediaValue}
          options={[
            { value: AUTO, label: t('Auto · a sound card') },
            { value: 'camera', label: t('With a camera') },
            { value: 'none', label: t('None') },
            ...(mediaValue === 'sound' ? [{ value: 'sound', label: `${r.mics} · ${r.cams} · ${r.speakers}` }] : []),
          ]}
          onChange={v => rows.save({ setting: 'media', value: v === AUTO ? 'auto' : {
            custom: v === 'camera' ? { mics: 1, cams: 1, speakers: 1 } : { mics: 0, cams: 0, speakers: 0 },
          } })} />} />
    </SettingsSection>
  )
}

function PlaceCard({ rows, zones, tags }: { rows: BrowserRowsCtx; zones: string[] | null; tags: string[] | null }) {
  const { settings: s, resolved: r } = rows.view
  const langAuto = autoLabel(r.languages.join(', '))
  const zoneAuto = autoLabel(r.timezone)
  const point = custom(s.geolocation)
  return (
    <SettingsSection title={t('Place')} icon={<MapPinIcon aria-hidden />}>
      <SettingsRow title={t('Language')} icon={<LanguagesIcon />} status={browserRowStatus(rows, 'languages', 'languages')}
        control={tags ? (
          <SearchSelect label={t('Language')} className="w-64" empty={t('No such language')}
            value={custom(s.languages)?.[0] ?? langAuto} options={[langAuto, ...tags]}
            onChange={v => rows.save({ setting: 'languages', value: v === langAuto ? 'auto' : { custom: [v, v.split('-')[0]] } })} />
        ) : null} />
      <SettingsRow title={t('Time zone')} icon={<ClockIcon />} status={browserRowStatus(rows, 'timezone')}
        control={zones ? (
          <SearchSelect label={t('Time zone')} className="w-64" empty={t('No such time zone')}
            value={custom(s.timezone) ?? zoneAuto} options={[zoneAuto, ...zones]}
            onChange={v => rows.save({ setting: 'timezone', value: v === zoneAuto ? 'auto' : { custom: v } })} />
        ) : null} />
      <SettingsRow title={t('Geolocation')} icon={<LocateIcon />} status={browserRowStatus(rows, 'geolocation', 'geolocation')}
        description={point
          ? t('Overridden manually ({lat}, {lon}) in Advanced fingerprint.', { lat: String(point.lat), lon: String(point.lon) })
          : t('Derives coordinates from the exit country automatically.')}
        control={!point ? (
          <Switch aria-label={t('Auto geolocation from exit')} checked={s.auto_geo}
            onCheckedChange={v => rows.save({ setting: 'autoGeo', value: v })} />
        ) : (
          <Button size="xs" variant="outline" onClick={() => rows.save({ setting: 'geolocation', value: 'auto' })}>
            {t('Reset to auto')}
          </Button>
        )} />
      <SettingsRow title="WebRTC" icon={<RadioTowerIcon />} status={browserRowStatus(rows, 'webRtc', 'webRtc')}
        description={t('Calls and live video in pages: the machine’s address stays hidden, all goes through the exit.')}
        control={<OptionSelect label="WebRTC" className="w-56" value={s.webrtc}
          options={[
            { value: 'auto', label: r.webrtcIp ? autoLabel(r.webrtcIp) : t('Auto · no address of the machine') },
            { value: 'off', label: t('Off') },
          ]}
          onChange={v => rows.save({ setting: 'webRtc', value: v })} />} />
    </SettingsSection>
  )
}

function FingerprintCard({ rows }: { rows: BrowserRowsCtx }) {
  const { settings: s } = rows.view
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const preset = s.noise.canvas && s.noise.audio && s.noise.text
    ? 'standard'
    : !s.noise.canvas && !s.noise.audio && !s.noise.text
      ? 'off'
      : 'custom'

  return (
    <SettingsSection title={t('Fingerprint')} icon={<FingerprintIcon aria-hidden />}>
      <SettingsRow title={t('Noise mode')} icon={<SlidersHorizontalIcon />}
        description={t('Standard adds per-profile noise; Off uses honest Linux output without injected noise.')}
        control={<OptionSelect label={t('Noise mode')} className="w-48" value={preset}
          options={[
            { value: 'standard', label: t('Standard noise') },
            { value: 'off', label: t('Off (native output)') },
            ...(preset === 'custom' ? [{ value: 'custom', label: t('Custom') }] : []),
          ]}
          onChange={v => {
            if (v === 'standard' || v === 'off') rows.save({ setting: 'noisePreset', value: v as NoisePreset })
          }} />} />
      <SettingsRow title={t('Do Not Track')} icon={<EyeOffIcon />}
        description={t('Asks sites not to track; few honour it, and it is one more trait.')}
        control={<Switch aria-label={t('Do Not Track')} checked={s.dnt} onCheckedChange={v => rows.save({ setting: 'dnt', value: v })} />} />
      <Collapsible open={advancedOpen} onOpenChange={setAdvancedOpen} className="overflow-clip last:rounded-b-lg">
        <ListRowButton
          flush
          aria-expanded={advancedOpen}
          leading={<SlidersHorizontalIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={t('Advanced fingerprint')}
          description={t('WebGL renderer, font groups, speech voices, manual coordinates, and per-channel noise')}
          trailing={(
            <ChevronDownIcon aria-hidden className={cn(
              'size-4 text-muted-foreground transition-transform duration-hover ease-out motion-reduce:transition-none',
              advancedOpen && 'rotate-180',
            )} />
          )}
          onClick={() => setAdvancedOpen(v => !v)}
        />
        <CollapsiblePanel>
          <AdvancedFingerprintRows rows={rows} />
        </CollapsiblePanel>
      </Collapsible>
    </SettingsSection>
  )
}

export type GeolocationParseResult =
  | { ok: true; value: Setting<{ lat: number; lon: number }> }
  | { ok: false }

/** Parses manual `lat, lon` input; empty text resets to `'auto'`, malformed or out-of-range coordinates fail cleanly. */
function parseGeolocationInput(raw: string): GeolocationParseResult {
  const trimmed = raw.trim()
  if (trimmed === '') return { ok: true, value: 'auto' }
  const parts = trimmed.split(',').map(part => part.trim())
  if (parts.length !== 2 || parts[0] === '' || parts[1] === '') return { ok: false }
  const lat = Number(parts[0])
  const lon = Number(parts[1])
  if (!Number.isFinite(lat) || !Number.isFinite(lon) || Math.abs(lat) > 90 || Math.abs(lon) > 180) {
    return { ok: false }
  }
  return { ok: true, value: { custom: { lat, lon } } }
}

function AdvancedFingerprintRows({ rows }: { rows: BrowserRowsCtx }) {
  const { settings: s, resolved: r, choices: c } = rows.view
  const os = custom(s.os)
  const groups = custom(s.fonts)
  const point = custom(s.geolocation)
  const geoValue = point ? `${point.lat}, ${point.lon}` : ''
  const [geoError, setGeoError] = useState<string | null>(null)
  const [prevGeoValue, setPrevGeoValue] = useState(geoValue)
  if (prevGeoValue !== geoValue) {
    setPrevGeoValue(geoValue)
    setGeoError(null)
  }
  const geoStatus = geoError
    ? <span role="alert" className="text-destructive-foreground"><VisibleText text={geoError} /></span>
    : browserRowStatus(rows, 'geolocation', 'geolocation')
  const noiseRow = (title: string, icon: ReactNode, setting: 'canvas' | 'audio' | 'text', on: boolean) => (
    <SettingsRow title={title} icon={icon} status={browserRowStatus(rows, setting, setting)} description={NOISE_DESC[setting]}
      control={<Switch aria-label={title} checked={on} onCheckedChange={v => rows.save({ setting, value: v })} />} />
  )
  return (
    <SettingsGroup variant="fold">
      <SettingsRow title={t('Graphics (WebGL)')} icon={<CpuIcon />} status={browserRowStatus(rows, 'webGl', 'webGl')}
        description={r.webgl === null ? t('Sites see software drawing, as on a server.') : undefined}
        control={c.webglPairs.length > 1 ? (
          <OptionSelect label={t('Graphics (WebGL)')} className="w-64"
            value={custom(s.webgl) ? `${custom(s.webgl)?.vendor}::${custom(s.webgl)?.renderer}` : AUTO}
            options={[
              { value: AUTO, label: autoLabel(r.webgl ?? t('Software, llvmpipe')) },
              ...c.webglPairs.map(p => ({ value: `${p.vendor}::${p.renderer}`, label: p.renderer })),
            ]}
            onChange={v => {
              if (v === AUTO) return rows.save({ setting: 'webGl', value: 'auto' })
              const pair = c.webglPairs.find(p => `${p.vendor}::${p.renderer}` === v)
              if (pair) rows.save({ setting: 'webGl', value: { custom: pair } })
            }} />
        ) : (
          <span className="max-w-64 truncate text-sm text-muted-foreground">{r.webgl ?? t('Software, llvmpipe')}</span>
        )} />
      <SettingsRow title={t('Fonts')} icon={<TypeIcon />} status={browserRowStatus(rows, 'fonts', 'fonts')}
        description={t('The set of fonts sites can see.')}
        control={<>
          <OptionSelect label={t('Fonts')} className="w-48" value={groups === null ? AUTO : 'custom'}
            options={[{ value: AUTO, label: autoLabel(r.fonts) }, { value: 'custom', label: t('Chosen groups · {n}', { n: r.fonts }) }]}
            onChange={v => rows.save({ setting: 'fonts', value: v === AUTO ? 'auto' : { custom: [] } })} />
          {groups !== null ? (
            <Menu>
              <MenuTrigger render={<Button size="sm" variant="outline" />}>{t('Groups')}</MenuTrigger>
              <MenuPopup align="end">
                {c.fontGroups.map(g => (
                  <MenuCheckboxItem key={g} checked={groups.includes(g)} closeOnClick={false}
                    onCheckedChange={on => rows.save({
                      setting: 'fonts', value: { custom: on ? [...groups, g] : groups.filter(x => x !== g) },
                    })}>
                    {fontGroupName(g)}
                  </MenuCheckboxItem>
                ))}
              </MenuPopup>
            </Menu>
          ) : null}
        </>} />
      <SettingsRow title={t('Speech voices')} icon={<SpeechIcon />} status={browserRowStatus(rows, 'voices', 'voices')}
        description={t('The voices sites can list for reading text aloud.')}
        control={<OptionSelect label={t('Speech voices')} className="w-48" value={custom(s.voices) ?? AUTO}
          options={os === null || os === 'linux'
            ? [{ value: AUTO, label: autoLabel(t('none')) }, { value: 'speech_dispatcher', label: 'speech-dispatcher' }]
            : [{ value: AUTO, label: autoLabel(t('the system’s, {n}', { n: r.voices })) }]}
          onChange={v => rows.save({ setting: 'voices', value: v === AUTO ? 'auto' : { custom: 'speech_dispatcher' } })} />} />
      <SettingsRow title={t('Latitude, longitude')} icon={<LocateIcon />} status={geoStatus}
        description={t('Enter lat, lon to override automatic exit coordinates.')}
        control={
          <SavedField label={t('Latitude, longitude')} className="w-56"
            placeholder={r.geoLat !== null && r.geoLon !== null
              ? autoLabel(`${r.geoLat.toFixed(2)}, ${r.geoLon.toFixed(2)}`)
              : s.auto_geo ? t('Auto · by exit') : t('Auto · refused')}
            value={geoValue}
            onSave={text => {
              const parsed = parseGeolocationInput(text)
              if (!parsed.ok) {
                setGeoError(t('A position is a latitude within ±90 and a longitude within ±180, such as 52.52, 13.40.'))
                return
              }
              setGeoError(null)
              rows.save({ setting: 'geolocation', value: parsed.value })
            }} />
        } />
      {noiseRow(t('Canvas'), <ImageIcon />, 'canvas', s.noise.canvas)}
      {noiseRow(t('Audio'), <AudioLinesIcon />, 'audio', s.noise.audio)}
      {noiseRow(t('Text metrics'), <WholeWordIcon />, 'text', s.noise.text)}
    </SettingsGroup>
  )
}
