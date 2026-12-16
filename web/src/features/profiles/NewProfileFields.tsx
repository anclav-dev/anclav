/* Core form sections for «New profile» (`NewProfileDialog.tsx`):
   1. Optional Name (with live generated-name placeholder, no autoFocus) & Folder
   2. Location (This computer or Server, always visible with inline Add server when empty) & Encrypt environment toggle
   3. Compact collapsible Real Hardware row (Auto by default, expandable RAM/CPU/Disk) */
import {
  ChevronDownIcon, ChevronRightIcon, FolderIcon, GaugeIcon, LaptopIcon, LockIcon, PlusIcon, ServerIcon, TriangleAlertIcon,
} from 'lucide-react'

import type { ProfileFolder, Resources, ServerView, Sizes } from '~/shared/api'
import { coreOptions, diskOptions, memoryOptions } from '~/shared/device-sizes'
import { folderIconColorClass } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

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

const ADD_SERVER_OPTION = '\u0000add-server'

export function LocationField({
  place,
  onPlace,
}: {
  place: Place
  onPlace: (next: Place) => void
}) {
  const places: SelectOption<Place>[] = [
    { value: 'here', label: t('This computer'), icon: <LaptopIcon aria-hidden /> },
    { value: 'server', label: t('Server'), icon: <ServerIcon aria-hidden /> },
  ]
  return (
    <SettingsField label={t('Location')}>
      <OptionSelect label={t('Location')} value={place} options={places} onChange={onPlace} />
    </SettingsField>
  )
}

export function ServerPickerField({
  servers,
  serversLoaded = true,
  server,
  onServer,
  onAddServer,
}: {
  servers: readonly ServerView[]
  serversLoaded?: boolean
  server: string
  onServer: (next: string) => void
  onAddServer: () => void
}) {
  const showServerPicker = servers.length > 0
  const showLoading = !serversLoaded && servers.length === 0
  const options: SelectOption<string>[] = showServerPicker
    ? [
      ...servers.map(x => ({
        value: x.id,
        label: x.name,
        icon: <ServerIcon aria-hidden />,
        badge: !x.supportsMicroVm && x.supportsDirectHost
          ? <Badge size="sm" variant="secondary">{t('Direct VPS')}</Badge>
          : undefined,
      })),
      {
        value: ADD_SERVER_OPTION,
        label: t('Add server…'),
        icon: <PlusIcon aria-hidden />,
        separatorBefore: true,
      },
    ]
    : [
      {
        value: '',
        label: t('No ready servers yet'),
        disabled: true,
        icon: <ServerIcon aria-hidden />,
      },
      {
        value: ADD_SERVER_OPTION,
        label: t('Add server…'),
        icon: <PlusIcon aria-hidden />,
        separatorBefore: true,
      },
    ]

  return (
    <SettingsField
      label={t('Server')}
      hint={showServerPicker ? t('Runs around the clock on this server.') : undefined}
    >
      {showLoading ? (
        <Skeleton className="h-8 w-full sm:h-7" />
      ) : (
        <OptionSelect
          label={t('Server')}
          value={showServerPicker ? server : ''}
          options={options}
          onChange={next => {
            if (next === ADD_SERVER_OPTION) onAddServer()
            else if (next) onServer(next)
          }}
        />
      )}
    </SettingsField>
  )
}

export function DirectHostModeSection({
  selectedServer,
  canOptInDirect,
  isDirectHost,
  directLimitReached,
  directHostOptIn,
  onDirectHostOptIn,
}: {
  selectedServer: ServerView | undefined
  canOptInDirect: boolean
  isDirectHost: boolean
  directLimitReached: boolean
  directHostOptIn: boolean
  onDirectHostOptIn: (next: boolean) => void
}) {
  return (
    <>
      {canOptInDirect ? (
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Direct VPS mode (Advanced)')}</span>
            <span className="text-xs text-muted-foreground">
              {t('Run 1 profile directly on this server without a KVM microVM.')}
            </span>
          </div>
          <Switch
            aria-label={t('Direct VPS mode (Advanced)')}
            checked={directHostOptIn}
            onCheckedChange={v => onDirectHostOptIn(Boolean(v))}
          />
        </div>
      ) : null}
      {directLimitReached && selectedServer ? (
        <div role="alert" className="flex items-start gap-2 rounded-2xl stage-panel px-3.5 py-2.5 text-xs text-foreground">
          <TriangleAlertIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-warning" />
          <span>
            <VisibleText
              text={t('«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).', {
                name: selectedServer.name,
                existing: selectedServer.profiles[0] ?? '',
              })}
            />
          </span>
        </div>
      ) : isDirectHost ? (
        <div role="status" className="flex items-start gap-2 rounded-2xl stage-panel px-3.5 py-2.5 text-xs text-muted-foreground">
          <ServerIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <span>
            {t('Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.')}
          </span>
        </div>
      ) : null}
    </>
  )
}

export function EncryptDiskRow({
  place,
  encrypted,
  disabled = false,
  unavailableReason,
  onEncrypt,
}: {
  place: Place
  encrypted: boolean
  disabled?: boolean
  unavailableReason?: string
  onEncrypt: (next: boolean) => void
}) {
  return (
    <div className={cn('flex items-center justify-between gap-3', disabled && 'opacity-64')}>
      <div className="flex min-w-0 items-start gap-2">
        <LockIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
        <div className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Encrypt environment')}</span>
          <span className="text-xs text-muted-foreground">
            {unavailableReason ?? (place === 'here'
              ? t("Encrypts only this environment's files; key kept in this computer's secret store.")
              : t("Encrypts this environment's files on the server; key kept in this computer's secret store."))}
          </span>
        </div>
      </div>
      <Switch
        aria-label={t('Encrypt environment')}
        checked={disabled ? false : encrypted}
        disabled={disabled}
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
