/* Moving every secret to another store (ADR 0021): where in it (a vault, a
   folder or a collection), the profiles whose secrets move, each one's step as
   the core reports it, and the outcome. Nothing is lost: a failure puts the new
   store back as it was and the old one stays in use. A locked store offers
   «Unlock», then the move runs again. */
import { useEffect, useState } from 'react'
import { CheckIcon, Undo2Icon, XIcon } from 'lucide-react'

import {
  api, CoreError, errorMessage, type MoveRow, type MoveStep, type SecretStoreView, type StoreKind, type StorePlace,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { storeName } from '~/shared/secret-store-words'
import { askUnlock } from '~/shared/secret-unlock'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Dot } from '~/shared/ui/dot'
import { Input } from '~/shared/ui/input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { StatusLine } from '~/shared/ui/status-line'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { stateWords } from './store-state'
import { StoreHint } from './StoreStatus'

function MoveSecretsLoading() {
  return (
    <div className="rounded-md border border-border/60 bg-field py-1">
      <RowsSkeleton rows={3} size="dense" label={t('Loading')} />
    </div>
  )
}

function StepMark({ step }: { step: MoveStep | undefined }) {
  if (step === 'copying') return <Spinner />
  if (step === 'copied') return <CheckIcon className="size-3.5 text-muted-foreground" />
  if (step === 'failed') return <XIcon className="size-3.5 text-destructive-foreground" />
  if (step === 'undone') return <Undo2Icon className="size-3.5 text-muted-foreground" />
  return <Dot tone="off" />
}

function stepWords(step: MoveStep | undefined): string {
  switch (step) {
    case 'copying': return t('Moving…')
    case 'copied': return t('Moved')
    case 'failed': return t('Failed')
    case 'undone': return t('Put back')
    default: return t('Waiting')
  }
}

/** Where in the store: 1Password's vault, Bitwarden's folder or collection. */
function PlaceFields({ to, place, disabled, onChange }: {
  to: StoreKind | null
  place: StorePlace
  disabled: boolean
  onChange: (change: (p: StorePlace) => StorePlace) => void
}) {
  const field = (key: 'onepasswordVault' | 'bitwardenFolder' | 'bitwardenCollection', value: string) =>
    onChange(p => ({ ...p, [key]: key === 'bitwardenCollection' ? (value || null) : value }))
  return (
    <>
      {to === '1password' ? (
        <SettingsField label={t('Vault')} hint={t('Made on first use if there is none of this name.')}>
          <Input value={place.onepasswordVault} disabled={disabled}
            onChange={e => field('onepasswordVault', e.currentTarget.value)} />
        </SettingsField>
      ) : null}
      {to === 'bitwarden' ? (
        <>
          <SettingsField label={t('Folder')} hint={t('Made on first use if there is none of this name.')}>
            <Input value={place.bitwardenFolder} disabled={disabled || Boolean(place.bitwardenCollection)}
              onChange={e => field('bitwardenFolder', e.currentTarget.value)} />
          </SettingsField>
          <SettingsField label={t('Organisation collection (optional)')}
            hint={t('A collection id, in place of the folder.')}>
            <Input font="mono" value={place.bitwardenCollection ?? ''} disabled={disabled}
              onChange={e => field('bitwardenCollection', e.currentTarget.value.trim())} />
          </SettingsField>
        </>
      ) : null}
    </>
  )
}

export function MoveSecretsDialog({ to, view, onClose, onMoved }: {
  /** The store to move to; the dialog is open while there is one. */
  to: StoreKind | null
  view: SecretStoreView
  onClose: () => void
  onMoved: (view: SecretStoreView) => void
}) {
  const [place, setPlace] = useState<StorePlace>(view.chosen)
  const [rows, setRows] = useState<MoveRow[] | null>(null)
  const [steps, setSteps] = useState<Record<string, MoveStep>>({})
  const [running, setRunning] = useState(false)
  const [error, setError] = useState<CoreError | null>(null)
  // Each opening starts afresh (set while rendering, React's way to reset on a prop).
  const [shownFor, setShownFor] = useState<StoreKind | null>(null)
  if (to !== shownFor) {
    setShownFor(to)
    setPlace({ ...view.chosen, kind: to ?? view.chosen.kind })
    setRows(null)
    setSteps({})
    setError(null)
  }
  useEffect(() => {
    if (!to) return
    api.secretsToMove().then(setRows, (e: unknown) => setError(e instanceof CoreError ? e : null))
  }, [to])
  useEffect(() => api.onSecretsMove(e => setSteps(s => ({ ...s, [e.key]: e.step }))), [])

  const target = view.stores.find(s => s.kind === to)
  const blocked = target?.state === 'noProgram' || target?.state === 'signedOut'
  const run = () => {
    if (!to || running) return
    setRunning(true)
    setError(null)
    setSteps({})
    api.moveSecrets(place).then(done => {
      onMoved(done.view)
      showToast(tn(done.moved, {
        one: '{n} item of secrets moved to {store}', other: '{n} items of secrets moved to {store}',
      }, { store: storeName(to) }), 'success')
      if (done.lost > 0) {
        showToast(t('{n} secret items could not be written again and are lost.', { n: done.lost }), 'error')
      } else if (done.sharedItems) {
        showToast(t('The two stores are one place under two names: nothing was removed.'), 'error')
      } else if (done.leftInOld > 0) {
        showToast(t('{store} kept {n} old copies: remove them there by hand.', {
          store: storeName(view.chosen.kind), n: done.leftInOld,
        }), 'error')
      }
    }, (e: unknown) => setError(e instanceof CoreError ? e : new CoreError({
      kind: 'failed', code: 'failed', params: { detail: errorMessage(e) },
    }))).finally(() => setRunning(false))
  }
  const name = to ? storeName(to) : ''

  return (
    <Dialog open={to !== null} onOpenChange={open => { if (!open && !running) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Move secrets to {store}?', { store: name })}</DialogTitle>
          <DialogDescription>
            {t('Every profile’s and server’s secrets are copied to {store} and checked; then {store} is used and the copies in {from} are removed. If anything fails, nothing changes.', { store: name, from: storeName(view.chosen.kind) })}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          {target ? (
            <div className="flex flex-col gap-2">
              {to !== 'keychain' ? (
                <StatusLine tone={stateWords(target).tone} headline={stateWords(target).headline}
                  detail={target.version ?? undefined} />
              ) : null}
              <StoreHint row={target} />
            </div>
          ) : null}
          <PlaceFields to={to} place={place} disabled={running} onChange={setPlace} />
          <div className="flex flex-col gap-1.5" aria-live="polite">
            <span className="text-xs font-medium text-foreground">{t('Profiles and servers')}</span>
            {rows === null ? <MoveSecretsLoading /> : rows.length === 0 ? (
              <span className="text-xs text-muted-foreground">
                {t('No profile or server keeps secrets yet: only the store changes.')}
              </span>
            ) : (
              <div className="divide-y divide-border/60 rounded-md border border-border/60 bg-field">
                {rows.map(r => (
                  <div key={r.key} className="flex items-center gap-2 px-3 py-1.5 text-xs">
                    <span className="flex size-4 items-center justify-center"><StepMark step={steps[r.key]} /></span>
                    <span className="min-w-0 flex-1 truncate text-foreground">
                      <VisibleText text={r.server ? t('Server {name}', { name: r.name ?? '' }) : r.proxy ? t('Proxy {name}', { name: r.name ?? '' }) : r.name ?? t('Without a profile')} />
                    </span>
                    <span className="text-muted-foreground">{stepWords(steps[r.key])}</span>
                  </div>
                ))}
              </div>
            )}
          </div>
          {error ? (
            <StatusLine tone="bad" headline={t('Nothing was moved')}
              detail={error.params.unrestored
                ? `${error.message} ${t('{n} copies stayed in {store}: remove them there by hand.', { n: error.params.unrestored, store: name })}`
                : error.message} />
          ) : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={running} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          {error?.kind === 'locked' ? (
            <Button onClick={() => askUnlock({ kind: error.params.store as StoreKind, retry: run })}>
              {t('Unlock')}
            </Button>
          ) : (
            <Button disabled={running || blocked || rows === null} onClick={run}>
              {running ? <Spinner /> : null}
              {error ? t('Retry') : t('Move secrets')}
            </Button>
          )}
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
