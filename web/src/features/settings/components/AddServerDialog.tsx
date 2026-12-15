/* «Add server»: where it is, who the app logs in as, with which key (one from
   ~/.ssh, or a new one kept only in the Keychain), and how it is reached —
   chosen before the first connection, so a server behind a proxy or WireGuard
   tunnel never sees this computer's address, not even once. A new key's public
   half is shown next, to be put in the server's authorized_keys; then «Check». */
import { useEffect, useRef, useState } from 'react'

import {
  api, errorMessage, type DiscoveredSshHostView, type PickedWireGuardView, type RouteInput, type ServerView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { proxyFormOf, type ProxyForm } from '~/shared/proxy-form'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { ROUTE_KINDS, routeHint, type RouteKind } from './route-words'
import { HealthLine } from './HealthLine'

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
  proxy: ProxyForm
  wireguard: PickedWireGuardView | null
}

const EMPTY: Form = {
  name: '', host: '', port: String(SSH_PORT), user: '', key: NEW_KEY, route: 'system',
  proxy: proxyFormOf({ kind: 'system', hasPassword: false }),
  wireguard: null,
}

function initialForm(initial?: DiscoveredSshHostView | null): Form {
  if (!initial) return EMPTY
  return { ...EMPTY, name: initial.alias, host: initial.host, port: String(initial.port), user: initial.user ?? '' }
}

type BusyKind = 'add' | 'setup' | 'check' | 'install' | 'pickWg'

function routeInputOf(form: Form): RouteInput | null {
  if (form.route === 'system') return { kind: 'system' }
  if (form.route === 'wireguard') {
    return form.wireguard ? { kind: 'wireguard', token: form.wireguard.token } : null
  }
  return { kind: form.route, ...form.proxy }
}

function useAddServerState(open: boolean, initial: DiscoveredSshHostView | null, onAdded: (s: ServerView) => void) {
  const [form, setForm] = useState<Form>(() => initialForm(initial))
  const [keys, setKeys] = useState<string[]>([])
  const [added, setAdded] = useState<ServerView | null>(null)
  const [busy, setBusy] = useState<BusyKind | null>(null)
  const [error, setError] = useState('')
  const sessionRef = useRef(0)

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    setBusy(null)
    if (open) {
      setForm(initialForm(initial)); setAdded(null); setError('')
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
  const run = (kind: 'add' | 'setup' | 'check' | 'install', work: () => Promise<ServerView>, after?: (s: ServerView) => void) =>
    start(kind, work, s => { setAdded(s); onAdded(s); after?.(s) })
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
    if (!routeInput) return
    const usedOwnKey = form.key !== NEW_KEY
    run('add', () => api.addServer({
      name: form.name.trim(), host: form.host.trim(), port: Number(form.port), user: form.user.trim(),
      ownKey: usedOwnKey ? form.key : null,
      route: routeInput,
    }), s => {
      if (usedOwnKey) run('check', () => api.checkServer(s.id))
    })
  }

  return { form, setForm, keys, added, busy, error, run, pickWireguard, pasteWireguard, add }
}

export function AddServerDialog({ open, initial = null, onOpenChange, onAdded }: {
  open: boolean
  initial?: DiscoveredSshHostView | null
  onOpenChange: (open: boolean) => void
  onAdded: (s: ServerView) => void
}) {
  const { form, setForm, keys, added, busy, error, run, pickWireguard, pasteWireguard, add } = useAddServerState(
    open, initial, onAdded,
  )
  const keyOptions: SelectOption<string>[] = [
    ...keys.map(k => ({ value: k, label: `~/.ssh/${k}` })),
    { value: NEW_KEY, label: t('New key in the Keychain') },
  ]
  const needsServerPart = Boolean(
    added && added.health.state === 'checked' && added.installable && !added.health.facts?.part,
  )
  const ready = Boolean(
    form.host.trim()
    && form.user.trim()
    && (form.route === 'system' || (form.route === 'wireguard' ? form.wireguard !== null : form.proxy.endpoint.trim())),
  )

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-md dialog-h-md">
        <DialogHeader>
          <DialogTitle>{t('Add server')}</DialogTitle>
          <DialogDescription>{t('A Linux KVM server for isolated microVMs, or any standard Linux VPS (no KVM) for Direct VPS mode.')}</DialogDescription>
        </DialogHeader>
        <DialogPanel>
          {added ? (
            <AddedServerBody added={added} error={error} />
          ) : (
            <ServerFields value={form} onChange={setForm} keys={keyOptions} error={error}
              disabled={busy !== null} pickingWg={busy === 'pickWg'}
              onPickWireguard={pickWireguard} onPasteWireguard={pasteWireguard} />
          )}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{added ? t('Close') : t('Cancel')}</DialogClose>
          {added ? (
            <>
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
                onClick={() => run('check', () => api.checkServer(added.id))}>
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
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function AddedServerBody({ added, error }: { added: ServerView; error: string }) {
  return (
    <div className="flex flex-col gap-3 text-sm">
      {added.publicKey ? (
        <>
          <span>{t('Add this key to ~/.ssh/authorized_keys of {user} on the server, then check it:', { user: added.user })}</span>
          <CommandBlock command={added.publicKey} />
        </>
      ) : null}
      {added.isRoot ? (
        <p className="text-xs text-muted-foreground">
          {t('anclav does not run machines as root. Create a dedicated anclav user without sudo, add it to kvm, enable lingering, copy this server’s key, and switch login to anclav.')}
        </p>
      ) : null}
      {error ? <p className="text-xs text-destructive-foreground"><VisibleText text={error} /></p> : null}
      <HealthLine server={added} />
    </div>
  )
}

function WireGuardRouteField({ wireguard, disabled, picking, onPick, onPaste, onClear }: {
  wireguard: PickedWireGuardView | null
  disabled: boolean
  picking: boolean
  onPick: () => void
  onPaste: (text: string) => Promise<void>
  onClear: () => void
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <span className="text-xs font-medium text-foreground">{t('WireGuard file')}</span>
      {wireguard ? (
        <div className="flex items-center gap-2 rounded-md border border-border/60 bg-muted/40 px-2.5 py-2">
          <div className="flex min-w-0 flex-1 flex-col gap-0.5">
            <span className="truncate font-mono text-xs text-foreground"><VisibleText text={wireguard.endpoint} /></span>
            <span className="truncate font-mono text-xs text-muted-foreground"><VisibleText text={wireguard.address} /></span>
          </div>
          <PasteWireGuardButton disabled={disabled} onApply={onPaste} />
          <Button type="button" size="xs" variant="outline" disabled={disabled} onClick={onPick}>
            {picking ? <Spinner /> : null}
            {t('Replace…')}
          </Button>
          <Button type="button" size="xs" variant="ghost" disabled={disabled} onClick={onClear}>
            {t('Clear')}
          </Button>
        </div>
      ) : (
        <div className="flex items-center gap-1.5">
          <PasteWireGuardButton disabled={disabled} onApply={onPaste} />
          <Button type="button" size="xs" variant="outline" disabled={disabled} onClick={onPick}>
            {picking ? <Spinner /> : null}
            {t('Choose .conf…')}
          </Button>
        </div>
      )}
      <span className="text-xs text-muted-foreground">
        {t('A WireGuard .conf file with one peer; its keys stay in anclav.')}
      </span>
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
  const proxy = (change: Partial<ProxyForm>) => set({ proxy: { ...value.proxy, ...change } })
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
    {value.route === 'wireguard' ? (
      <WireGuardRouteField wireguard={value.wireguard} disabled={disabled} picking={pickingWg}
        onPick={onPickWireguard} onPaste={onPasteWireguard} onClear={() => set({ wireguard: null })} />
    ) : value.route !== 'system' ? (
      <div className="grid grid-cols-2 gap-3">
        <SettingsField label={t('Address')}>
          <Input font="mono" spellCheck={false} placeholder="host:port" value={value.proxy.endpoint}
            onChange={e => proxy({ endpoint: e.currentTarget.value })} />
        </SettingsField>
        <SettingsField label={t('User')}>
          <Input spellCheck={false} value={value.proxy.user} placeholder={t('none')}
            onChange={e => proxy({ user: e.currentTarget.value })} />
        </SettingsField>
        <SettingsField label={t('Password')} className="col-span-2">
          <PasswordInput autoComplete="off" value={value.proxy.password} placeholder={t('none')}
            showLabel={t('Show the password')} hideLabel={t('Hide the password')}
            onChange={e => proxy({ password: e.currentTarget.value })} />
        </SettingsField>
      </div>
    ) : null}
    </>
  )
}
