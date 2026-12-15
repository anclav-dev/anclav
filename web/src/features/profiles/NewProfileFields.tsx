/* Core form sections for «New profile» (`NewProfileDialog.tsx`):
   1. Optional Name (with live generated-name placeholder, no autoFocus) & Folder
   2. Location (This computer or Server, shown when remote servers exist) & Encrypt environment toggle
   3. Compact collapsible Real Hardware row (Auto by default, expandable RAM/CPU/Disk) */
import {
  ChevronDownIcon, ChevronRightIcon, FolderIcon, GaugeIcon, LaptopIcon, LockIcon, ServerIcon,
} from 'lucide-react'

import type { ProfileFolder, Resources, ServerView, Sizes } from '~/shared/api'
import { coreOptions, diskOptions, memoryOptions } from '~/shared/device-sizes'
import { folderIconColorClass } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'

import { hardwareRowSummary, hardwareSpecsLine, type Place } from './new-profile-model'

export function NameField({
  name,
  placeholder,
  onName,
  error,
  onSubmit,
}: {
  name: string
  placeholder: string
  onName: (next: string) => void
  error: string
  onSubmit: () => void
}) {
  return (
    <SettingsField
      label={t('Name')}
      hint={error ? <span className="text-destructive-foreground">{error}</span> : undefined}
    >
      <Input
        placeholder={placeholder}
        value={name}
        aria-label={t('Name')}
        aria-invalid={error ? true : undefined}
        onChange={e => onName(e.currentTarget.value)}
        onKeyDown={e => { if (e.key === 'Enter') onSubmit() }}
      />
    </SettingsField>
  )
}

export function FolderField({
  folders,
  folder,
  onFolder,
}: {
  folders: readonly ProfileFolder[]
  folder: string
  onFolder: (next: string) => void
}) {
  return (
    <SettingsField label={t('Folder')}>
      <OptionSelect
        label={t('Folder')}
        value={folder}
        onChange={onFolder}
        options={[
          { value: '', label: t('No folder') },
          ...folders.map(f => ({
            value: f.id,
            label: f.name,
            icon: <FolderIcon aria-hidden className={folderIconColorClass(f.color)} />,
          })),
        ]}
      />
    </SettingsField>
  )
}

export function LocationField({
  place,
  onPlace,
  servers,
  server,
  onServer,
}: {
  place: Place
  onPlace: (next: Place) => void
  servers: readonly ServerView[]
  server: string
  onServer: (next: string) => void
}) {
  const places: SelectOption<Place>[] = [
    { value: 'here', label: t('This computer'), icon: <LaptopIcon aria-hidden /> },
    {
      value: 'server',
      label: t('Server'),
      icon: <ServerIcon aria-hidden />,
      badge: <Badge size="sm" variant="secondary">{t('Beta')}</Badge>,
    },
  ]
  const showServerPicker = place === 'server' && servers.length > 0
  return (
    <SettingsField
      label={t('Location')}
      hint={showServerPicker ? t('Runs around the clock on this server.') : undefined}
    >
      <div className={showServerPicker ? 'grid grid-cols-1 gap-3 sm:grid-cols-2' : undefined}>
        <OptionSelect label={t('Location')} value={place} options={places} onChange={onPlace} />
        {showServerPicker ? (
          <OptionSelect
            label={t('Server')}
            value={server}
            onChange={onServer}
            options={servers.map(x => ({
              value: x.id,
              label: x.name,
              icon: <ServerIcon aria-hidden />,
              badge: !x.supportsMicroVm && x.supportsDirectHost
                ? <Badge size="sm" variant="secondary">{t('Direct VPS')}</Badge>
                : undefined,
            }))}
          />
        ) : null}
      </div>
    </SettingsField>
  )
}

export function EncryptDiskRow({
  place,
  encrypted,
  onEncrypt,
}: {
  place: Place
  encrypted: boolean
  onEncrypt: (next: boolean) => void
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <div className="flex min-w-0 items-start gap-2">
        <LockIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Encrypt environment')}</span>
          <span className="text-xs text-muted-foreground">
            {place === 'here'
              ? t("Encrypts only this environment's files; key kept in this computer's secret store.")
              : t("Encrypts this environment's files on the server; key kept in this computer's secret store.")}
          </span>
        </div>
      </div>
      <Switch
        aria-label={t('Encrypt environment')}
        checked={encrypted}
        onCheckedChange={v => onEncrypt(Boolean(v))}
      />
    </div>
  )
}

export function HardwareRow({
  resources,
  recommended,
  sizes,
  isAuto,
  expanded,
  onToggle,
  onChange,
  onResetAuto,
}: {
  resources: Resources | null
  recommended?: Resources | null
  sizes: Sizes | null
  isAuto: boolean
  expanded: boolean
  onToggle: () => void
  onChange: (next: Resources) => void
  onResetAuto: () => void
}) {
  return (
    <div className="flex flex-col py-2.5">
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-2">
          <GaugeIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          <div className="flex min-w-0 items-baseline gap-2">
            <span className="text-sm font-medium text-foreground">{t('Hardware')}</span>
            {resources ? (
              <span className="truncate text-xs text-muted-foreground tabular-nums">
                {hardwareRowSummary(resources, isAuto)}
              </span>
            ) : (
              <Skeleton className="h-3.5 w-32" />
            )}
          </div>
        </div>
        <Button
          size="xs"
          variant="ghost"
          disabled={!resources || !sizes}
          aria-expanded={expanded}
          onClick={onToggle}
        >
          {t('Customize')}
          {expanded ? <ChevronDownIcon aria-hidden /> : <ChevronRightIcon aria-hidden />}
        </Button>
      </div>

      {expanded && resources && sizes ? (
        <div className="mt-2.5 flex flex-col gap-2.5">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
            <SettingsField label={t('Memory')}>
              <OptionSelect
                label={t('Memory')}
                value={String(resources.memoryMib)}
                options={memoryOptions(sizes, resources.memoryMib)}
                onChange={v => onChange({ ...resources, memoryMib: Number(v) })}
              />
            </SettingsField>
            <SettingsField label={t('Cores')}>
              <OptionSelect
                label={t('Cores')}
                value={String(resources.cores)}
                options={coreOptions(sizes, resources.cores)}
                onChange={v => onChange({ ...resources, cores: Number(v) })}
              />
            </SettingsField>
            <SettingsField label={t('Disk')}>
              <OptionSelect
                label={t('Disk')}
                value={String(resources.diskMib)}
                options={diskOptions(sizes, resources.diskMib)}
                onChange={v => onChange({ ...resources, diskMib: Number(v) })}
              />
            </SettingsField>
          </div>
          {recommended || !isAuto ? (
            <div className="flex flex-wrap items-center justify-between gap-2">
              {recommended ? (
                <span className="text-xs text-muted-foreground tabular-nums">
                  {t('Recommended: {specs}', { specs: hardwareSpecsLine(recommended) })}
                </span>
              ) : <span />}
              {!isAuto ? (
                <InlineButton tone="muted" className="text-xs" onClick={onResetAuto}>
                  {t('Reset to auto')}
                </InlineButton>
              ) : null}
            </div>
          ) : null}
        </div>
      ) : null}
    </div>
  )
}
