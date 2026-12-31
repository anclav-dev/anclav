/* Encrypted `.anclav` profile export dialog: defaults to full transfer when available,
   offers cross-OS user-data mode and settings-only mode, sets a passphrase, chooses a
   destination via the system Save sheet, and reveals the exported package. */
import { useEffect, useId, useRef, useState } from 'react'
import { DownloadIcon } from 'lucide-react'

import { api, errorMessage, type BundleDiskMode, type BundleExportInfo, type ProfileSummary } from '~/shared/api'
import { sizeText } from '~/shared/format'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'

import { AccountsCopyCheckbox } from '~/shared/ui/accounts-copy-checkbox'
import { Button } from '~/shared/ui/button'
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
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { ExportModeOptions } from './ExportModeChoice'

const MIN_PASSPHRASE_LEN = 8
const REVEAL_TOAST_MS = 8000

function useBundleExportInfo(open: boolean, profileId: string, profileState: ProfileSummary['state']): {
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
  const key = `${seq}:${profileId}:${profileState}`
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

function accountsCopyNote(mode: BundleDiskMode): string {
  return mode === 'user_data'
    ? t('User data holds every account’s folder, also those a copy does not take: those go at its first start.')
    : t('The machine\'s disk holds every account, also those a copy does not take: those go at its first start.')
}

function resolveDiskMode(
  chosen: BundleDiskMode | null,
  diskAllowed: boolean,
  userDataAllowed: boolean,
): BundleDiskMode {
  if (chosen === 'full_disk' && diskAllowed) return 'full_disk'
  if (chosen === 'user_data' && userDataAllowed) return 'user_data'
  if (chosen === 'none') return 'none'
  if (diskAllowed) return 'full_disk'
  if (userDataAllowed) return 'user_data'
  return 'none'
}

export function ExportProfileDialog({ open, profile, onOpenChange }: {
  open: boolean
  profile: Pick<ProfileSummary, 'id' | 'name' | 'state' | 'location'> & { encrypted?: boolean }
  onOpenChange: (open: boolean) => void
}) {
  const mountedRef = useMountedRef()
  const { info, error: infoError, retry: retryInfo } = useBundleExportInfo(open, profile.id, profile.state)
  const [includeSecrets, setIncludeSecrets] = useState(true)
  const [legacyFormat, setLegacyFormat] = useState(false)
  const [chosenMode, setChosenMode] = useState<BundleDiskMode | null>(null)
  const [passphrase, setPassphrase] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const resetFields = () => {
    setIncludeSecrets(true)
    setChosenMode(null)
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
  const userDataAllowed = info !== null && info.userDataAvailable
  const diskMode = resolveDiskMode(chosenMode, diskAllowed, userDataAllowed)
  const effectiveIncludeDisk = diskMode === 'full_disk'
  const sparse = effectiveIncludeDisk && info !== null && info.diskAllocatedBytes < info.diskLogicalBytes
  const tooShort = passphrase.length > 0 && Array.from(passphrase).length < MIN_PASSPHRASE_LEN
  const mismatch = confirm.length > 0 && passphrase !== confirm
  const canExport = !busy && (info !== null || infoError !== null)
    && Array.from(passphrase).length >= MIN_PASSPHRASE_LEN && passphrase === confirm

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
        profile.id, picked.token, passphrase, includeSecrets, effectiveIncludeDisk, sparse && legacyFormat, diskMode,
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
            <ExportModeOptions
              info={info} infoError={infoError} stopped={stopped} encrypted={encrypted}
              isLocal={info?.isLocal ?? profile.location === 'local'}
              diskAllowed={diskAllowed} userDataAllowed={userDataAllowed} disabled={busy}
              includeSecrets={includeSecrets} diskMode={diskMode}
              onSecretsChange={setIncludeSecrets} onDiskModeChange={setChosenMode} onRetryInfo={retryInfo}
            />
            {sparse && info ? (
              <DiskFormatChoice legacy={legacyFormat} disabled={busy} bytes={info.diskLogicalBytes} onChange={setLegacyFormat} />
            ) : null}
            {diskMode !== 'none' ? (
              <AccountsCopyCheckbox checked disabled note={accountsCopyNote(diskMode)} onChange={() => {}} />
            ) : null}
            <PassphraseFields
              passphrase={passphrase} confirm={confirm} tooShort={tooShort} mismatch={mismatch}
              error={error} disabled={busy}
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
