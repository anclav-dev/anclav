/* Lightweight dialog for renaming a profile from the sidebar list or profile
   sidebar header (`api.renameProfile`). */
import { useState } from 'react'

import { api, errorMessage, type ProfileDetail, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import {
  Dialog,
  DialogClose,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

export function RenameProfileDialog({ open, profile, onOpenChange, onRenamed }: {
  open: boolean
  profile: Pick<ProfileSummary, 'id' | 'name'> | null
  onOpenChange: (open: boolean) => void
  onRenamed?: (detail: ProfileDetail) => void
}) {
  const [name, setName] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  const key = open && profile ? `${profile.id}:${profile.name}` : ''
  const [lastKey, setLastKey] = useState(key)
  if (key !== lastKey) {
    setLastKey(key)
    if (open && profile) {
      setName(profile.name)
      setError('')
    }
  }

  const submit = async () => {
    if (!profile || saving) return
    const trimmed = name.trim()
    if (!trimmed) return
    if (trimmed === profile.name) {
      onOpenChange(false)
      return
    }
    setSaving(true)
    setError('')
    try {
      const updated = await api.renameProfile(profile.id, trimmed)
      refreshProfiles()
      onRenamed?.(updated)
      onOpenChange(false)
    } catch (e: unknown) {
      setError(errorMessage(e))
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{t('Rename profile')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <SettingsField
            label={t('Name')}
            hint={error ? <span className="text-destructive-foreground">{error}</span> : undefined}
          >
            <Input
              autoFocus
              value={name}
              aria-invalid={error ? true : undefined}
              onChange={e => { setName(e.currentTarget.value); if (error) setError('') }}
              onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) void submit() }}
            />
          </SettingsField>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!name.trim() || saving} onClick={() => { void submit() }}>
            {saving ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
