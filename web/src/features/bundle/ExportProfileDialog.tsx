/* Encrypted `.anclav` profile export dialog: lets the person pick whether to
   include saved credentials and the local disk image, set a passphrase, choose
   a destination via the system Save sheet, and reveal the exported package. */
import { useEffect, useId, useRef, useState } from 'react'
import { DownloadIcon } from 'lucide-react'

import { api, errorMessage, type BundleExportInfo, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'

import { Button } from '~/shared/ui/button'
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

function useBundleExportInfo(open: boolean, profileId: string): BundleExportInfo | null {
  const [loaded, setLoaded] = useState<{ id: string; info: BundleExportInfo } | null>(null)
  useEffect(() => {
    if (!open) return
    let active = true
    api.profileBundleInfo(profileId).then(
      info => { if (active) setLoaded({ id: profileId, info }) },
      () => { if (active) setLoaded(null) },
    )
    return () => { active = false }
  }, [open, profileId])
  return open && loaded?.id === profileId ? loaded.info : null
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
  showToast(
    t('Exported «{name}» ({size})', { name: res.fileName, size: sizeText(res.outputBytes) }),
    'success',
    {
      label: t('Reveal in Finder'),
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
  const info = useBundleExportInfo(open, profile.id)
  const [includeSecrets, setIncludeSecrets] = useState(true)
  const [includeDisk, setIncludeDisk] = useState(false)
  const [passphrase, setPassphrase] = useState('')
  const [confirm, setConfirm] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const resetFields = () => {
    setIncludeSecrets(true)
    setIncludeDisk(false)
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
  const diskAllowed = stopped && !encrypted && (info?.isLocal ?? profile.location === 'local') && (info?.diskExists ?? false)
  const effectiveIncludeDisk = includeDisk && diskAllowed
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
              info={info}
              stopped={stopped}
              encrypted={encrypted}
              isLocal={info?.isLocal ?? profile.location === 'local'}
              diskAllowed={diskAllowed}
              includeSecrets={includeSecrets}
              includeDisk={effectiveIncludeDisk}
              onSecretsChange={setIncludeSecrets}
              onDiskChange={setIncludeDisk}
            />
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

function ExportOptions({ info, stopped, encrypted, isLocal, diskAllowed, includeSecrets, includeDisk, onSecretsChange, onDiskChange }: {
  info: BundleExportInfo | null
  stopped: boolean
  encrypted: boolean
  isLocal: boolean
  diskAllowed: boolean
  includeSecrets: boolean
  includeDisk: boolean
  onSecretsChange: (v: boolean) => void
  onDiskChange: (v: boolean) => void
}) {
  const secretsId = useId()
  const diskId = useId()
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
            : t('{size} on disk (compressed inside the package).', { size: sizeText(info.diskAllocatedBytes) })

  return (
    <div className="flex flex-col gap-3">
      <label htmlFor={secretsId} className="flex cursor-pointer items-start gap-2.5">
        <Checkbox id={secretsId} checked={includeSecrets} onCheckedChange={v => onSecretsChange(v === true)} className="mt-0.5" />
        <span className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Include saved credentials and proxy auth')}</span>
          <span className="text-2xs text-muted-foreground">
            {t('Proxy passwords, WireGuard keys, provider API keys, secret variables, and Profile Vault logins & 2FA codes.')}
          </span>
        </span>
      </label>
      <label htmlFor={diskId} className="flex cursor-pointer items-start gap-2.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-64" aria-disabled={!diskAllowed || undefined}>
        <Checkbox id={diskId} checked={includeDisk} disabled={!diskAllowed} onCheckedChange={v => onDiskChange(v === true)} className="mt-0.5" />
        <span className="flex min-w-0 flex-col gap-0.5">
          <span className="text-sm font-medium text-foreground">{t('Include machine disk and browser data')}</span>
          {diskNote === null ? <Skeleton className="h-3 w-48" /> : <span className="text-2xs text-muted-foreground">{diskNote}</span>}
        </span>
      </label>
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
