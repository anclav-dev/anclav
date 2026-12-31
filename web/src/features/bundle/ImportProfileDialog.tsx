/* Two-step encrypted `.anclav` profile import dialog:
   Step 1 picks a `.anclav` package and unlocks its manifest with a passphrase.
   Step 2 previews the decrypted contents, lets the person adjust the name, and
   imports the profile as a fresh local profile before navigating to it. */
import { useEffect, useId, useRef, useState } from 'react'
import { AlertTriangleIcon, FolderOpenIcon, LockOpenIcon, UploadIcon } from 'lucide-react'

import { api, errorMessage, type BundleManifest, type BundlePathChoice, type ExitKind } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { EXIT_KINDS, exitLabel } from '~/shared/profile-words'
import { refreshProfiles } from '~/shared/profiles-store'
import { sizeWords } from '~/shared/size-words'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { Checkbox } from '~/shared/ui/checkbox'
import { Button } from '~/shared/ui/button'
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
import { FactRow } from '~/shared/ui/fact-row'
import { Input } from '~/shared/ui/input'
import { Panel } from '~/shared/ui/panel'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { dayText, sizeText } from '~/shared/format'

function useMountedRef() {
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])
  return mountedRef
}

type ImportProfileDialogProps = {
  open: boolean
  onOpenChange: (open: boolean) => void
  onImported: (id: string) => void
}

export function ImportProfileDialog({ open, onOpenChange, onImported }: ImportProfileDialogProps) {
  const mountedRef = useMountedRef()
  const [picked, setPicked] = useState<BundlePathChoice | null>(null)
  const [passphrase, setPassphrase] = useState('')
  const [manifest, setManifest] = useState<BundleManifest | null>(null)
  const [diskConfirmed, setDiskConfirmed] = useState(false)
  const [name, setName] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  const reset = () => {
    setPicked(null)
    setPassphrase('')
    setManifest(null)
    setDiskConfirmed(false)
    setName('')
    setError('')
    setBusy(false)
  }

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    reset()
  }

  const handleOpenChange = (next: boolean) => {
    if (!next && busy) return
    if (!next) reset()
    onOpenChange(next)
  }

  const chooseFile = async () => {
    if (busy) return
    setError('')
    try {
      const choice = await api.chooseImportBundlePath()
      if (!mountedRef.current || !choice) return
      setPicked(choice)
      setPassphrase('')
      setManifest(null)
    } catch (e: unknown) {
      if (mountedRef.current) setError(errorMessage(e))
    }
  }

  const unlock = async () => {
    if (!picked || !passphrase || busy) return
    setError('')
    setBusy(true)
    try {
      const info = await api.inspectProfileBundle(picked.token, passphrase)
      if (!mountedRef.current) return
      setDiskConfirmed(false)
      setManifest(info)
      setName(info.profileName)
    } catch (e: unknown) {
      if (mountedRef.current) setError(errorMessage(e))
    } finally {
      if (mountedRef.current) setBusy(false)
    }
  }

  const archMismatch = Boolean(manifest?.includesDisk && manifest.diskArch && manifest.diskArch !== manifest.hostArch)
  const canImport = Boolean(name.trim()) && !archMismatch && (!manifest?.requiresDiskConfirmation || diskConfirmed)
  const runImport = async () => {
    if (!picked || !manifest || busy || !canImport) return
    setError('')
    setBusy(true)
    try {
      const trimmed = name.trim()
      const overrideName = trimmed === manifest.profileName.trim() ? null : trimmed || null
      const created = await api.importProfileBundle(
        picked.token, passphrase, overrideName, manifest.includesDisk ? manifest.diskLogicalBytes : 0,
      )
      if (!mountedRef.current) return
      refreshProfiles()
      reset()
      onOpenChange(false)
      showToast(t('Imported «{name}»', { name: created.name }), 'success')
      onImported(created.id)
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
          <DialogTitle>{t('Import profile')}</DialogTitle>
          <DialogDescription>
            {manifest ? t('Review the unlocked package before creating a new profile.') : t('Choose an encrypted .anclav package and enter its passphrase.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          {manifest ? (
            <PreviewStep manifest={manifest} name={name} error={error} disabled={busy}
              onName={v => { setName(v); if (error) setError('') }} onSubmit={() => { void runImport() }} />
          ) : (
            <UnlockStep picked={picked} passphrase={passphrase} error={error} disabled={busy}
              onChoose={() => { void chooseFile() }} onPassphrase={v => { setPassphrase(v); if (error) setError('') }}
              onSubmit={() => { void unlock() }} />
          )}
          {manifest?.requiresDiskConfirmation && !archMismatch && (
            <LargeDiskConfirmation checked={diskConfirmed} disabled={busy} onChange={setDiskConfirmed} />
          )}
        </DialogPanel>
        <ImportDialogFooter hasManifest={manifest !== null} busy={busy} canUnlock={Boolean(picked && passphrase)}
          canImport={canImport} onBack={() => { setManifest(null); setDiskConfirmed(false); setError('') }}
          onUnlock={() => { void unlock() }} onImport={() => { void runImport() }} />
      </DialogPopup>
    </Dialog>
  )
}

function LargeDiskConfirmation({ checked, disabled, onChange }: {
  checked: boolean
  disabled: boolean
  onChange: (value: boolean) => void
}) {
  const id = useId()
  return (
    <div className="mt-4 flex items-start gap-2 text-sm">
      <Checkbox id={id} checked={checked} disabled={disabled} onCheckedChange={v => onChange(v === true)} />
      <label htmlFor={id}>{t('I trust this package and want to unpack the large disk. This may take a long time.')}</label>
    </div>
  )
}

function ImportDialogFooter({ hasManifest, busy, canUnlock, canImport, onBack, onUnlock, onImport }: {
  hasManifest: boolean
  busy: boolean
  canUnlock: boolean
  canImport: boolean
  onBack: () => void
  onUnlock: () => void
  onImport: () => void
}) {
  return (
    <DialogFooter>
      {hasManifest ? (
        <>
          <Button variant="ghost" disabled={busy} onClick={onBack}>{t('Back')}</Button>
          <Button disabled={busy || !canImport} onClick={onImport}>
            {busy ? <Spinner /> : <UploadIcon aria-hidden />}
            {busy ? t('Importing…') : t('Import profile')}
          </Button>
        </>
      ) : (
        <>
          <DialogClose render={<Button variant="ghost" disabled={busy} />}>{t('Cancel')}</DialogClose>
          <Button disabled={busy || !canUnlock} onClick={onUnlock}>
            {busy ? <Spinner /> : <LockOpenIcon aria-hidden />}
            {busy ? t('Unlocking…') : t('Unlock package')}
          </Button>
        </>
      )}
    </DialogFooter>
  )
}

function UnlockStep({ picked, passphrase, error, disabled, onChoose, onPassphrase, onSubmit }: {
  picked: BundlePathChoice | null
  passphrase: string
  error: string
  disabled: boolean
  onChoose: () => void
  onPassphrase: (v: string) => void
  onSubmit: () => void
}) {
  return (
    <div className="flex flex-col gap-4">
      <div className="flex min-w-0 flex-col gap-1.5">
        <span className="text-xs font-medium text-foreground">{t('Package file')}</span>
        <div className="flex items-center gap-2">
          <div className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
            {picked ? <span className="text-foreground"><VisibleText text={picked.fileName} /></span> : t('No file selected')}
          </div>
          <Button variant="outline" size="sm" disabled={disabled} onClick={onChoose}>
            <FolderOpenIcon aria-hidden />
            {picked ? t('Change…') : t('Choose file…')}
          </Button>
        </div>
      </div>
      <SettingsField
        label={t('Passphrase')}
        hint={error ? <span className="text-destructive-foreground"><VisibleText text={error} /></span> : undefined}
      >
        <PasswordInput
          autoComplete="current-password"
          disabled={disabled}
          value={passphrase}
          aria-invalid={Boolean(error) || undefined}
          showLabel={t('Show the passphrase')}
          hideLabel={t('Hide the passphrase')}
          onChange={e => onPassphrase(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Enter') onSubmit() }}
        />
      </SettingsField>
    </div>
  )
}

function moduleLabel(id: string): string {
  switch (id) {
    case 'browser': return t('Browser')
    case 'persona': return t('Device')
    case 'vault': return t('Vault')
    default: return id
  }
}

function PreviewStep({ manifest, name, error, disabled, onName, onSubmit }: {
  manifest: BundleManifest
  name: string
  error: string
  disabled: boolean
  onName: (v: string) => void
  onSubmit: () => void
}) {
  const exitText = EXIT_KINDS.includes(manifest.exitKind as ExitKind)
    ? exitLabel(manifest.exitKind as ExitKind)
    : manifest.exitKind
  const modulesText = manifest.modules.length > 0
    ? manifest.modules.map(moduleLabel).join(', ')
    : t('None')
  const exportedAt = manifest.exportedAtUnix > 0
    ? dayText(manifest.exportedAtUnix * 1000, { year: true })
    : null
  const secretsText = manifest.includesSecrets
    ? tn(manifest.secretCount, { one: 'Included ({n} item)', other: 'Included ({n} items)' })
    : t('Not included')
  const diskText = manifest.includesDisk
    ? t('{capacity} capacity · {allocated} on the source disk', {
      capacity: sizeWords(manifest.diskLogicalBytes / 1024 ** 2),
      allocated: sizeText(manifest.diskAllocatedBytes),
    })
    : t('Not included')
  const userDataText = manifest.includesUserData
    ? t('Included ({size}) · restores on first start (works on any OS)', { size: sizeText(manifest.userDataBytes) })
    : null
  const archMismatch = Boolean(manifest.includesDisk && manifest.diskArch && manifest.diskArch !== manifest.hostArch)

  return (
    <div className="flex flex-col gap-4">
      {archMismatch && manifest.diskArch ? (
        <Alert variant="warning" surface="glass" controlAlignment="first-line">
          <AlertTriangleIcon aria-hidden />
          <AlertDescription>
            {t('This full disk was exported on {source} and cannot boot on {target}. Re-export in User data only mode for cross-OS transfer.', {
              source: manifest.diskArch,
              target: manifest.hostArch,
            })}
          </AlertDescription>
        </Alert>
      ) : null}
      <Panel className="flex flex-col gap-2">
        <FactRow label={t('Original name')}><VisibleText text={manifest.profileName} /></FactRow>
        {exportedAt ? <FactRow label={t('Exported')}>{exportedAt}</FactRow> : null}
        <FactRow label={t('Resources')}>
          {t('{cores} cores · {memory} · {disk} disk', {
            cores: manifest.resources.cores,
            memory: sizeWords(manifest.resources.memoryMib),
            disk: sizeWords(manifest.resources.diskMib),
          })}
        </FactRow>
        <FactRow label={t('Network exit')}>
          {manifest.exitEndpoint ? (
            <span className="inline-flex items-center gap-1.5">
              <VisibleText text={exitText} />
              <span className="font-mono text-muted-foreground"><VisibleText text={manifest.exitEndpoint} /></span>
            </span>
          ) : <VisibleText text={exitText} />}
        </FactRow>
        {manifest.exitKind === 'ssh' ? (
          <p className="text-xs text-muted-foreground">
            {t('The SSH exit’s server stays with the computer it came from: if it is one of your servers here, pick it again in the profile’s Network after the import.')}
          </p>
        ) : null}
        <FactRow label={t('Modules')}><VisibleText text={modulesText} /></FactRow>
        <FactRow label={t('Saved credentials')}>{secretsText}</FactRow>
        {userDataText ? (
          <FactRow label={t('User data')}>{userDataText}</FactRow>
        ) : (
          <FactRow label={t('Machine disk')}>{diskText}</FactRow>
        )}
      </Panel>
      <SettingsField
        label={t('Profile name')}
        hint={error ? <span className="text-destructive-foreground"><VisibleText text={error} /></span> : t('Always creates a new profile without overwriting existing ones.')}
      >
        <Input
          autoFocus
          disabled={disabled}
          value={name}
          aria-invalid={Boolean(error) || undefined}
          onChange={e => onName(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Enter') onSubmit() }}
        />
      </SettingsField>
    </div>
  )
}
