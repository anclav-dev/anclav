/* Add / edit dialog for one encrypted Profile Vault entry (`VaultSection.tsx`). */
import { useEffect, useRef, useState } from 'react'
import { ShuffleIcon } from 'lucide-react'

import { api, errorMessage, type VaultEntryRevealed, type VaultEntrySummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

const PASSWORD_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*_-+='
const GENERATED_PASSWORD_LEN = 24

function generatePassword(): string {
  const bytes = new Uint32Array(GENERATED_PASSWORD_LEN)
  crypto.getRandomValues(bytes)
  return Array.from(bytes, b => PASSWORD_ALPHABET[b % PASSWORD_ALPHABET.length]).join('')
}

function VaultEntryFields({
  saving, error, label, onLabel, username, onUsername, url, onUrl,
  secret, onSecret, totpSecret, onTotpSecret, notes, onNotes,
}: {
  saving: boolean
  error: string
  label: string
  onLabel: (v: string) => void
  username: string
  onUsername: (v: string) => void
  url: string
  onUrl: (v: string) => void
  secret: string
  onSecret: (v: string) => void
  totpSecret: string
  onTotpSecret: (v: string) => void
  notes: string
  onNotes: (v: string) => void
}) {
  return (
    <>
      {error ? (
        <p className="text-xs text-destructive-foreground"><VisibleText text={error} /></p>
      ) : null}
      <SettingsField label={t('Label')}>
        <Input
          autoFocus
          disabled={saving}
          placeholder={t('Site or service name')}
          value={label}
          onChange={e => onLabel(e.currentTarget.value)}
        />
      </SettingsField>
      <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
        <SettingsField label={t('Username')}>
          <Input
            disabled={saving}
            placeholder={t('Email or login')}
            value={username}
            onChange={e => onUsername(e.currentTarget.value)}
          />
        </SettingsField>
        <SettingsField label={t('Website')}>
          <Input
            disabled={saving}
            placeholder="https://example.com"
            value={url}
            onChange={e => onUrl(e.currentTarget.value)}
          />
        </SettingsField>
      </div>
      <SettingsField label={t('Password or secret')}>
        <div className="flex items-center gap-2">
          <PasswordInput
            className="flex-1"
            disabled={saving}
            value={secret}
            showLabel={t('Show the secret')}
            hideLabel={t('Hide the secret')}
            onChange={e => onSecret(e.currentTarget.value)}
          />
          <Button size="sm" variant="outline" disabled={saving} onClick={() => onSecret(generatePassword())}>
            <ShuffleIcon aria-hidden />
            {t('Generate')}
          </Button>
        </div>
      </SettingsField>
      <SettingsField label={t('2FA secret (TOTP)')} hint={t('Base32 key or otpauth://totp/ URI')}>
        <PasswordInput
          disabled={saving}
          value={totpSecret}
          placeholder="JBSWY3DPEHPK3PXP"
          showLabel={t('Show the 2FA secret')}
          hideLabel={t('Hide the 2FA secret')}
          onChange={e => onTotpSecret(e.currentTarget.value)}
        />
      </SettingsField>
      <SettingsField label={t('Notes or recovery codes')}>
        <Textarea disabled={saving} rows={3} value={notes} onChange={e => onNotes(e.currentTarget.value)} />
      </SettingsField>
    </>
  )
}

export function VaultEntryDialog({ open, profileId, editing, onOpenChange, onSaved }: {
  open: boolean
  profileId: string
  editing: VaultEntryRevealed | null
  onOpenChange: (open: boolean) => void
  onSaved: (summary: VaultEntrySummary) => void
}) {
  const [label, setLabel] = useState('')
  const [username, setUsername] = useState('')
  const [url, setUrl] = useState('')
  const [secret, setSecret] = useState('')
  const [totpSecret, setTotpSecret] = useState('')
  const [notes, setNotes] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)
  const mountedRef = useRef(true)
  const sessionSeqRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false; sessionSeqRef.current += 1 }
  }, [])

  const editId = editing?.id ?? null
  useEffect(() => { sessionSeqRef.current += 1 }, [open, profileId, editId])

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setLabel(editing?.label ?? ''); setUsername(editing?.username ?? ''); setUrl(editing?.url ?? '')
      setSecret(editing?.secret ?? ''); setTotpSecret(editing?.totpSecret ?? ''); setNotes(editing?.notes ?? '')
      setError(''); setSaving(false)
    } else {
      setSecret(''); setTotpSecret(''); setNotes(''); setError('')
    }
  }

  const submit = async () => {
    if (saving) return
    if (!label.trim()) {
      setError(t('Give this vault entry a label.'))
      return
    }
    const targetProfileId = profileId
    const targetEditId = editing?.id ?? null
    const seq = sessionSeqRef.current
    const isCurrent = () => mountedRef.current && sessionSeqRef.current === seq
    setSaving(true)
    setError('')
    const input = {
      label: label.trim(),
      username: username.trim(),
      url: url.trim() || null,
      secret,
      totpSecret: totpSecret.trim() || null,
      notes: notes.trim() ? notes : null,
    }
    try {
      const saved = targetEditId
        ? await api.updateVaultEntry(targetProfileId, targetEditId, input)
        : await api.addVaultEntry(targetProfileId, input)
      if (!isCurrent()) return
      setSaving(false)
      onSaved(saved)
      onOpenChange(false)
    } catch (e: unknown) {
      if (isCurrent()) setError(errorMessage(e))
    } finally {
      if (isCurrent()) setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next && saving) return; onOpenChange(next) }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{editing ? t('Edit vault entry') : t('Add vault entry')}</DialogTitle>
        </DialogHeader>
        <DialogPanel className="gap-3.5">
          <VaultEntryFields
            saving={saving} error={error}
            label={label} onLabel={setLabel}
            username={username} onUsername={setUsername}
            url={url} onUrl={setUrl}
            secret={secret} onSecret={setSecret}
            totpSecret={totpSecret} onTotpSecret={setTotpSecret}
            notes={notes} onNotes={setNotes}
          />
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={saving} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={saving} onClick={() => { void submit() }}>
            {saving ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
