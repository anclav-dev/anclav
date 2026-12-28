/* Profile → Network: per-profile entry hop override (Inherit default / Off / Custom).
   Kept separate from ExitSection.tsx so exit proxy settings stay independent (ADR 0029). */
import { type Dispatch, type SetStateAction, useEffect, useState } from 'react'
import { RouteIcon, ShieldIcon } from 'lucide-react'

import {
  api, type EntryOverrideMode, type EntryOverrideView, type ProfileDetail,
} from '~/shared/api'
import { EntryRouteFields } from '~/shared/entry-fields'
import {
  draftOf, entryDraftReady, entryKindOptions, entrySummary, toEntryInput, type EntryDraft, type EntryDraftKind,
} from '~/shared/entry-form'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

function modeOptions(wireguardExit: boolean): SelectOption<EntryOverrideMode>[] {
  return [
    { value: 'inherit', label: t('Inherit default'), tip: t('Use the first hop set for the whole app') },
    { value: 'off', label: t('Off'), tip: t('Connect to the exit directly, with no first hop') },
    { value: 'custom', label: t('Custom'), disabled: wireguardExit, tip: t('A first hop just for this profile, before the exit') },
  ]
}

function useProfileEntryHop(profileId: string) {
  const [saved, setSaved] = useState<EntryOverrideView>({
    mode: 'inherit',
    effective: { kind: 'off', hasPassword: false },
  })
  const [mode, setMode] = useState<EntryOverrideMode>('inherit')
  const [draft, setDraft] = useState<EntryDraft>(() => ({ ...draftOf(), kind: 'proxy' }))
  const [attempt, setAttempt] = useState(0)
  const [settled, setSettled] = useState<{ ask: string; error: unknown } | null>(null)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)

  const ask = `${profileId}#${attempt}`
  const loading = settled?.ask !== ask
  const loadError = settled?.ask === ask ? settled.error : null
  const retry = () => setAttempt(n => n + 1)

  useEffect(() => {
    let active = true
    void api.getProfileEntry(profileId).then(view => {
      if (!active) return
      setSaved(view)
      setMode(view.mode)
      setDraft(view.custom ? draftOf(view.custom) : { ...draftOf(), kind: 'proxy' })
      setFailure(null)
      setSettled({ ask, error: null })
    }, (e: unknown) => {
      if (!active) return
      setFailure(null)
      setSettled({ ask, error: e })
    })
    return () => { active = false }
  }, [profileId, ask])

  const applyView = (view: EntryOverrideView, message: string) => {
    setSaved(view)
    setMode(view.mode)
    if (view.custom) setDraft(draftOf(view.custom))
    showToast(message, 'success')
  }

  const saveMode = (nextMode: EntryOverrideMode, nextDraft?: EntryDraft, rollbackMode?: EntryOverrideMode) => {
    const custom = nextMode === 'custom' && nextDraft ? toEntryInput(nextDraft) : undefined
    if (nextMode === 'custom' && !custom) return
    setBusy(true)
    setFailure(null)
    void api.setProfileEntry(profileId, { mode: nextMode, custom: custom ?? undefined })
      .then(view => applyView(view, t('Entry hop saved')), (e: unknown) => {
        setFailure(e)
        if (rollbackMode !== undefined) setMode(rollbackMode)
      })
      .finally(() => setBusy(false))
  }

  const pickWireguard = () => {
    setBusy(true)
    setFailure(null)
    void api.chooseProfileEntryWireguard(profileId)
      .then(view => { if (view) applyView(view, t('WireGuard entry saved')) }, (e: unknown) => setFailure(e))
      .finally(() => setBusy(false))
  }

  const pasteWireguard = async (text: string) => {
    setBusy(true)
    setFailure(null)
    try {
      applyView(await api.setProfileEntryWireguardText(profileId, text), t('WireGuard entry saved'))
    } catch (e: unknown) {
      setFailure(e)
      throw e
    } finally {
      setBusy(false)
    }
  }

  return {
    saved, mode, setMode, draft, setDraft, loading, loadError, retry, busy, failure, setFailure,
    saveMode, pickWireguard, pasteWireguard,
  }
}

export function EntryHopSection({ profile }: { profile: ProfileDetail }) {
  const {
    saved, mode, setMode, draft, setDraft, loading, loadError, retry, busy, failure, setFailure,
    saveMode, pickWireguard, pasteWireguard,
  } = useProfileEntryHop(profile.id)

  const pickMode = (next: EntryOverrideMode) => {
    setMode(next)
    setFailure(null)
    if (next !== 'custom' && next !== saved.mode) saveMode(next, undefined, saved.mode)
  }

  const pickKind = (kind: EntryDraftKind) => {
    setDraft(d => ({ ...d, kind }))
    setFailure(null)
  }

  const isWireguardExit = profile.exit === 'wireguard'
  const isTorExit = profile.exit === 'tor'
  const isSshExit = profile.exit === 'ssh'
  const entryUnsupported = isWireguardExit || isTorExit || isSshExit
  const isRemote = profile.location === 'server'
  const activeDraft = isRemote && draft.kind === 'sshServer' ? { ...draft, kind: 'proxy' as const } : draft
  const description = isWireguardExit
    ? t('Entry hops apply to HTTP and SOCKS5 proxy exits; a WireGuard exit cannot be chained over a TCP entry hop.')
    : isTorExit
      ? t('Entry hops cannot be combined with a Tor exit. Configure Tor bridges in the Network exit card instead.')
      : isSshExit
        ? t('Entry hops apply to HTTP and SOCKS5 proxy exits; an SSH Proxy exit connects through its SSH server directly.')
        : mode === 'inherit' && isRemote
          ? t('The default entry hop applies only to profiles on this computer; this profile connects from its server. Choose Custom to give it an entry hop of its own.')
        : mode === 'inherit'
          ? t('Your proxy provider will not see your real IP when an entry hop is active. Current default: {current}.', { current: entrySummary(saved.effective) })
          : t('Routes this profile’s proxy connection through a first hop so the proxy provider does not see your real IP. Applies on the next start.')

  const showCustom = mode === 'custom' && !entryUnsupported

  return (
    <SettingsSection title={t('Hide connection to proxy')} icon={<ShieldIcon aria-hidden />}>
      {loading ? (
        <SettingsRowsSkeleton rows={1} description control="select" label={t('Loading entry hop')} />
      ) : loadError !== null ? (
        <SettingsRow title={t('Entry hop')} icon={<ShieldIcon />}
          status={<FailureNote error={loadError} />}
          control={<Button size="xs" variant="outline" onClick={retry}>{t('Retry')}</Button>} />
      ) : (
        <>
          <SettingsRow title={t('Entry hop')} icon={<ShieldIcon />} description={description}
            status={failure === null ? undefined : <FailureNote error={failure} />}
            control={
              <OptionSelect label={t('Entry hop')} className="w-48" value={mode}
                disabled={busy}
                options={modeOptions(entryUnsupported)} onChange={pickMode} />
            } />
          {showCustom ? (
            <CustomEntryRows draft={activeDraft} saved={saved.custom} isRemote={isRemote} busy={busy}
              onPickKind={pickKind} onChange={setDraft} onPickWireguard={pickWireguard}
              onPasteWireguard={pasteWireguard}
              onSave={() => saveMode('custom', activeDraft)} />
          ) : null}
        </>
      )}
    </SettingsSection>
  )
}

function CustomEntryRows({ draft, saved, isRemote, busy, onPickKind, onChange, onPickWireguard, onPasteWireguard, onSave }: {
  draft: EntryDraft
  saved: EntryOverrideView['custom']
  isRemote: boolean
  busy: boolean
  onPickKind: (kind: EntryDraftKind) => void
  onChange: Dispatch<SetStateAction<EntryDraft>>
  onPickWireguard: () => void
  onPasteWireguard: (text: string) => Promise<void>
  onSave: () => void
}) {
  const needsSave = draft.kind !== 'wireguard'
  const canSave = entryDraftReady(draft)
  return (
    <>
      <SettingsRow title={t('Entry type')} icon={<RouteIcon />}
        control={
          <OptionSelect label={t('Entry type')} className="w-48" value={draft.kind}
            options={entryKindOptions(false, !isRemote)} onChange={onPickKind} />
        } />
      <EntryRouteFields draft={draft} saved={saved} busy={busy} allowLocalDetect={!isRemote} onChange={onChange}
        onPickWireguard={onPickWireguard} onPasteWireguard={onPasteWireguard} />
      {needsSave ? (
        <SettingsFooter>
          <Button size="xs" variant="outline" className="ms-auto" disabled={busy || !canSave} onClick={onSave}>
            {busy ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </SettingsFooter>
      ) : null}
    </>
  )
}
