/* Lightweight 1-click dialog for cloning a stopped local profile (`api.cloneProfile`).
   Duplicates the disk (APFS CoW or fresh encrypted container) with a fresh device,
   SSH, and encryption identity, without copying Vault passwords or API keys. */
import { useEffect, useRef, useState } from 'react'

import { api, errorMessage, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import { beginWork } from '~/shared/machine-work'
import { refreshProfiles } from '~/shared/profiles-store'

import { AccountsCopyCheckbox } from './accounts-copy-checkbox'
import { Button } from './button'
import {
  Dialog,
  DialogClose,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from './dialog'
import { Input } from './input'
import { SettingsField } from './settings/settings-layout'
import { Spinner } from './spinner'
import { showToast } from './toast'

const PROFILE_NAME_MAX = 64
const COPY_SUFFIX = ' copy'
const COPY_BASE_MAX = PROFILE_NAME_MAX - COPY_SUFFIX.length

function defaultCopyName(srcName: string): string {
  const base = [...srcName.trim()].slice(0, COPY_BASE_MAX).join('').trimEnd()
  return `${base}${COPY_SUFFIX}`
}

/** Whether a profile can be cloned right now (stopped and local). */
export function isProfileCloneable(profile: Pick<ProfileSummary, 'state' | 'location'>): boolean {
  const stopped = profile.state === 'stopped' || profile.state === 'failed'
  return stopped && profile.location !== 'server'
}

/** Label for the «Clone…» menu item reflecting why it is disabled when unavailable. */
export function cloneMenuLabel(profile: Pick<ProfileSummary, 'state' | 'location'>): string {
  if (profile.location === 'server') return t('Clone (local profiles only)')
  const stopped = profile.state === 'stopped' || profile.state === 'failed'
  return stopped ? t('Clone…') : t('Clone (stop it first)')
}

/** Whether some AI agent of profile `id` has accounts apart (ADR 0037), even
 *  one that is not its first: only then is there a choice to make. Unknown
 *  when they could not be read; then the choice is offered all the same.
 *  Bound to `seq` so reopening for the same profile always starts in `'loading'`. */
function useOtherAccounts(id: string | null, seq: number): 'loading' | 'yes' | 'no' | 'unknown' {
  const [found, setFound] = useState<{ id: string; seq: number; is: 'yes' | 'no' | 'unknown' } | null>(null)
  useEffect(() => {
    if (id === null) return
    let live = true
    api.harnesses(id).then(
      view => { if (live) setFound({ id, seq, is: view.harnesses.some(h => Boolean(h.accounts)) ? 'yes' : 'no' }) },
      () => { if (live) setFound({ id, seq, is: 'unknown' }) },
    )
    return () => { live = false }
  }, [id, seq])
  return found !== null && found.id === id && found.seq === seq ? found.is : 'loading'
}

export function CloneProfileDialog({ open, profile, onOpenChange, onCloned }: {
  open: boolean
  profile: Pick<ProfileSummary, 'id' | 'name'> | null
  onOpenChange: (open: boolean) => void
  onCloned?: (created: ProfileSummary) => void
}) {
  const [name, setName] = useState(() => (open && profile ? defaultCopyName(profile.name) : ''))
  const [error, setError] = useState('')
  const [cloning, setCloning] = useState(false)
  const [accounts, setAccounts] = useState(false)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const key = open && profile ? `${profile.id}:${profile.name}` : ''
  const [lastKey, setLastKey] = useState(key)
  const [openSeq, setOpenSeq] = useState(() => (open && profile ? 1 : 0))
  if (key !== lastKey) {
    setLastKey(key)
    if (open && profile) {
      setOpenSeq(s => s + 1)
      setName(defaultCopyName(profile.name))
      setError('')
      setAccounts(false)
    }
  }
  const others = useOtherAccounts(open ? profile?.id ?? null : null, openSeq)

  const submit = async () => {
    // Never cloned before the agents' accounts are known: no silent choice.
    if (!profile || cloning || others === 'loading') return
    const trimmed = name.trim()
    if (!trimmed) return
    setCloning(true)
    setError('')
    const endWork = beginWork(profile.id)
    try {
      const created = await api.cloneProfile(profile.id, trimmed, (others === 'yes' || others === 'unknown') && accounts)
      refreshProfiles()
      if (!mountedRef.current) return
      showToast(t('Cloned to {name}', { name: created.name }), 'success')
      onCloned?.(created)
      onOpenChange(false)
    } catch (e: unknown) {
      if (!mountedRef.current) return
      setError(errorMessage(e))
    } finally {
      endWork()
      if (mountedRef.current) setCloning(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!cloning) onOpenChange(next) }}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{t('Clone profile')}</DialogTitle>
          <DialogDescription>
            {t('Duplicates the disk with a fresh device identity, SSH keys, and encryption key. Vault passwords and API keys are not copied.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <SettingsField
            label={t('Name')}
            hint={error ? <span className="text-destructive-foreground">{error}</span> : undefined}
          >
            <Input
              autoFocus
              disabled={cloning}
              maxLength={PROFILE_NAME_MAX}
              value={name}
              aria-invalid={error ? true : undefined}
              onChange={e => { setName(e.currentTarget.value); if (error) setError('') }}
              onKeyDown={e => { if (e.key === 'Enter' && !e.nativeEvent.isComposing) void submit() }}
            />
          </SettingsField>
          {others === 'yes' || others === 'unknown' ? (
            <AccountsCopyCheckbox checked={accounts} disabled={cloning} onChange={setAccounts}
              note={others === 'unknown' ? t('Could not tell whether the agents have other accounts; off: only the first goes along.') : undefined} />
          ) : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={cloning} />}>{t('Cancel')}</DialogClose>
          <Button disabled={!name.trim() || cloning || others === 'loading'} onClick={() => { void submit() }}>
            {cloning ? <Spinner /> : null}
            {cloning ? t('Cloning…') : t('Clone')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
