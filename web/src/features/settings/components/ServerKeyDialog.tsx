/* «Add the app's key»: a server does not accept the app's key yet. The person
   first compares the server's host key with what their hosting provider shows
   and confirms it is their server; only then the app logs in once, with what
   the person picks — the account's password (typed once, never kept) or one
   key pair of theirs in ~/.ssh (only it, never their agent) — and adds its key
   (ADR 0019). Nothing is tried that the person did not pick. While it works a
   progress line stands in the field's place; on success the dialog closes. */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, errorMessage, type OwnKeyView, type ServerKeyWay, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Hint } from '~/shared/ui/hint'
import { OptionSelect } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { Spinner } from '~/shared/ui/spinner'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { HostKeyCheck } from './ServerHostKey'
import { pinnedHostKey } from './server-key'

type Way = 'password' | 'key'
type Busy = 'confirm' | 'add' | null

function localSshDir(): string {
  return desktopPlatform() === 'windows' ? '%USERPROFILE%\\.ssh' : '~/.ssh'
}

export function ServerKeyDialog({ server, onOpenChange, onAdded, onChange }: {
  /** The server to add the key to; null: closed. */
  server: ServerView | null
  onOpenChange: (open: boolean) => void
  onAdded: (server: ServerView) => void
  /** The server as read again here (its pin, its confirmation). */
  onChange?: (server: ServerView) => void
}) {
  const keysOnly = server?.health.refusal === 'keysOnly'
  const [way, setWay] = useState<Way>(keysOnly ? 'key' : 'password')
  const [password, setPassword] = useState('')
  const [keyName, setKeyName] = useState('')
  // The freshest copy of the server: what came in, or what was read again here.
  const [view, setView] = useState(server)
  // The fingerprint confirmed in this dialog: «Confirmed» holds for it only.
  const [confirmedFp, setConfirmedFp] = useState<string | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState<Busy>(null)
  const [shown, setShown] = useState(server)
  if (server !== shown) {
    setShown(server)
    setView(server)
    if ((server?.id ?? null) !== (shown?.id ?? null)) {
      setWay(keysOnly ? 'key' : 'password')
      setPassword('')
      setConfirmedFp(null)
      setError('')
      setBusy(null)
    }
  }
  const keys = useOwnKeys(server !== null, setKeyName)
  const reread = useReread(server?.id ?? null, fresh => { setView(fresh); onChange?.(fresh) })

  const pin = view ? pinnedHostKey(view) : null
  const confirmed = pin !== null && (Boolean(view?.hostKeyConfirmed) || confirmedFp === pin.fingerprint)
  const confirm = () => {
    if (!view || !pin || busy) return
    setBusy('confirm')
    setError('')
    api.confirmServerHostKey(view.id, pin.fingerprint).then(
      fresh => { setBusy(null); setConfirmedFp(pin.fingerprint); setView(fresh); onChange?.(fresh) },
      (e: unknown) => { setBusy(null); setError(errorMessage(e)) },
    )
  }
  const ready = confirmed && (way === 'password' ? password !== '' : keyName !== '')
  const submit = () => {
    if (!view || !pin || !ready || busy) return
    const chosen: ServerKeyWay = way === 'password' ? { password } : { key: keyName }
    // The page keeps no copy of the password: a retry is typed again.
    setPassword('')
    setBusy('add')
    setError('')
    // The pin is read again first: one that changed since it was confirmed
    // brings the comparison back instead of sending anything.
    reread().catch(() => null).then(fresh => {
      const now = fresh ? pinnedHostKey(fresh) : pin
      if (now?.fingerprint !== pin.fingerprint) {
        setBusy(null)
        setConfirmedFp(null)
        setError(t('The server’s identity changed: compare it again.'))
        return
      }
      return api.addServerKey(view.id, chosen).then(added => {
        setBusy(null)
        onAdded(added)
      })
    }).catch((e: unknown) => {
      setBusy(null)
      setError(errorMessage(e))
      void reread()
    })
  }

  return (
    <Dialog open={server !== null} onOpenChange={next => { if (!busy) onOpenChange(next) }}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{t('Add the app’s key to the server')}</DialogTitle>
          <DialogDescription>
            {t('The server does not accept the app’s key yet. The app can log in once and add it.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div className="flex flex-col gap-4">
            <HostKeyCheck pin={pin} confirmed={confirmed} busy={busy === 'confirm'}
              disabled={busy !== null} onConfirm={confirm} />
            <div className="flex flex-col gap-1.5">
              <WayPicker way={way} keysOnly={keysOnly} confirmed={confirmed} disabled={busy !== null}
                onPick={picked => { setWay(picked); setError('') }} />
              <WayField server={view} way={way} busy={busy === 'add'} confirmed={confirmed} error={error}
                password={password} onPassword={setPassword} keys={keys} keyName={keyName} onKey={setKeyName}
                onSubmit={submit} />
            </div>
          </div>
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={busy !== null} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Hint wrap text={addHint(confirmed, ready, busy !== null, way)}>
            <Button disabled={busy !== null || !ready} onClick={submit}>{t('Add key')}</Button>
          </Hint>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

/** What «Add key» does, or what it still waits for; none while it works. */
function addHint(confirmed: boolean, ready: boolean, busy: boolean, way: Way): string {
  if (busy) return ''
  if (!confirmed) return t('Confirm that this is your server first')
  if (!ready) return way === 'password' ? t('Type the password first') : t('Pick a key pair first')
  return t('Log in once and leave the app’s key on the server')
}

/** Choice between password and one key pair in ~/.ssh. */
function WayPicker({ way, keysOnly, confirmed, disabled, onPick }: {
  way: Way
  keysOnly: boolean
  confirmed: boolean
  disabled: boolean
  onPick: (way: Way) => void
}) {
  return (
    <div className="flex items-center justify-between gap-2">
      <span className="text-xs font-medium text-foreground">{t('Log in once with')}</span>
      <Hint wrap text={confirmed ? '' : t('Confirm that this is your server first')}>
        <ToggleGroup aria-label={t('Log in once with')} disabled={!confirmed || disabled}
          value={[way]} onValueChange={next => {
            const picked = next[0]
            if (picked === 'password' || picked === 'key') onPick(picked)
          }}>
          {keysOnly ? null : (
            <Hint text={t('The account’s password, typed here once')}>
              <Toggle value="password">{t('Password')}</Toggle>
            </Hint>
          )}
          <Hint text={t('A key pair of yours in {sshDir} that the server already accepts', { sshDir: localSshDir() })}>
            <Toggle value="key">{t('My SSH key')}</Toggle>
          </Hint>
        </ToggleGroup>
      </Hint>
    </div>
  )
}

/** The key pairs in ~/.ssh while the dialog is open; picks the first. */
function useOwnKeys(open: boolean, pick: (update: (name: string) => string) => void): OwnKeyView[] | null {
  const [keys, setKeys] = useState<OwnKeyView[] | null>(null)
  useEffect(() => {
    if (!open) return
    let current = true
    api.ownKeyInfos().then(found => {
      if (!current) return
      setKeys(found)
      pick(name => name || (found.find(k => !k.passphrase)?.name ?? ''))
    }, () => { if (current) setKeys([]) })
    return () => { current = false }
  }, [open, pick])
  return keys
}

/** Reads the server again (its pinned host key and whether it is confirmed)
 *  when the dialog opens; the returned call does it again on demand. */
function useReread(id: string | null, onFresh: (server: ServerView) => void): () => Promise<ServerView | null> {
  const latest = useRef(onFresh)
  useEffect(() => { latest.current = onFresh })
  const reread = useCallback(async () => {
    if (id === null) return null
    const fresh = (await api.listServers()).find(s => s.id === id) ?? null
    if (fresh) latest.current(fresh)
    return fresh
  }, [id])
  useEffect(() => { reread().catch(() => {}) }, [reread])
  return reread
}

/** The password field or the key list; while the login runs, one progress
 *  line in their place; under it the error or what happens to the choice. */
function WayField({ server, way, busy, confirmed, error, password, onPassword, keys, keyName, onKey, onSubmit }: {
  server: ServerView | null
  way: Way
  busy: boolean
  confirmed: boolean
  error: string
  password: string
  onPassword: (value: string) => void
  keys: OwnKeyView[] | null
  keyName: string
  onKey: (name: string) => void
  onSubmit: () => void
}) {
  const fieldName = t('Password of {user} on {host}', { user: server?.user ?? '', host: server?.host ?? '' })
  return (
    <>
      {busy ? (
        <div role="status" className="flex h-8 items-center gap-2 text-sm text-foreground">
          <Spinner />
          <VisibleText text={t('Logging in to {host} and adding the key…', { host: server?.host ?? '' })} />
        </div>
      ) : way === 'password' ? (
        <PasswordInput autoComplete="off" value={password} disabled={!confirmed} aria-label={fieldName}
          placeholder={fieldName} aria-invalid={error ? true : undefined}
          showLabel={t('Show the password')} hideLabel={t('Hide the password')}
          onChange={e => onPassword(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Enter') onSubmit() }} />
      ) : (
        <OptionSelect label={t('Key pair in {sshDir}', { sshDir: localSshDir() })} value={keyName} disabled={!confirmed || !keys?.length}
          onChange={onKey}
          options={keys?.length
            ? keys.map(k => k.passphrase
              ? { value: k.name, label: k.name, detail: t('has a passphrase: not usable here'), hint: k.fingerprint, disabled: true }
              : { value: k.name, label: k.name, detail: k.comment || k.kind, hint: k.fingerprint })
            : [{ value: '', label: keys ? t('No key pairs in {sshDir}', { sshDir: localSshDir() }) : t('Loading…') }]} />
      )}
      <span className="min-h-4 text-xs text-muted-foreground">
        {error
          ? <span className="text-destructive-foreground"><VisibleText text={error} /></span>
          : way === 'password'
            ? t('Used for this one login only, never saved.')
            : t('Only this key is offered; your SSH agent is not used.')}
      </span>
    </>
  )
}
