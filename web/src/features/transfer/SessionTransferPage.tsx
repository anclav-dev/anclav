/* Dedicated «Session transfer» review screen (`#transfer/<id>`): displays a
   redacted breakdown of staged domains/cookies, lets the user pick domains,
   compare against an existing profile or create a matched new profile with a
   saved proxy, and imports cookies server-side before deleting the staged file. */
import { useCallback, useEffect, useRef, useState, type RefObject } from 'react'
import { ArrowLeftIcon, CookieIcon, GlobeIcon, XIcon } from 'lucide-react'

import {
  api, errorMessage, type PendingTransferDetail, type SavedProxyView, type TransferProfileSnapshot,
} from '~/shared/api'
import { showInProfileBrowser } from '~/shared/browser-pages'
import { isWebPage } from '~/shared/lib/web-url'
import { t, tn } from '~/shared/i18n'
import { refreshProfiles, useProfiles } from '~/shared/profiles-store'
import { Alert, AlertDescription } from '~/shared/ui/alert'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { showError } from '~/shared/ui/error-toast'
import { SessionTransferSkeleton } from '~/shared/ui/page-skeletons'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'
import { VisibleText } from '~/shared/ui/visible-text'

import { refreshPendingTransfers } from './pending-store'
import { formatExpiryRemaining, pickInitialProfileId } from './transfer-compare'
import { TransferExistingPanel } from './TransferExistingPanel'
import { TransferNewProfilePanel } from './TransferNewProfilePanel'
import { Hint } from '~/shared/ui/hint'

type DestinationMode = 'existing' | 'new'
type PendingCreate = { profileId: string; profileName: string; domains: string[]; failed: string | null }

function TransferHeader({ transfer, nowUnix, discarding, discardDisabled, onBack, onDiscard }: {
  transfer: PendingTransferDetail
  nowUnix: number
  discarding: boolean
  discardDisabled: boolean
  onBack: () => void
  onDiscard: () => void
}) {
  const originText = transfer.sourceUrl ?? transfer.primaryDomain
  return (
    <header className="flex flex-col gap-3">
      <div className="flex items-center justify-between gap-2">
        <InlineButton tone="muted" className="gap-1.5 text-xs" onClick={onBack}>
          <ArrowLeftIcon className="size-3.5" aria-hidden />
          {t('Back to the profiles')}
        </InlineButton>
        <InlineButton tone="quiet" className="text-xs" disabled={discardDisabled} onClick={onDiscard}>
          {discarding ? <Spinner /> : <XIcon className="size-3.5" aria-hidden />}
          {t('Discard draft')}
        </InlineButton>
      </div>
      <div className="flex flex-wrap items-baseline justify-between gap-2">
        <h1 className="text-2xl font-medium text-foreground">{t('Session transfer')}</h1>
        <span className="text-xs text-muted-foreground tabular-nums">
          {t('Staged locally · removed after import')} · {formatExpiryRemaining(transfer.expiresAtUnix, nowUnix)}
        </span>
      </div>
      <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground">
        {originText ? (
          <span className="inline-flex max-w-full items-center gap-1.5 font-mono text-foreground">
            <GlobeIcon className="size-3.5 shrink-0 text-muted-foreground" aria-hidden />
            <span className="truncate"><VisibleText text={originText} /></span>
          </span>
        ) : null}
        <Badge size="sm" variant="secondary">
          {tn(transfer.totalCookies, { one: '{n} cookie', other: '{n} cookies' })}
        </Badge>
        <Badge size="sm" variant="outline">
          {tn(transfer.domains.length, { one: '{n} domain', other: '{n} domains' })}
        </Badge>
      </div>
    </header>
  )
}

function DomainsChecklist({ transfer, selected, onToggle }: {
  transfer: PendingTransferDetail
  selected: Set<string>
  onToggle: (domain: string, checked: boolean) => void
}) {
  return (
    <SettingsSection title={t('Domains & cookies')} icon={<CookieIcon />}>
      <div className="divide-y divide-border/60">
        {transfer.domains.map(entry => {
          const checked = selected.has(entry.domain)
          return (
            <label key={entry.domain}
              className="flex cursor-pointer items-center justify-between gap-3 px-4 py-2.5 transition-colors duration-hover hover:bg-accent/60">
              <span className="flex min-w-0 items-center gap-2.5">
                <Checkbox
                  checked={checked}
                  aria-label={entry.domain}
                  onCheckedChange={next => onToggle(entry.domain, Boolean(next))}
                />
                <span className="truncate font-mono text-xs text-foreground">
                  <VisibleText text={entry.domain} />
                </span>
              </span>
              <span className="flex shrink-0 items-center gap-2">
                {entry.authCookieCount > 0 ? (
                  <span className="text-2xs text-muted-foreground tabular-nums">
                    {tn(entry.authCookieCount, { one: '{n} auth', other: '{n} auth' })}
                  </span>
                ) : null}
                <Badge size="sm" variant="outline">
                  {tn(entry.cookieCount, { one: '{n} cookie', other: '{n} cookies' })}
                </Badge>
              </span>
            </label>
          )
        })}
      </div>
    </SettingsSection>
  )
}

function AutoImportBanner({ pending, profileState, importing, onRetry, onOpenProfile, onCancel }: {
  pending: PendingCreate
  profileState: string
  importing: boolean
  onRetry: () => void
  onOpenProfile: () => void
  onCancel: () => void
}) {
  const statusText = pending.failed
    ? pending.failed
    : importing
      ? t('Importing cookies into {name}…', { name: pending.profileName })
      : profileState === 'failed'
        ? t('Machine failed to start. Open the profile to check why, or retry import once running.')
        : t('Starting {name}… cookies will import automatically once ready.', { name: pending.profileName })

  return (
    <Alert variant={pending.failed || profileState === 'failed' ? 'error' : 'info'}>
      {importing || (!pending.failed && profileState !== 'failed') ? <Spinner /> : null}
      <AlertDescription>
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="min-w-0"><VisibleText text={statusText} /></span>
          <div className="flex items-center gap-1.5">
            {pending.failed || profileState === 'running' ? (
              <Button size="xs" variant="outline" disabled={importing} onClick={onRetry}>
                {t('Retry import')}
              </Button>
            ) : null}
            <Button size="xs" variant="outline" onClick={onOpenProfile}>{t('Open profile')}</Button>
            <Button size="xs" variant="ghost" onClick={onCancel}>{t('Cancel')}</Button>
          </div>
        </div>
      </AlertDescription>
    </Alert>
  )
}

function mergeLiveProfiles(
  snapshots: TransferProfileSnapshot[],
  liveProfiles: ReturnType<typeof useProfiles>['state'],
): TransferProfileSnapshot[] {
  if (liveProfiles.status !== 'ready') return snapshots
  const byId = new Map(liveProfiles.profiles.map(p => [p.id, p]))
  return snapshots.map(snap => {
    const live = byId.get(snap.id)
    if (!live) return snap
    const hasBrowser = live.components ? live.components.includes('browser') : snap.hasBrowser
    return { ...snap, state: live.state, browserCap: live.browserCap, hasBrowser }
  })
}

function useTransferState(transferId: string, initialProfileId: string | null) {
  const [transfer, setTransfer] = useState<PendingTransferDetail | null>(null)
  const [proxies, setProxies] = useState<SavedProxyView[]>([])
  const [loadError, setLoadError] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [selectedDomains, setSelectedDomains] = useState<Set<string>>(() => new Set())
  const [mode, setMode] = useState<DestinationMode>('existing')
  const [profileId, setProfileId] = useState<string | null>(null)
  const [newName, setNewName] = useState('')
  const [proxyId, setProxyId] = useState<string | null>(null)

  useEffect(() => {
    let active = true
    Promise.all([api.getPendingTransfer(transferId), api.listProxies().catch(() => [] as SavedProxyView[])])
      .then(([detail, proxyList]) => {
        if (!active) return
        setTransfer(detail)
        setProxies(proxyList)
        setSelectedDomains(new Set(detail.domains.map(d => d.domain)))
        setNewName(detail.primaryDomain ?? '')
        setProfileId(pickInitialProfileId(detail.profiles, initialProfileId, detail.preferredProfileId))
        setMode(detail.profiles.length === 0 ? 'new' : 'existing')
        setProxyId(null)
        setLoadError(null)
        setLoading(false)
      }, (e: unknown) => {
        if (!active) return
        setLoadError(errorMessage(e))
        setLoading(false)
      })
    return () => { active = false }
  }, [transferId, initialProfileId])

  return {
    transfer, proxies, loadError, loading, selectedDomains, setSelectedDomains,
    mode, setMode, profileId, setProfileId, newName, setNewName, proxyId, setProxyId,
  }
}

function useAutoImportEffect(
  pendingCreate: PendingCreate | null,
  createdLive: { state: string; browserCap: string } | null,
  busy: string | null,
  autoAttemptedRef: RefObject<string | null>,
  applyToProfile: (targetId: string, domains: string[], align: boolean) => void,
) {
  useEffect(() => {
    if (!pendingCreate || pendingCreate.failed || busy !== null) return
    if (createdLive?.state !== 'running' || createdLive.browserCap !== 'ready') return
    if (autoAttemptedRef.current === pendingCreate.profileId) return
    autoAttemptedRef.current = pendingCreate.profileId
    applyToProfile(pendingCreate.profileId, pendingCreate.domains, false)
  }, [pendingCreate, createdLive, busy, autoAttemptedRef, applyToProfile])
}

function useNowUnix(): number {
  const [nowUnix, setNowUnix] = useState(() => Math.floor(Date.now() / 1000))
  useEffect(() => {
    const timer = window.setInterval(() => setNowUnix(Math.floor(Date.now() / 1000)), 15_000)
    return () => window.clearInterval(timer)
  }, [])
  return nowUnix
}

export function SessionTransferPage({
  transferId, initialProfileId = null, onBack, onOpenProfile,
}: {
  transferId: string
  initialProfileId?: string | null
  onBack: () => void
  onOpenProfile: (id: string, view?: 'overview' | 'browser') => void
}) {
  const { state: liveProfiles } = useProfiles()
  const data = useTransferState(transferId, initialProfileId)
  const [alignFingerprint, setAlignFingerprint] = useState(true)
  const [busy, setBusy] = useState<'import' | 'create' | 'discard' | null>(null)
  const [pendingCreate, setPendingCreate] = useState<PendingCreate | null>(null)
  const nowUnix = useNowUnix()
  const autoAttemptedRef = useRef<string | null>(null)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const sourceUrl = data.transfer?.sourceUrl ?? null
  const applyToProfile = useCallback((targetId: string, domains: string[], align: boolean) => {
    setBusy('import')
    api.applyPendingTransfer(transferId, targetId, domains, align)
      .then(result => {
        void refreshPendingTransfers()
        refreshProfiles()
        showToast(tn(result.importedCookies, { one: 'Imported {n} cookie', other: 'Imported {n} cookies' }), 'success')
        if (mountedRef.current) {
          onOpenProfile(targetId, 'browser')
          showInProfileBrowser(targetId, sourceUrl && isWebPage(sourceUrl) ? sourceUrl : undefined)
        }
      }, (e: unknown) => {
        if (mountedRef.current) setPendingCreate(prev => (prev ? { ...prev, failed: errorMessage(e) } : null))
        showError(e)
      })
      .finally(() => { if (mountedRef.current) setBusy(null) })
  }, [transferId, onOpenProfile, sourceUrl])

  const createdLive = pendingCreate && liveProfiles.status === 'ready'
    ? liveProfiles.profiles.find(p => p.id === pendingCreate.profileId) ?? null
    : null
  useAutoImportEffect(pendingCreate, createdLive, busy, autoAttemptedRef, applyToProfile)

  if (data.loading) {
    return <SessionTransferSkeleton />
  }
  if (!data.transfer || data.loadError) {
    return (
      <div className="flex flex-col items-start gap-2 pt-6 text-sm">
        <span className="text-foreground">{t('This staged session transfer is no longer available.')}</span>
        {data.loadError ? <span className="text-xs text-muted-foreground"><VisibleText text={data.loadError} /></span> : null}
        <InlineButton tone="muted" onClick={onBack}>{t('Back to the profiles')}</InlineButton>
      </div>
    )
  }

  const transfer = data.transfer
  const mergedProfiles = mergeLiveProfiles(transfer.profiles, liveProfiles)
  const chosenDomains = transfer.domains.filter(d => data.selectedDomains.has(d.domain)).map(d => d.domain)
  const chosenCookieCount = transfer.domains.filter(d => data.selectedDomains.has(d.domain)).reduce((s, d) => s + d.cookieCount, 0)
  const locked = busy !== null || (pendingCreate !== null && !pendingCreate.failed)
  const handleDiscard = () => {
    if (locked) return
    setBusy('discard')
    api.discardPendingTransfer(transfer.id)
      .then(() => { void refreshPendingTransfers(); showToast(t('Session transfer discarded')); if (mountedRef.current) onBack() }, showError)
      .finally(() => { if (mountedRef.current) setBusy(null) })
  }
  const handleCreate = () => {
    if (locked) return
    setBusy('create')
    api.createProfileFromTransfer(transfer.id, data.newName.trim() || null, data.proxyId, chosenDomains)
      .then(res => {
        refreshProfiles(); void refreshPendingTransfers(); autoAttemptedRef.current = null
        if (!mountedRef.current) return
        setPendingCreate({ profileId: res.profileId, profileName: res.profileName, domains: chosenDomains, failed: res.startError })
      }, showError)
      .finally(() => { if (mountedRef.current) setBusy(null) })
  }

  return (
    <div className="flex flex-col gap-6">
      <TransferHeader transfer={transfer} nowUnix={nowUnix} discarding={busy === 'discard'} discardDisabled={locked} onBack={onBack} onDiscard={handleDiscard} />
      {pendingCreate ? (
        <AutoImportBanner pending={pendingCreate} profileState={createdLive?.state ?? 'starting'} importing={busy === 'import'}
          onRetry={() => { setPendingCreate(p => (p ? { ...p, failed: null } : null)); applyToProfile(pendingCreate.profileId, pendingCreate.domains, false) }}
          onOpenProfile={() => onOpenProfile(pendingCreate.profileId, 'overview')} onCancel={() => setPendingCreate(null)} />
      ) : null}
      <DomainsChecklist transfer={transfer} selected={data.selectedDomains}
        onToggle={(domain, checked) => data.setSelectedDomains(prev => {
          const next = new Set(prev); if (checked) next.add(domain); else next.delete(domain); return next
        })} />
      <div className="flex items-center justify-between gap-3">
        <span className="text-xs font-medium text-muted-foreground">{t('Destination')}</span>
        <ToggleGroup value={[data.mode]} onValueChange={v => { if (v[0] === 'existing' || v[0] === 'new') data.setMode(v[0]) }}>
          <Hint text={t('Import into a profile you already have')}><Toggle value="existing">{t('Existing profile')}</Toggle></Hint>
          <Hint text={t('Create a profile set up like the browser the logins came from')}>
            <Toggle value="new">{t('New matched profile')}</Toggle>
          </Hint>
        </ToggleGroup>
      </div>
      {data.mode === 'existing' ? (
        <TransferExistingPanel transfer={transfer} profiles={mergedProfiles} selectedProfileId={data.profileId}
          onSelectProfile={data.setProfileId} alignFingerprint={alignFingerprint} onAlignChange={setAlignFingerprint}
          selectedCookieCount={chosenCookieCount} importing={busy === 'import'} locked={locked}
          onImport={() => { if (!locked && data.profileId) applyToProfile(data.profileId, chosenDomains, alignFingerprint) }}
          onOpenProfile={onOpenProfile} />
      ) : (
        <TransferNewProfilePanel transfer={transfer} name={data.newName} onNameChange={data.setNewName}
          proxies={data.proxies} proxyId={data.proxyId} onProxyChange={data.setProxyId}
          selectedCookieCount={chosenCookieCount} creating={busy === 'create'} locked={locked} onCreate={handleCreate} />
      )}
    </div>
  )
}
