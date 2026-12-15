/* «Unlock» for a secret store (ADR 0021), asked from anywhere (`askUnlock`).
   Bitwarden: its master password, sent once and never kept (the session lives
   in the core's memory for this run). 1Password: its own app asks the person,
   so there is nothing to type here. Then what failed runs again. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { storeName } from '~/shared/secret-store-words'
import type { UnlockAsk } from '~/shared/secret-unlock'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

export function UnlockStoreDialog({ ask, onDone }: {
  ask: UnlockAsk | null
  onDone: (finished: UnlockAsk) => void
}) {
  const [password, setPassword] = useState('')
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [shownAsk, setShownAsk] = useState(ask)
  const currentAskRef = useRef<UnlockAsk | null>(ask)
  const startedRef = useRef<UnlockAsk | null>(null)

  if (shownAsk !== ask) {
    setShownAsk(ask)
    setPassword('')
    setError('')
    setBusy(false)
  }

  useEffect(() => {
    currentAskRef.current = ask
  }, [ask])

  const unlock = useCallback((a: UnlockAsk, typed: string | null) => {
    setBusy(true)
    setError('')
    api.unlockSecretStore(a.kind, typed).then(() => {
      if (currentAskRef.current !== a) return
      setPassword('')
      showToast(t('{store} is unlocked', { store: storeName(a.kind) }), 'success')
      onDone(a)
      a.retry?.()
    }, (e: unknown) => {
      if (currentAskRef.current !== a) return
      if (a.kind === 'bitwarden') setError(errorMessage(e))
      else {
        showError(e)
        onDone(a)
      }
    }).finally(() => {
      if (currentAskRef.current === a) setBusy(false)
    })
  }, [onDone])

  // 1Password asks in its own app: nothing to type here.
  useEffect(() => {
    if (!ask || ask.kind === 'bitwarden' || startedRef.current === ask) return
    startedRef.current = ask
    unlock(ask, null)
  }, [ask, unlock])

  return (
    <Dialog open={ask?.kind === 'bitwarden'} onOpenChange={open => { if (!open && !busy && ask) onDone(ask) }}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{t('Unlock Bitwarden')}</DialogTitle>
          <DialogDescription>
            {t('The master password unlocks it for this run of anclav; it is not kept.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <SettingsField label={t('Master password')} hint={error ? <span className="text-destructive-foreground">{error}</span> : undefined}>
            <PasswordInput autoFocus value={password} aria-invalid={error ? true : undefined}
              showLabel={t('Show the password')} hideLabel={t('Hide the password')}
              onChange={e => setPassword(e.currentTarget.value)}
              onKeyDown={e => { if (e.key === 'Enter' && !busy && ask && password) unlock(ask, password) }} />
          </SettingsField>
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={busy} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={busy || !password} onClick={() => { if (ask) unlock(ask, password) }}>
            {busy ? <Spinner /> : null}
            {t('Unlock')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
