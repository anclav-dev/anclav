/* Compact inline «Add entry» form inside the browser toolbar Vault popover. */
import { useState, type FormEvent, type ReactNode } from 'react'
import { ShuffleIcon } from 'lucide-react'

import { api, errorMessage, type VaultEntrySummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { PasswordInput } from '~/shared/ui/password-input'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

const PASSWORD_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%&*_-+='
const GENERATED_PASSWORD_LEN = 24

function generatePassword(): string {
  const bytes = new Uint32Array(GENERATED_PASSWORD_LEN)
  crypto.getRandomValues(bytes)
  return Array.from(bytes, b => PASSWORD_ALPHABET[b % PASSWORD_ALPHABET.length]).join('')
}

function Field({ id, label, children }: { id: string; label: string; children: ReactNode }) {
  return (
    <div className="flex flex-col gap-1">
      <label className="text-2xs font-medium text-muted-foreground" htmlFor={id}>{label}</label>
      {children}
    </div>
  )
}

export function BrowserVaultAddForm({
  profileId,
  onCancel,
  onSaved,
}: {
  profileId: string
  onCancel: () => void
  onSaved: (entry: VaultEntrySummary) => void
}) {
  const [label, setLabel] = useState('')
  const [username, setUsername] = useState('')
  const [secret, setSecret] = useState('')
  const [totpSecret, setTotpSecret] = useState('')
  const [url, setUrl] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault()
    if (saving) return
    if (!label.trim()) {
      setError(t('Give this vault entry a label.'))
      return
    }
    setSaving(true)
    setError('')
    try {
      const saved = await api.addVaultEntry(profileId, {
        label: label.trim(),
        username: username.trim(),
        url: url.trim() || null,
        secret,
        totpSecret: totpSecret.trim() || null,
        notes: null,
      })
      onSaved(saved)
    } catch (err: unknown) {
      setError(errorMessage(err))
    } finally {
      setSaving(false)
    }
  }

  return (
    <form onSubmit={handleSubmit} className="flex flex-col gap-2.5 p-3">
      {error ? (
        <p role="alert" className="text-xs text-destructive-foreground">
          <VisibleText text={error} />
        </p>
      ) : null}
      <Field id="bvp-label" label={t('Label')}>
        <Input id="bvp-label" autoFocus disabled={saving} placeholder={t('Site or service name')}
          value={label} onChange={e => setLabel(e.currentTarget.value)} />
      </Field>
      <Field id="bvp-user" label={t('Username')}>
        <Input id="bvp-user" disabled={saving} placeholder={t('Email or login')}
          value={username} onChange={e => setUsername(e.currentTarget.value)} />
      </Field>
      <Field id="bvp-secret" label={t('Password or secret')}>
        <div className="flex items-center gap-1.5">
          <PasswordInput id="bvp-secret" className="flex-1" disabled={saving} value={secret}
            showLabel={t('Show the secret')} hideLabel={t('Hide the secret')}
            onChange={e => setSecret(e.currentTarget.value)} />
          <IconButton type="button" label={t('Generate')} disabled={saving}
            onClick={() => setSecret(generatePassword())}>
            <ShuffleIcon aria-hidden />
          </IconButton>
        </div>
      </Field>
      <Field id="bvp-totp" label={t('2FA secret (TOTP)')}>
        <PasswordInput id="bvp-totp" disabled={saving} placeholder="JBSWY3DPEHPK3PXP"
          value={totpSecret} showLabel={t('Show the 2FA secret')} hideLabel={t('Hide the 2FA secret')}
          onChange={e => setTotpSecret(e.currentTarget.value)} />
      </Field>
      <Field id="bvp-url" label={t('Website')}>
        <Input id="bvp-url" disabled={saving} placeholder="https://example.com"
          value={url} onChange={e => setUrl(e.currentTarget.value)} />
      </Field>
      <div className="flex items-center justify-end gap-1.5 pt-1">
        <Button type="button" size="xs" variant="ghost" disabled={saving} onClick={onCancel}>
          {t('Cancel')}
        </Button>
        <Button type="submit" size="xs" disabled={saving}>
          {saving ? <Spinner size="xs" /> : null}
          {t('Save')}
        </Button>
      </div>
    </form>
  )
}
