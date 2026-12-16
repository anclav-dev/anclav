/* «Edit server»: updates a server's label, host, port, user, or SSH key
   (keep current key, pick an existing key in ~/.ssh, or generate a new key in
   the Keychain). Connection changes reset health to unchecked so the person
   can re-check right away. */
import { useEffect, useRef, useState } from 'react'

import { api, errorMessage, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  editFormFromServer, editKeyOptions, isValidServerPort, toServerKeyUpdate, type EditServerForm,
} from './edit-server-form'

export function EditServerFields({
  value,
  onChange,
  keys,
  error,
  lockConnection = false,
  onSubmit,
}: {
  value: EditServerForm
  onChange: (next: EditServerForm) => void
  keys: SelectOption<string>[]
  error: string
  lockConnection?: boolean
  onSubmit?: () => void
}) {
  const set = (change: Partial<EditServerForm>) => onChange({ ...value, ...change })
  const onKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === 'Enter' && onSubmit) onSubmit()
  }
  return (
    <>
      <SettingsField label={t('Name')}>
        <Input autoFocus={lockConnection} spellCheck={false} placeholder={t('Optional label')} value={value.name}
          onChange={e => set({ name: e.currentTarget.value })} onKeyDown={onKeyDown} />
      </SettingsField>
      <SettingsField label={t('Host')} hint={error ? <span className="text-destructive-foreground"><VisibleText text={error} /></span> : undefined}>
        <Input font="mono" autoFocus={!lockConnection} disabled={lockConnection} spellCheck={false} placeholder="box.example.net" value={value.host}
          aria-invalid={error ? true : undefined}
          onChange={e => set({ host: e.currentTarget.value })} onKeyDown={onKeyDown} />
      </SettingsField>
      <div className="grid grid-cols-2 gap-3">
        <SettingsField label={t('User')}>
          <Input font="mono" disabled={lockConnection} spellCheck={false} placeholder="deploy" value={value.user}
            onChange={e => set({ user: e.currentTarget.value })} onKeyDown={onKeyDown} />
        </SettingsField>
        <SettingsField label={t('Port')}>
          <Input font="mono" disabled={lockConnection} inputMode="numeric" value={value.port}
            onChange={e => set({ port: e.currentTarget.value })} onKeyDown={onKeyDown} />
        </SettingsField>
      </div>
      {lockConnection ? (
        <p className="text-xs text-muted-foreground">
          {t('Delete the profiles on this server before changing its address or login.')}
        </p>
      ) : null}
      <SettingsField label={t('Key')}>
        <OptionSelect label={t('Key')} value={value.key} options={keys} onChange={key => set({ key })} />
      </SettingsField>
    </>
  )
}

export function EditServerDialog({
  server,
  open,
  onOpenChange,
  onSaved,
}: {
  server: ServerView
  open: boolean
  onOpenChange: (open: boolean) => void
  onSaved: (s: ServerView) => void
}) {
  const [form, setForm] = useState<EditServerForm>(() => editFormFromServer(server))
  const [keys, setKeys] = useState<string[]>([])
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const sessionRef = useRef(0)

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    setBusy(false)
    if (open) {
      setForm(editFormFromServer(server))
      setError('')
    }
  }

  useEffect(() => {
    sessionRef.current += 1
    return () => { sessionRef.current += 1 }
  }, [open, server.id])

  useEffect(() => {
    if (!open) return
    let active = true
    api.ownKeys().then(
      found => { if (active) setKeys(found) },
      () => {},
    )
    return () => { active = false }
  }, [open])

  const hasProfiles = server.profiles.length > 0
  const ready = Boolean(form.host.trim() && form.user.trim() && isValidServerPort(form.port))

  const save = () => {
    if (!ready || busy) return
    const session = sessionRef.current
    setBusy(true)
    setError('')
    api.updateServer(server.id, {
      name: form.name.trim(),
      host: form.host.trim(),
      port: Number(form.port.trim()),
      user: form.user.trim(),
      key: toServerKeyUpdate(form.key),
    }).then(
      updated => {
        if (sessionRef.current !== session) return
        onSaved(updated)
        onOpenChange(false)
      },
      (e: unknown) => {
        if (sessionRef.current === session) setError(errorMessage(e))
      },
    ).finally(() => {
      if (sessionRef.current === session) setBusy(false)
    })
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Edit server')}</DialogTitle>
          <DialogDescription>
            {t('Changing host, port, user, or key resets the connection check.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <EditServerFields
            value={form}
            onChange={setForm}
            keys={editKeyOptions(keys)}
            error={error}
            lockConnection={hasProfiles}
            onSubmit={save}
          />
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!ready || busy} onClick={save}>
            {busy ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
