/* Three-mode transfer selector for `ExportProfileDialog`:
   1) Full profile (default when local disk is available) — same CPU architecture.
   2) User data only — cross-OS portable transfer (Mac <-> Windows <-> Linux).
   3) Settings only — lightweight configuration & credentials. */
import { useId } from 'react'

import type { BundleDiskMode, BundleExportInfo } from '~/shared/api'
import { sizeText } from '~/shared/format'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { ChoiceCard } from '~/shared/ui/choice-card'
import { Skeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

function fullDiskReason(
  info: BundleExportInfo | null,
  stopped: boolean,
  encrypted: boolean,
  isLocal: boolean,
  diskAllowed: boolean,
): string | null {
  if (!isLocal) return t('Only available for profiles on this computer.')
  if (encrypted) return t('Machine disk export is not supported for encrypted profiles.')
  if (!stopped) return t('Stop the machine first to include its disk safely.')
  if (info === null) return null
  if (!info.diskExists) return t('No disk image has been created for this profile yet.')
  if (!diskAllowed) {
    return t('Disk capacity exceeds {limit} GiB. You can export the profile without the disk.', {
      limit: info.maxDiskBytes / 1024 ** 3,
    })
  }
  return t('For transferring to a computer with the same architecture. Includes OS, apps, browser and files · {size} on disk.', {
    size: sizeText(info.diskAllocatedBytes),
  })
}

function userDataReason(
  info: BundleExportInfo | null,
  encrypted: boolean,
  isLocal: boolean,
  userDataAllowed: boolean,
): string | null {
  if (info === null) return null
  if (userDataAllowed) {
    return t('For transferring between different operating systems (macOS ↔ Windows ↔ Linux). Moves browser profile, cookies, files and accounts without the OS disk.')
  }
  if (info.browserRunning) {
    return t('Close the browser in this profile first so cookies and history are saved cleanly.')
  }
  if (!isLocal || encrypted) {
    return t('Start the machine first to export its user data.')
  }
  return t('No user data has been created for this profile yet.')
}

export function ExportModeOptions({
  info, infoError, stopped, encrypted, isLocal, diskAllowed, userDataAllowed, disabled,
  includeSecrets, diskMode, onSecretsChange, onDiskModeChange, onRetryInfo,
}: {
  info: BundleExportInfo | null
  infoError: string | null
  stopped: boolean
  encrypted: boolean
  isLocal: boolean
  diskAllowed: boolean
  userDataAllowed: boolean
  disabled: boolean
  includeSecrets: boolean
  diskMode: BundleDiskMode
  onSecretsChange: (v: boolean) => void
  onDiskModeChange: (v: BundleDiskMode) => void
  onRetryInfo: () => void
}) {
  const secretsId = useId()
  const fullNote = fullDiskReason(info, stopped, encrypted, isLocal, diskAllowed)
  const dataNote = userDataReason(info, encrypted, isLocal, userDataAllowed)

  return (
    <div className="flex flex-col gap-3">
      <div role="radiogroup" aria-label={t('What to include')} className="flex flex-col gap-2">
        <ChoiceCard
          role="radio"
          aria-checked={diskMode === 'full_disk'}
          chosen={diskMode === 'full_disk'}
          disabled={disabled || !diskAllowed}
          title={t('Full profile (with machine disk)')}
          description={!infoError ? (fullNote === null ? <Skeleton className="h-3 w-48" /> : fullNote) : undefined}
          onClick={() => onDiskModeChange('full_disk')}
        />
        <ChoiceCard
          role="radio"
          aria-checked={diskMode === 'user_data'}
          chosen={diskMode === 'user_data'}
          disabled={disabled || !userDataAllowed}
          title={(
            <span className="inline-flex flex-wrap items-center gap-1.5">
              <span>{t('User data only (for other OS)')}</span>
              <Badge variant="outline" size="sm">{t('Cross-OS')}</Badge>
            </span>
          )}
          description={!infoError ? (dataNote === null ? <Skeleton className="h-3 w-52" /> : dataNote) : undefined}
          onClick={() => onDiskModeChange('user_data')}
        />
        <ChoiceCard
          role="radio"
          aria-checked={diskMode === 'none'}
          chosen={diskMode === 'none'}
          disabled={disabled}
          title={t('Settings only')}
          description={t('Profile configuration, network exit, modules and keys. Creates a fresh machine on import.')}
          onClick={() => onDiskModeChange('none')}
        />
        {infoError ? (
          <span role="alert" className="flex flex-wrap items-center gap-x-2 text-2xs text-destructive-foreground">
            <VisibleText text={infoError} />
            <InlineButton tone="muted" disabled={disabled} onClick={onRetryInfo}>{t('Retry')}</InlineButton>
          </span>
        ) : null}
      </div>

      <label
        htmlFor={secretsId}
        className="flex cursor-pointer items-start gap-2.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-64"
        aria-disabled={disabled || undefined}
      >
        <Checkbox id={secretsId} checked={includeSecrets} disabled={disabled} onCheckedChange={v => onSecretsChange(v === true)} className="mt-0.5" />
        <span className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Include saved credentials and proxy auth')}</span>
          <span className="text-2xs text-muted-foreground">
            {t('Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.')}
          </span>
        </span>
      </label>
    </div>
  )
}
