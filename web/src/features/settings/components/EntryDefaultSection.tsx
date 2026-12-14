/* Settings → Network: global default entry hop (OFF by default, ADR 0029).
   When enabled, connections to each profile's proxy exit go through this first
   hop so the proxy provider never sees this computer's real IP. */
import { useEffect, useState } from 'react'
import { RouteIcon, ShieldIcon } from 'lucide-react'

import { api, type EntryKind, type EntryRouteView } from '~/shared/api'
import { EntryRouteFields } from '~/shared/entry-fields'
import { draftOf, entryKindOptions, parseTorPort, toEntryInput, type EntryDraft } from '~/shared/entry-form'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsFooter, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'

export function EntryDefaultSection() {
  const [saved, setSaved] = useState<EntryRouteView>({ kind: 'off', hasPassword: false })
  const [draft, setDraft] = useState<EntryDraft>(() => draftOf())
  const [attempt, setAttempt] = useState(0)
  const [settled, setSettled] = useState<{ attempt: number; error: unknown } | null>(null)
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)

  const loading = settled?.attempt !== attempt
  const loadError = settled?.attempt === attempt ? settled.error : null
  const retry = () => setAttempt(n => n + 1)

  useEffect(() => {
    let active = true
    void api.getDefaultEntry().then(view => {
      if (!active) return
      setSaved(view)
      setDraft(draftOf(view))
      setSettled({ attempt, error: null })
    }, (e: unknown) => {
      if (!active) return
      setSettled({ attempt, error: e })
    })
    return () => { active = false }
  }, [attempt])

  const save = (nextDraft: EntryDraft) => {
    const input = toEntryInput(nextDraft)
    if (!input) return
    setBusy(true)
    setFailure(null)
    void api.setDefaultEntry(input).then(view => {
      setSaved(view)
      setDraft(draftOf(view))
      showToast(t('Entry hop saved'), 'success')
    }, (e: unknown) => setFailure(e)).finally(() => setBusy(false))
  }

  const pickKind = (kind: EntryKind) => {
    const next = { ...draft, kind }
    setDraft(next)
    setFailure(null)
    if (kind === 'off' && saved.kind !== 'off') save(next)
  }

  const pickWireguard = () => {
    setBusy(true)
    setFailure(null)
    void api.chooseDefaultEntryWireguard().then(view => {
      if (!view) return
      setSaved(view)
      setDraft(draftOf(view))
      showToast(t('WireGuard entry saved'), 'success')
    }, (e: unknown) => setFailure(e)).finally(() => setBusy(false))
  }

  const pasteWireguard = async (text: string) => {
    setBusy(true)
    setFailure(null)
    try {
      const view = await api.setDefaultEntryWireguardText(text)
      setSaved(view)
      setDraft(draftOf(view))
      showToast(t('WireGuard entry saved'), 'success')
    } catch (e: unknown) {
      setFailure(e)
      throw e
    } finally {
      setBusy(false)
    }
  }

  const needsSave = draft.kind !== 'off' && draft.kind !== 'wireguard'
  const canSave = (draft.kind === 'tor' && parseTorPort(draft.port) !== null)
    || (draft.kind === 'sshServer' && Boolean(draft.serverId))
    || ((draft.kind === 'http' || draft.kind === 'socks5') && Boolean(draft.endpoint.trim()))

  return (
    <SettingsSection title={t('Entry hop')} icon={<ShieldIcon aria-hidden />}>
      {loading ? (
        <SettingsNote>
          <RowsSkeleton rows={2} label={t('Loading entry hop')} />
        </SettingsNote>
      ) : loadError !== null ? (
        <SettingsRow title={t('Hide connection to proxy by default')} icon={<RouteIcon />}
          status={<FailureNote error={loadError} />}
          control={<Button size="xs" variant="outline" onClick={retry}>{t('Retry')}</Button>} />
      ) : (
        <>
          <SettingsRow title={t('Hide connection to proxy by default')} icon={<RouteIcon />}
            description={t('Routes each profile’s proxy connection through a first hop so the proxy provider does not see your real IP. Fails closed if the entry drops.')}
            status={failure === null ? undefined : <FailureNote error={failure} />}
            control={
              <OptionSelect label={t('Hide connection to proxy by default')} className="w-56"
                value={draft.kind} options={entryKindOptions(true)} onChange={pickKind} />
            } />
          <EntryRouteFields draft={draft} saved={saved} busy={busy} onChange={setDraft}
            onPickWireguard={pickWireguard} onPasteWireguard={pasteWireguard} />
          {needsSave ? (
            <SettingsFooter>
              <Button size="xs" variant="outline" className="ms-auto" disabled={busy || !canSave}
                onClick={() => save(draft)}>
                {busy ? <Spinner /> : null}
                {t('Save')}
              </Button>
            </SettingsFooter>
          ) : null}
        </>
      )}
    </SettingsSection>
  )
}
