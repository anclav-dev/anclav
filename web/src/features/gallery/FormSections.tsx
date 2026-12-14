/* The gallery's form controls carried over from veil: text area, checkbox,
   toggles, choice cards, tabs, the in-place rename, slider, search field and
   the settings layout with its rows. */
import { useState } from 'react'
import { BoldIcon, ItalicIcon, MonitorIcon, RouteIcon, UnderlineIcon } from 'lucide-react'

import { InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { ChoiceCard } from '~/shared/ui/choice-card'
import { SearchInput } from '~/shared/ui/input-group'
import { OptionSelect } from '~/shared/ui/option-select'
import { SearchSelect } from '~/shared/ui/search-select'
import { RenameField } from '~/shared/ui/rename-field'
import { SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Slider } from '~/shared/ui/slider'
import { Switch } from '~/shared/ui/switch'
import { Tabs, TabsCount, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { Textarea } from '~/shared/ui/textarea'
import { Toggle } from '~/shared/ui/toggle'
import { ToggleGroup, Toggle as GroupToggle } from '~/shared/ui/toggle-group'

import { Section, Specimen } from './Specimen'

export function TextareaSection() {
  return (
    <Section title="Textarea and search">
      <Specimen label="textarea">
        <Textarea placeholder="Notes for this profile" className="w-80" />
        <Textarea disabled defaultValue="Read only" className="w-56" />
      </Specimen>
      <Specimen label="search">
        <SearchInput placeholder="Search profiles" className="w-64" aria-label="Search profiles" />
      </Specimen>
    </Section>
  )
}

export function ChecksSection() {
  const [checked, setChecked] = useState(true)
  return (
    <Section title="Checkbox and toggles">
      <Specimen label="checkbox">
        <label className="flex items-center gap-2 text-sm">
          <Checkbox checked={checked} onCheckedChange={v => setChecked(Boolean(v))} /> Checked
        </label>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox /> Off
        </label>
        <label className="flex items-center gap-2 text-sm">
          <Checkbox disabled /> Disabled
        </label>
      </Specimen>
      <Specimen label="toggle">
        <Toggle aria-label="Bold" defaultPressed>
          <BoldIcon />
        </Toggle>
        <Toggle aria-label="Italic">
          <ItalicIcon />
        </Toggle>
      </Specimen>
      <Specimen label="segmented">
        <ToggleGroup defaultValue={['b']} aria-label="Style">
          <GroupToggle value="b" aria-label="Bold"><BoldIcon /></GroupToggle>
          <GroupToggle value="i" aria-label="Italic"><ItalicIcon /></GroupToggle>
          <GroupToggle value="u" aria-label="Underline"><UnderlineIcon /></GroupToggle>
        </ToggleGroup>
      </Specimen>
    </Section>
  )
}

export function ChoicesSection() {
  const [mode, setMode] = useState('proxy')
  const [tab, setTab] = useState('exit')
  const [chip, setChip] = useState('all')
  const [level, setLevel] = useState(40)
  const [name, setName] = useState('Client A')
  const [renaming, setRenaming] = useState(false)
  return (
    <Section title="Choices, tabs, rename, slider">
      <Specimen label="choice cards">
        <ChoiceCard chosen={mode === 'proxy'} title="Proxy" description="SOCKS5 or HTTP" onClick={() => setMode('proxy')} className="w-48" />
        <ChoiceCard chosen={mode === 'wg'} title="WireGuard" description="A .conf file" onClick={() => setMode('wg')} className="w-48" />
        <ChoiceCard size="compact" tone="destructive" chosen={mode === 'none'} title="No network" onClick={() => setMode('none')} />
      </Specimen>
      <Specimen label="tabs (underline)">
        <Tabs value={tab} onValueChange={setTab} className="w-full">
          <TabsList>
            <TabsTab value="exit">Exit</TabsTab>
            <TabsTab value="device">Device <TabsCount>9</TabsCount></TabsTab>
            <TabsTab value="log">Log</TabsTab>
          </TabsList>
          <TabsPanel value="exit" className="pt-2 text-xs text-muted-foreground">The exit view.</TabsPanel>
          <TabsPanel value="device" className="pt-2 text-xs text-muted-foreground">The device view.</TabsPanel>
          <TabsPanel value="log" className="pt-2 text-xs text-muted-foreground">The log view.</TabsPanel>
        </Tabs>
      </Specimen>
      <Specimen label="tabs (chip)">
        <Tabs value={chip} onValueChange={setChip} look="chip">
          <TabsList>
            <TabsTab value="all">All</TabsTab>
            <TabsTab value="allowed">Allowed</TabsTab>
            <TabsTab value="refused">Refused</TabsTab>
          </TabsList>
        </Tabs>
      </Specimen>
      <Specimen label="rename">
        {renaming ? (
          <RenameField initial={name} label="Profile name" blur="commit" className="w-56"
            onCommit={next => { setName(next); setRenaming(false) }} onCancel={() => setRenaming(false)} />
        ) : (
          <InlineButton tone="dotted" onClick={() => setRenaming(true)}>
            {name}
          </InlineButton>
        )}
      </Specimen>
      <Specimen label="slider">
        <Slider value={level} onChange={setLevel} label="Strictness" start="lenient" end="strict" className="w-64" />
      </Specimen>
    </Section>
  )
}

/** veil's settings layout: a section title with an icon, rows with their
 *  icons, a footer — the profile page and Settings are built from it. */
export function SettingsLayoutSection() {
  const [on, setOn] = useState(true)
  const [kind, setKind] = useState('none')
  const [zone, setZone] = useState('Europe/Berlin')
  return (
    <Section title="Settings layout">
      <SettingsSection title="Section" icon={<RouteIcon aria-hidden />} className="w-full">
        <SettingsRow title="A switch" icon={<MonitorIcon />} description="One sentence about what it does."
          control={<Switch aria-label="A switch" checked={on} onCheckedChange={v => setOn(Boolean(v))} />} />
        <SettingsRow title="A choice" icon={<RouteIcon />} details="The rest of the explanation, behind «More»."
          description="The short explanation."
          control={<OptionSelect label="A choice" className="w-48" value={kind} onChange={setKind}
            options={[{ value: 'none', label: 'No network' }, { value: 'socks5', label: 'SOCKS5 proxy' }]} />} />
        <SettingsRow title="A long list" icon={<RouteIcon />}
          control={<SearchSelect label="A long list" className="w-64" value={zone} onChange={setZone} empty="Nothing found"
            options={['Africa/Abidjan', 'America/New_York', 'Asia/Tokyo', 'Europe/Berlin', 'Europe/Moscow', 'UTC']} />} />
        <SettingsFooter>
          <span className="text-xs text-muted-foreground">A footer note.</span>
        </SettingsFooter>
      </SettingsSection>
    </Section>
  )
}
