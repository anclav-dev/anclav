/* Encrypted `.anclav` profile export dialog: lets the person pick whether to
   include saved credentials and the local disk image, set a passphrase, choose
   a destination via the system Save sheet, and reveal the exported package. */
import { useEffect, useId, useRef, useState } from 'react'
import { DownloadIcon } from 'lucide-react'

import { api, errorMessage, type BundleExportInfo, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'

import { Button, InlineButton } from '~/shared/ui/button'
import { AccountsCopyCheckbox } from '~/shared/ui/accounts-copy-checkbox'
import { Checkbox } from '~/shared/ui/checkbox'
import {
  Dialog,
  DialogClose,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { Panel } from '~/shared/ui/panel'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { sizeText } from '~/shared/format'

const MIN_PASSPHRASE_LEN = 8
const REVEAL_TOAST_MS = 8000

function useBundleExportInfo(open: boolean, profileId: string): {
  info: BundleExportInfo | null
  error: string | null
  retry: () => void
} {
  const [seq, setSeq] = useState(0)
  const [loaded, setLoaded] = useState<{
    key: string
    info: BundleExportInfo | null
    error: string | null
  } | null>(null)
  const key = `${seq}:${profileId}`
  useEffect(() => {
    if (!open) return
    let active = true
    api.profileBundleInfo(profileId).then(
      info => { if (active) setLoaded({ key, info, error: null }) },
      (e: unknown) => { if (active) setLoaded({ key, info: null, error: errorMessage(e) }) },
    )
    return () => { active = false }
  }, [open, profileId, key])
  const current = open && loaded?.key === key ? loaded : null
  return {
    info: current?.info ?? null,
    error: current?.error ?? null,
    retry: () => setSeq(n => n + 1),
  }
}

function useMountedRef() {
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])
  return mountedRef
}

function showExportSuccessToast(res: { fileName: string; outputBytes: number; revealToken: string }) {
  const platform = desktopPlatform()
  const label = platform === 'windows'
    ? t('Show in File Explorer')
    : platform === 'linux'
      ? t('Show in file manager')
      : t('Reveal in Finder')
  showToast(
    t('Exported «{name}» ({size})', { name: res.fileName, size: sizeText(res.outputBytes) }),
    'success',
    {
      label,
      onClick: () => { api.revealBundleFile(res.revealToken).catch(showError) },
      timeout: REVEAL_TOAST_MS,
    },
  )
}

export function ExportProfileDialog({ open, profile, onOpenChange }: {
  open: boolean
  profile: Pick<ProfileSummary, 'id' | 'name' | 'state' | 'location'> & { encrypted?: boolean }
  onOpenChange: (open: boolean) => void
}) {
  const mountedRef = useMountedRef()
  const { info, error: infoError, retry: retryInfo } = useBundleExportInfo(open, profile.id)
  const [includeSecrets, setIncludeSecrets] = useState(true)
  const [legacyFormat, setLegacyFormat] = useState(false)
  const [includeDisk, setIncludeDisk] = useState(false)
  const [passphrase, setPassphrase] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const resetFields = () => {
    setIncludeSecrets(true)
    setIncludeDisk(false)
    setLegacyFormat(false)
    setPassphrase('')
    setConfirm('')
    setError('')
    setBusy(false)
  }

  const resetKey = open ? profile.id : ''
  const [lastKey, setLastKey] = useState(resetKey)
  if (resetKey !== lastKey) {
    setLastKey(resetKey)
    resetFields()
  }

  const handleOpenChange = (next: boolean) => {
    if (!next && busy) return
    if (!next) resetFields()
    onOpenChange(next)
  }

  const stopped = profile.state === 'stopped' || profile.state === 'failed'
  const encrypted = info?.encrypted ?? Boolean(profile.encrypted)
  const diskAllowed = stopped && !encrypted && info !== null && info.isLocal && info.diskExists
    && info.diskLogicalBytes <= info.maxDiskBytes
  const effectiveIncludeDisk = includeDisk && diskAllowed
  const sparse = effectiveIncludeDisk && info.diskAllocatedBytes < info.diskLogicalBytes
  const tooShort = passphrase.length > 0 && Array.from(passphrase).length < MIN_PASSPHRASE_LEN
  const mismatch = confirm.length > 0 && passphrase !== confirm
  const canExport = !busy && Array.from(passphrase).length >= MIN_PASSPHRASE_LEN && passphrase === confirm

  const runExport = async () => {
    if (!canExport) return
    setError('')
    setBusy(true)
    try {
      const picked = await api.chooseExportBundlePath(profile.id)
      if (!mountedRef.current) return
      if (!picked) {
        setBusy(false)
        return
      }
      const res = await api.exportProfileBundle(
        profile.id,
        picked.token,
        passphrase,
        includeSecrets,
        effectiveIncludeDisk,
        sparse && legacyFormat,
      )
      if (!mountedRef.current) return
      resetFields()
      onOpenChange(false)
      showExportSuccessToast(res)
    } catch (e: unknown) {
      if (!mountedRef.current) return
      setError(errorMessage(e))
      setBusy(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={handleOpenChange}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Export profile')}</DialogTitle>
          <DialogDescription>
            <VisibleText text={profile.name} />
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-4">
            <ExportSummary />
            <ExportOptions
              info={info} infoError={infoError} stopped={stopped} encrypted={encrypted}
              isLocal={info?.isLocal ?? profile.location === 'local'} diskAllowed={diskAllowed} disabled={busy}
              includeSecrets={includeSecrets} includeDisk={effectiveIncludeDisk}
              onSecretsChange={setIncludeSecrets} onDiskChange={setIncludeDisk} onRetryInfo={retryInfo}
            />
            {sparse && (
              <DiskFormatChoice legacy={legacyFormat} disabled={busy} bytes={info.diskLogicalBytes} onChange={setLegacyFormat} />
            )}
            {effectiveIncludeDisk ? (
              <AccountsCopyCheckbox checked disabled note={t('The machine\'s disk holds every account, also those a copy does not take: those go at its first start.')} onChange={() => {}} />
            ) : null}
            <PassphraseFields
              passphrase={passphrase}
              confirm={confirm}
              tooShort={tooShort}
              mismatch={mismatch}
              error={error}
              disabled={busy}
              onPassphrase={v => { setPassphrase(v); if (error) setError('') }}
              onConfirm={v => { setConfirm(v); if (error) setError('') }}
              onSubmit={() => { void runExport() }}
            />
          </div>
        </DialogPanel>
        <ExportDialogFooter busy={busy} canExport={canExport} onExport={() => { void runExport() }} />
      </DialogPopup>
    </Dialog>
  )
}

function ExportDialogFooter({ busy, canExport, onExport }: {
  busy: boolean
  canExport: boolean
  onExport: () => void
}) {
  return (
    <DialogFooter>
      <DialogClose render={<Button variant="ghost" disabled={busy} />}>{t('Cancel')}</DialogClose>
      <Button disabled={!canExport} onClick={onExport}>
        {busy ? <Spinner /> : <DownloadIcon aria-hidden />}
        {busy ? t('Exporting…') : t('Choose location & export')}
      </Button>
    </DialogFooter>
  )
}

function ExportSummary() {
  return (
    <Panel>
      <p className="text-xs text-muted-foreground">
        {t('Exports an encrypted .anclav package with this profile’s settings, network exit, modules and device identity. Project paths on this computer are excluded.')}
      </p>
    </Panel>
  )
}

function DiskFormatChoice({ legacy, disabled, bytes, onChange }: {
  legacy: boolean
  disabled: boolean
  bytes: number
  onChange: (value: boolean) => void
}) {
  const id = useId()
  return (
    <div className="flex items-start gap-2.5">
      <Checkbox id={id} checked={legacy} disabled={disabled} onCheckedChange={v => onChange(v === true)} className="mt-0.5" />
      <div className="flex flex-col gap-0.5">
        <label className="cursor-pointer text-sm font-medium" htmlFor={id}>{t('Use v1 for older versions of anclav')}</label>
        <span className="text-2xs text-muted-foreground">
          {legacy ? t('Exporting in v1 can take longer and produce a larger file.') : t('Older versions of anclav cannot open v2 packages.')}
          {legacy && bytes > 64 * 1024 ** 3 ? <>{' '}{t('Older versions may still reject disks over 64 GiB.')}</> : null}
        </span>
      </div>
    </div>
  )
}

function ExportOptions({
  info, infoError, stopped, encrypted, isLocal, diskAllowed, disabled, includeSecrets, includeDisk,
  onSecretsChange, onDiskChange, onRetryInfo,
}: {
  info: BundleExportInfo | null
  infoError: string | null
  stopped: boolean
  encrypted: boolean
  isLocal: boolean
  diskAllowed: boolean
  disabled: boolean
  includeSecrets: boolean
  includeDisk: boolean
  onSecretsChange: (v: boolean) => void
  onDiskChange: (v: boolean) => void
  onRetryInfo: () => void
}) {
  const secretsId = useId()
  const diskId = useId()
  const diskDisabled = disabled || !diskAllowed
  const diskNote = !isLocal
    ? t('Only available for profiles on this computer.')
    : encrypted
      ? t('Machine disk export is not supported for encrypted profiles.')
      : !stopped
        ? t('Stop the machine first to include its disk safely.')
        : info === null
          ? null
          : !info.diskExists
            ? t('No disk image has been created for this profile yet.')
            : !diskAllowed
              ? t('Disk capacity exceeds {limit} GiB. You can export the profile without the disk.', { limit: info.maxDiskBytes / 1024 ** 3 })
              : t('{size} on disk (compressed inside the package).', { size: sizeText(info.diskAllocatedBytes) })

  return (
    <div className="flex flex-col gap-3">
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
      <div className="flex flex-col gap-1">
        <div className="flex items-start gap-2.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-64" aria-disabled={diskDisabled || undefined}>
          <Checkbox id={diskId} checked={includeDisk} disabled={diskDisabled} onCheckedChange={v => onDiskChange(v === true)} className="mt-0.5" />
          <label htmlFor={diskId} className="flex min-w-0 cursor-pointer flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Include machine disk and browser data')}</span>
            {!infoError ? (
              diskNote === null ? (
                <Skeleton className="h-3 w-48" />
              ) : (
                <span className="text-2xs text-muted-foreground">{diskNote}</span>
              )
            ) : null}
          </label>
        </div>
        {infoError ? (
          <span role="alert" className="flex flex-wrap items-center gap-x-2 ps-6.5 text-2xs text-destructive-foreground">
            <VisibleText text={infoError} />
            <InlineButton tone="muted" disabled={disabled} onClick={onRetryInfo}>{t('Retry')}</InlineButton>
          </span>
        ) : null}
      </div>
    </div>
  )
}

function PassphraseFields({ passphrase, confirm, tooShort, mismatch, error, disabled, onPassphrase, onConfirm, onSubmit }: {
  passphrase: string
  confirm: string
  tooShort: boolean
  mismatch: boolean
  error: string
  disabled: boolean
  onPassphrase: (v: string) => void
  onConfirm: (v: string) => void
  onSubmit: () => void
}) {
  const passHint = tooShort
    ? <span className="text-destructive-foreground">{t('Passphrase must be at least {min} characters.', { min: MIN_PASSPHRASE_LEN })}</span>
    : t('At least {min} characters. Needed to unlock this package on import.', { min: MIN_PASSPHRASE_LEN })
  const confirmHint = mismatch
    ? <span className="text-destructive-foreground">{t('Passphrases do not match.')}</span>
    : error
      ? <span className="text-destructive-foreground"><VisibleText text={error} /></span>
      : undefined

  return (
    <div className="flex flex-col gap-3">
      <SettingsField label={t('Passphrase')} hint={passHint}>
        <PasswordInput
          autoFocus
          autoComplete="new-password"
          disabled={disabled}
          value={passphrase}
          aria-invalid={tooShort || undefined}
          showLabel={t('Show the passphrase')}
          hideLabel={t('Hide the passphrase')}
          onChange={e => onPassphrase(e.currentTarget.value)}
        />
      </SettingsField>
      <SettingsField label={t('Confirm passphrase')} hint={confirmHint}>
        <PasswordInput
          autoComplete="new-password"
          disabled={disabled}
          value={confirm}
          aria-invalid={mismatch || Boolean(error) || undefined}
          showLabel={t('Show the passphrase')}
          hideLabel={t('Hide the passphrase')}
          onChange={e => onConfirm(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Enter') onSubmit() }}
        />
      </SettingsField>
    </div>
  )
}
