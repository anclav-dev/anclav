/* The rows that choose a machine's cores, memory and disk, for a profile's
   Resources tab: the usual steps, every one the computer can give, or a size
   typed in MB or GB. All the memory and every
   core are allowed; past what the computer gives comfortably a warning icon marks the
   value and the row says what it costs. */
import type { ReactNode } from 'react'
import { HardDriveIcon, LayersIcon, MemoryStickIcon, TriangleAlertIcon } from 'lucide-react'

import type { Sizes } from './api-types'
import { coreOptions, diskAboveFree, diskOptions, isAllCores, memoryAboveComfort, memoryOptions } from './device-sizes'
import { t } from './i18n'
import { SettingsRow } from './ui/settings/settings-layout'
import { SizeSelect } from './ui/size-select'

type RowProps = {
  sizes: Sizes
  value: number
  /** Saves a size; rejects with the core's refusal. */
  onSave: (value: number) => Promise<unknown>
  description?: string
}

/** What a size costs this computer, under the row's name. */
function Cost({ children }: { children: ReactNode }) {
  return (
    <span className="flex items-center gap-1.5">
      <TriangleAlertIcon aria-hidden className="size-3.5 shrink-0 text-warning-foreground" />
      {children}
    </span>
  )
}

export function CoresRow({ sizes, value, onSave, description }: RowProps) {
  return (
    <SettingsRow title={t('Cores')} icon={<LayersIcon />} description={description}
      status={isAllCores(sizes, value) ? <Cost>{t('The machine may take the whole processor.')}</Cost> : undefined}
      control={<SizeSelect label={t('Cores')} value={value} options={coreOptions(sizes, value)} onSave={onSave}
        field={{ kind: 'count', unit: t('cores'), max: sizes.maxCores }} />} />
  )
}

export function MemoryRow({ sizes, value, onSave, description }: RowProps) {
  return (
    <SettingsRow title={t('Memory')} icon={<MemoryStickIcon />} description={description}
      status={memoryAboveComfort(sizes, value) ? <Cost>{t('More than this computer can give without slowing down.')}</Cost> : undefined}
      control={<SizeSelect label={t('Memory')} value={value} options={memoryOptions(sizes, value)} onSave={onSave}
        field={{ kind: 'size', min: sizes.minMemoryMib, max: sizes.maxMemoryMib }} />} />
  )
}

export function DiskRow({ sizes, value, onSave, description }: RowProps) {
  return (
    <SettingsRow title={t('Disk')} icon={<HardDriveIcon />} description={description}
      status={diskAboveFree(sizes, value) ? <Cost>{t('More than this computer has free on its disk: if the machine fills it, the space runs out.')}</Cost> : undefined}
      control={<SizeSelect label={t('Disk')} value={value} options={diskOptions(sizes, value)} onSave={onSave}
        field={{ kind: 'size', min: sizes.minDiskMib, max: sizes.maxDiskMib }} />} />
  )
}
