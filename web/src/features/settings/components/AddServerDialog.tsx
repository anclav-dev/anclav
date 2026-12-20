/* «Add server»: where it is, who the app logs in as, with which key (one from
   ~/.ssh, or a new one kept only in the Keychain), and how it is reached —
   chosen before the first connection, so a server behind Tor, a proxy, a
   WireGuard tunnel or another server never sees this computer's address, not
   even once. The server is
   checked right after with the app's key only; one that does not accept it
   yet gets it in `ServerKeyDialog`, with the way the person picks there (the
   account's password or one of their ssh keys), after they confirmed the
   server's host key. */
import { useEffect, useRef, useState } from 'react'

import {
  api, errorMessage, type DiscoveredSshHostView, type PickedWireGuardView, type RouteInput, type ServerView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { storeName } from '~/shared/secret-store-words'
import { AnimatedHeight } from '~/shared/ui/animated-height'
import { Button } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProxyRouteField, ViaRouteField, WireGuardRouteField } from './AddServerRouteFields'
import { ROUTE_KINDS, routeHint, type RouteKind } from './route-words'
import { EditServerFields } from './EditServerDialog'
import {
  editFormFromServer, editKeyOptions, isValidServerPort, toServerKeyUpdate, type EditServerForm,
} from './edit-server-form'
import { HealthLine } from './HealthLine'
import { asksForKey } from './server-key'
import { ServerKeyDialog } from './ServerKeyDialog'

/** The key choice that makes a new Keychain key. */
const NEW_KEY = '\u0000new'
const SSH_PORT = 22

type Form = {
  name: string
  host: string
  port: string
  user: string
  key: string
  route: RouteKind
  /** The proxy of the list. */
  proxyId: string
  /** The server to go through. */
  viaId: string
  wireguard: PickedWireGuardView | null
}

const EMPTY: Form = {
  name: '', host: '', port: String(SSH_PORT), user: '', key: NEW_KEY, route: 'system',
  proxyId: '', viaId: '', wireguard: null,
}

function initialForm(initial?: DiscoveredSshHostView | null): Form {
  if (!initial) return EMPTY
  return { ...EMPTY, name: initial.alias, host: initial.host, port: String(initial.port), user: initial.user ?? '' }
}

type BusyKind = 'add' | 'save' | 'setup' | 'check' | 'install' | 'pickWg'

function routeInputOf(form: Form): RouteInput | null {
  switch (form.route) {
    case 'system': case 'tor': return { kind: form.route }
    case 'wireguard': return form.wireguard ? { kind: 'wireguard', token: form.wireguard.token } : null
    case 'proxy': return form.proxyId ? { kind: 'saved', proxyId: form.proxyId } : null
    case 'server': return form.viaId ? { kind: 'server', serverId: form.viaId } : null
    case 'none': return null
  }
}

function useAddServerState(open: boolean, initial: DiscoveredSshHostView | null, onAdded: (s: ServerView) => void) {
  const [form, setForm] = useState<Form>(() => initialForm(initial))
  const [keys, setKeys] = useState<string[]>([])
  const [added, setAdded] = useState<ServerView | null>(null)
  const [editForm, setEditForm] = useState<EditServerForm | null>(null)
  const [busy, setBusy] = useState<BusyKind | null>(null)
  const [error, setError] = useState('')
  const [asking, setAsking] = useState<ServerView | null>(null)
  const sessionRef = useRef(0)

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    setBusy(null)
    if (open) {
      setForm(initialForm(initial)); setAdded(null); setEditForm(null); setError(''); setAsking(null)
    }
  }
  useEffect(() => {
    sessionRef.current += 1
    return () => { sessionRef.current += 1 }
  }, [open])
  useEffect(() => {
    if (!open) return
    let current = true
    api.ownKeys().then(k => {
      if (!current) return
      setKeys(k)
      const first = k[0]
      if (first) setForm(f => ({ ...f, key: first }))
    }, () => { /* a new key stays */ })
    return () => { current = false }
  }, [open])

  const start = <T,>(kind: BusyKind, work: () => Promise<T>, onOk: (value: T) => void) => {
    const session = sessionRef.current
    setBusy(kind)
    setError('')
    Promise.resolve()
      .then(work)
      .then(value => {
        if (sessionRef.current === session) onOk(value)
      }, (e: unknown) => {
        if (sessionRef.current === session) setError(errorMessage(e))
      })
      .finally(() => {
        if (sessionRef.current === session) setBusy(curr => (curr === kind ? null : curr))
      })
  }
  const run = (kind: 'add' | 'save' | 'setup' | 'check' | 'install', work: () => Promise<ServerView>, after?: (s: ServerView) => void) =>
    start(kind, work, s => { setAdded(s); onAdded(s); after?.(s) })
  const check = (id: string) =>
    run('check', () => api.checkServer(id), s => { if (asksForKey(s)) setAsking(s) })
  const keyAdded = (s: ServerView) => { setAsking(null); setAdded(s); onAdded(s) }
  const pickWireguard = () =>
    start('pickWg', () => api.pickServerWireguard(), picked => {
      if (picked) setForm(f => ({ ...f, wireguard: picked }))
    })
  const pasteWireguard = async (text: string) => {
    const session = sessionRef.current
    setError('')
    const picked = await api.parseWireguardText(text)
    if (sessionRef.current === session) setForm(f => ({ ...f, wireguard: picked }))
  }
  const add = () => {
    const routeInput = routeInputOf(form)
    if (!routeInput || !isValidServerPort(form.port) || busy !== null) return
    run('add', () => api.addServer({
      name: form.name.trim(), host: form.host.trim(), port: Number(form.port.trim()), user: form.user.trim(),
      ownKey: form.key !== NEW_KEY ? form.key : null,
      route: routeInput,
    }), s => check(s.id))
  }
  const beginEdit = () => {
    if (!added) return
    setError('')
    setEditForm(editFormFromServer(added))
  }
  const cancelEdit = () => {
    setError('')
    setEditForm(null)
  }
  const saveEdit = () => {
    if (!added || !editForm || !editForm.host.trim() || !editForm.user.trim() || !isValidServerPort(editForm.port) || busy !== null) return
    run('save', () => api.updateServer(added.id, {
      name: editForm.name.trim(),
      host: editForm.host.trim(),
      port: Number(editForm.port.trim()),
      user: editForm.user.trim(),
      key: toServerKeyUpdate(editForm.key),
    }), () => { setEditForm(null) })
  }

  return {
    form, setForm, keys, added, setAdded, editForm, setEditForm, busy, error, run, check, asking, setAsking, keyAdded,
    pickWireguard, pasteWireguard, add, beginEdit, cancelEdit, saveEdit,
  }
}

export function AddServerDialog({ open, initial = null, onOpenChange, onAdded }: {
  open: boolean
  initial?: DiscoveredSshHostView | null
  onOpenChange: (open: boolean) => void
  onAdded: (s: ServerView) => void
}) {
  const {
    form, setForm, keys, added, setAdded, editForm, setEditForm, busy, error, run, check, asking, setAsking, keyAdded,
    pickWireguard, pasteWireguard, add, beginEdit, cancelEdit, saveEdit,
  } = useAddServerState(open, initial, onAdded)
  const isWin = desktopPlatform() === 'windows'
  const keyOptions: SelectOption<string>[] = [
    ...keys.map(k => ({ value: k, label: isWin ? `%USERPROFILE%\\.ssh\\${k}` : `~/.ssh/${k}` })),
    { value: NEW_KEY, label: t('New key in {store}', { store: storeName('keychain') }) },
  ]
  const needsServerPart = Boolean(
    added && added.health.state === 'checked' && added.installable && !added.health.facts?.part,
  )
  const ready = Boolean(
    form.host.trim()
    && form.user.trim()
    && isValidServerPort(form.port)
    && routeInputOf(form) !== null,
  )
  const editReady = Boolean(editForm && editForm.host.trim() && editForm.user.trim() && isValidServerPort(editForm.port))

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-md dialog-h-md">
        <DialogHeader>
          <DialogTitle>{editForm ? t('Edit server') : t('Add server')}</DialogTitle>
          <DialogDescription>
            {editForm
              ? t('Changing host, port, user, or key resets the connection check.')
              : t('A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <AnimatedHeight>
            <div
              key={editForm ? 'edit' : added ? 'added' : 'create'}
              className="space-y-3 animate-section-in motion-reduce:animate-none"
            >
              {editForm ? (
                <EditServerFields value={editForm} onChange={setEditForm} keys={editKeyOptions(keys)} error={error} onSubmit={saveEdit} />
              ) : added ? (
                <AddedServerBody added={added} error={error} />
              ) : (
                <ServerFields value={form} onChange={setForm} keys={keyOptions} error={error}
                  disabled={busy !== null} pickingWg={busy === 'pickWg'}
                  onPickWireguard={pickWireguard} onPasteWireguard={pasteWireguard} />
              )}
            </div>
          </AnimatedHeight>
        </DialogPanel>
        <DialogFooter>
          {editForm ? (
            <>
              <Button variant="ghost" disabled={busy !== null} onClick={cancelEdit}>{t('Cancel')}</Button>
              <Button disabled={!editReady || busy !== null} onClick={saveEdit}>
                {busy === 'save' ? <Spinner /> : null}
                {t('Save')}
              </Button>
            </>
          ) : (
            <>
              <DialogClose render={<Button variant="ghost" />}>{added ? t('Close') : t('Cancel')}</DialogClose>
              {added ? (
                <>
                  <Button variant="outline" disabled={busy !== null} onClick={beginEdit}>{t('Edit')}</Button>
                  {added.isRoot ? (
                    <Button variant="outline" disabled={busy !== null} onClick={() => run('setup', () => api.setupServerUser(added.id))}>
                      {busy === 'setup' ? <Spinner /> : null}
                      {t('Create anclav user')}
                    </Button>
                  ) : null}
                  {needsServerPart ? (
                    <Button disabled={busy !== null} onClick={() => run('install', () => api.installServer(added.id))}>
                      {busy === 'install' ? <Spinner /> : null}
                      {t('Install server part')}
                    </Button>
                  ) : null}
                  <Button variant={needsServerPart ? 'outline' : 'default'} disabled={busy !== null}
                    onClick={() => check(added.id)}>
                    {busy === 'check' ? <Spinner /> : null}
                    {t('Check')}
                  </Button>
                </>
              ) : (
                <Button disabled={!ready || busy !== null} onClick={add}>
                  {busy === 'add' ? <Spinner /> : null}
                  {t('Add')}
                </Button>
              )}
            </>
          )}
        </DialogFooter>
        <ServerKeyDialog server={asking} onOpenChange={o => { if (!o) setAsking(null) }} onAdded={keyAdded}
          onChange={s => { setAdded(s); onAdded(s) }} />
      </DialogPopup>
    </Dialog>
  )
}

function AddedServerBody({ added, error }: { added: ServerView; error: string }) {
  const pubKeyPath = desktopPlatform() === 'windows'
    ? `%USERPROFILE%\\.ssh\\${added.ownKey ?? ''}.pub`
    : `~/.ssh/${added.ownKey ?? ''}.pub`
  return (
    <div className="flex flex-col gap-3 text-sm">
      {added.health.refusal === 'keysOnly' ? (
        <>
          <span>
            <VisibleText text={added.publicKey
              ? t('The server accepts keys only. Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:', { user: added.user })
              : t('The server accepts keys only. Add {path} to ~/.ssh/authorized_keys of {user} on the server, then check it.', { path: pubKeyPath, user: added.user })} />
          </span>
          {added.publicKey ? <CommandBlock command={added.publicKey} /> : null}
        </>
      ) : null}
      {added.isRoot ? (
        <p className="text-xs text-muted-foreground">
          {t('Machines can run as root, or you can create a dedicated non-root anclav user without sudo.')}
        </p>
      ) : null}
      {error ? <p className="text-xs text-destructive-foreground"><VisibleText text={error} /></p> : null}
      <HealthLine server={added} />
    </div>
  )
}

/** Where the server is, who logs in with which key, and the route. */
function ServerFields({ value, onChange, keys, error, disabled, pickingWg, onPickWireguard, onPasteWireguard }: {
  value: Form
  onChange: (next: Form) => void
  keys: SelectOption<string>[]
  error: string
  disabled: boolean
  pickingWg: boolean
  onPickWireguard: () => void
  onPasteWireguard: (text: string) => Promise<void>
}) {
  const set = (change: Partial<Form>) => onChange({ ...value, ...change })
  return (
    <>
    <SettingsField label={t('Name')}>
      <Input spellCheck={false} placeholder={t('Optional label')} value={value.name}
        onChange={e => set({ name: e.currentTarget.value })} />
    </SettingsField>
    <SettingsField label={t('Host')} hint={error ? <span className="text-destructive-foreground"><VisibleText text={error} /></span> : undefined}>
      <Input font="mono" autoFocus spellCheck={false} placeholder="box.example.net" value={value.host}
        aria-invalid={error ? true : undefined} onChange={e => set({ host: e.currentTarget.value })} />
    </SettingsField>
    <div className="grid grid-cols-2 gap-3">
      <SettingsField label={t('User')}>
        <Input font="mono" spellCheck={false} placeholder="deploy" value={value.user} onChange={e => set({ user: e.currentTarget.value })} />
      </SettingsField>
      <SettingsField label={t('Port')}>
        <Input font="mono" inputMode="numeric" value={value.port} onChange={e => set({ port: e.currentTarget.value })} />
      </SettingsField>
    </div>
    <SettingsField label={t('Key')}>
      <OptionSelect label={t('Key')} value={value.key} options={keys} onChange={key => set({ key })} />
    </SettingsField>
    <SettingsField label={t('Connection')} hint={routeHint(value.route)}>
      <OptionSelect label={t('Connection')} value={value.route} options={ROUTE_KINDS} onChange={route => set({ route })} />
    </SettingsField>
    {value.route === 'wireguard' || value.route === 'proxy' || value.route === 'server' ? (
      <div key={value.route} className="animate-section-in motion-reduce:animate-none">
        {value.route === 'wireguard' ? (
          <WireGuardRouteField wireguard={value.wireguard} disabled={disabled} picking={pickingWg}
            onPick={onPickWireguard} onPaste={onPasteWireguard} onClear={() => set({ wireguard: null })} />
        ) : value.route === 'proxy' ? (
          <ProxyRouteField proxyId={value.proxyId} disabled={disabled} onProxy={proxyId => set({ proxyId })} />
        ) : (
          <ViaRouteField viaId={value.viaId} disabled={disabled} onVia={viaId => set({ viaId })} />
        )}
      </div>
    ) : null}
    </>
  )
}
