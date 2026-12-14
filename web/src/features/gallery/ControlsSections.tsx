import { PlusIcon, SettingsIcon, TrashIcon } from 'lucide-react'
import { useState } from 'react'

import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from '~/shared/ui/select'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'

import { Section, Specimen } from './Specimen'

const VARIANTS = [
  'default', 'secondary', 'outline', 'ghost', 'ghost-muted', 'ghost-destructive', 'floating', 'link', 'warning-outline',
  'destructive', 'destructive-outline',
] as const
const SIZES = ['micro', 'xs', 'compact', 'sm', 'default', 'lg'] as const

export function ButtonsSection() {
  return (
    <Section title="Button" hint="Hover, press and Tab through to see hover, pressed and focus">
      {VARIANTS.map(variant => (
        <Specimen key={variant} label={variant}>
          <Button variant={variant}>Action</Button>
          <Button variant={variant}>
            <PlusIcon aria-hidden />
            With icon
          </Button>
          <Button variant={variant} disabled>
            Disabled
          </Button>
          <Button variant={variant} disabled>
            <Spinner />
            Loading
          </Button>
        </Specimen>
      ))}
      <Specimen label="sizes">
        {SIZES.map(size => (
          <Button key={size} size={size} variant="outline">
            {size}
          </Button>
        ))}
      </Specimen>
      <Specimen label="icon sizes">
        <IconButton label="Settings (icon-micro)" size="icon-micro">
          <SettingsIcon aria-hidden />
        </IconButton>
        <IconButton label="Settings (icon-xs)">
          <SettingsIcon aria-hidden />
        </IconButton>
        <IconButton label="Settings (icon-sm)" size="icon-sm">
          <SettingsIcon aria-hidden />
        </IconButton>
        <IconButton label="Add (icon)" size="icon" variant="default">
          <PlusIcon aria-hidden />
        </IconButton>
        <IconButton label="Remove (disabled)" disabled>
          <TrashIcon aria-hidden />
        </IconButton>
      </Specimen>
      <Specimen label="inline">
        <InlineButton>Default</InlineButton>
        <InlineButton tone="muted">Muted</InlineButton>
        <InlineButton tone="quiet">Show all</InlineButton>
        <InlineButton tone="dotted">Details</InlineButton>
        <InlineButton tone="destructive">Remove</InlineButton>
        <InlineButton disabled>Disabled</InlineButton>
      </Specimen>
    </Section>
  )
}

export function FieldsSection() {
  return (
    <Section title="Input">
      <Specimen label="default">
        <Input placeholder="Profile name" className="w-56" />
        <Input defaultValue="work-laptop" className="w-56" />
      </Specimen>
      <Specimen label="sm / lg">
        <Input size="sm" placeholder="Filter" className="w-40" />
        <Input size="lg" placeholder="Large" className="w-56" />
      </Specimen>
      <Specimen label="mono">
        <Input font="mono" defaultValue="02:4f:a1:3c:9e:10" className="w-56" />
      </Specimen>
      <Specimen label="bare">
        <Input variant="bare" placeholder="Search" className="w-56" />
      </Specimen>
      <Specimen label="invalid">
        <Input aria-invalid defaultValue="bad name!" className="w-56" />
      </Specimen>
      <Specimen label="disabled">
        <Input disabled defaultValue="Read only" className="w-56" />
      </Specimen>
    </Section>
  )
}

const ZONES = [
  { value: 'Europe/Berlin', label: 'Europe/Berlin' },
  { value: 'America/New_York', label: 'America/New_York' },
  { value: 'Asia/Tokyo', label: 'Asia/Tokyo' },
]

export function SelectSection() {
  return (
    <Section title="Select">
      <Specimen label="default">
        <Select items={ZONES} defaultValue="Europe/Berlin">
          <SelectTrigger className="w-56">
            <SelectValue />
          </SelectTrigger>
          <SelectPopup>
            {ZONES.map(zone => (
              <SelectItem key={zone.value} value={zone.value}>
                {zone.label}
              </SelectItem>
            ))}
          </SelectPopup>
        </Select>
      </Specimen>
      <Specimen label="sm">
        <Select items={ZONES} defaultValue="Asia/Tokyo">
          <SelectTrigger size="sm" className="w-44">
            <SelectValue />
          </SelectTrigger>
          <SelectPopup>
            {ZONES.map(zone => (
              <SelectItem key={zone.value} value={zone.value}>
                {zone.label}
              </SelectItem>
            ))}
          </SelectPopup>
        </Select>
      </Specimen>
      <Specimen label="disabled">
        <Select items={ZONES} defaultValue="Europe/Berlin" disabled>
          <SelectTrigger className="w-56">
            <SelectValue />
          </SelectTrigger>
          <SelectPopup />
        </Select>
      </Specimen>
    </Section>
  )
}

export function SwitchSection() {
  const [on, setOn] = useState(true)
  return (
    <Section title="Switch">
      <Specimen label="default">
        <Switch checked={on} onCheckedChange={setOn} aria-label="Example" />
        <Switch defaultChecked={false} aria-label="Off" />
        <Switch disabled aria-label="Disabled" />
        <Switch disabled defaultChecked aria-label="Disabled on" />
      </Specimen>
      <Specimen label="sm">
        <Switch size="sm" defaultChecked aria-label="Small on" />
        <Switch size="sm" aria-label="Small off" />
      </Specimen>
    </Section>
  )
}
