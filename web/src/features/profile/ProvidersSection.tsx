/* The profile's «Providers» (ADR 0011, ADR 0007, ADR 0016; docs/DESIGN.md §13):
   two clean tabs — «Tools & keys» (harnesses, custom models, secret variables)
   and «Request journal» (`JournalSection`). Subscribes to `profile:providers`
   spotlight jumps so cross-section links always open «Tools & keys». */
import { useCallback, useEffect, useState } from 'react'
import { BotIcon } from 'lucide-react'

import {
  api, errorDetail, errorKind, errorMessage, type DiscoveredHostConfig, type ExitKind, type HarnessAccountsView,
  type HarnessesView, type ProfileDetail,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { useLoad } from '~/shared/lib/use-load'
import { Badge } from '~/shared/ui/badge'
import { InlineButton } from '~/shared/ui/button'
import { FailureNote, type WayOut } from '~/shared/ui/failure-note'
import { providerDisplayForVar } from '~/shared/ui/provider-icon'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spotlight } from '~/shared/ui/spotlight'
import { Tabs, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'

import { accountsCheck, runningWayOut } from './account-words'
import { EndpointsSection } from './EndpointsSection'
import { HarnessCard } from './HarnessCard'
import { JournalSection } from './JournalSection'
import { publishHarnessesView, subscribeHarnesses, usePendingHarness } from './machine-work'
import type { Work } from './providers-work'
import { failingFor } from './reach-words'
import { toolRows } from './tool-rows'
import { useAutoUpdates } from './useAutoUpdates'
import { useExitReach } from './useExitReach'
import { useHarnessQueue } from './useHarnessQueue'
import { VariablesSection } from './VariablesSection'

/** The catalog's tools, near enough for the skeleton's shape. */
const SKELETON_ROWS = 7

export type ProvidersTab = 'tools' | 'journal'

export function ProvidersSection({
  profile, onChange, onNetwork, onSessions, onSignIn, onRestart, initialTab = 'tools', tab: controlledTab, onTabChange,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  /** Shows the machine's sessions (its processes): the way out while an agent runs. */
  onSessions?: () => void
  /** Runs a harness's login in the profile's terminal. */
  onSignIn: (login: string) => void
  /** Restarts the machine (guarded if shells/installs are active). */
  onRestart?: () => void
  initialTab?: ProvidersTab
  tab?: ProvidersTab
  onTabChange?: (next: ProvidersTab) => void
}) {
  const [innerTab, setInnerTab] = useState<ProvidersTab>(initialTab)
  const [prevInitial, setPrevInitial] = useState(initialTab)
  if (initialTab !== prevInitial) {
    setPrevInitial(initialTab)
    setInnerTab(initialTab)
  }
  const activeTab = controlledTab ?? innerTab
  const setTab = (next: ProvidersTab) => {
    setInnerTab(next)
    onTabChange?.(next)
  }

  useEffect(() => {
    const syncSpotlight = () => {
      if (peekSpotlight() === 'profile:providers') {
        setInnerTab('tools')
        onTabChange?.('tools')
      }
    }
    syncSpotlight()
    return subscribeSpotlight(syncSpotlight)
  }, [onTabChange])

  return (
    <Tabs value={activeTab} onValueChange={setTab}>
      <TabsList aria-label={t('AI Agents')}>
        <TabsTab value="tools">{t('Tools & keys')}</TabsTab>
        <TabsTab value="journal">{t('Request journal')}</TabsTab>
      </TabsList>

      <TabsPanel value="tools">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'tools' ? (
            <ProvidersToolsPanel
              profile={profile}
              onChange={onChange}
              onNetwork={onNetwork}
              onSessions={onSessions}
              onSignIn={onSignIn}
              onRestart={onRestart}
            />
          ) : null}
        </div>
      </TabsPanel>

      <TabsPanel value="journal">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'journal' ? (
            <JournalSection profileId={profile.id} running={profile.state === 'running'} onRestart={onRestart} />
          ) : null}
        </div>
      </TabsPanel>
    </Tabs>
  )
}

const NETWORK_DOWNLOAD_RE = /download of .+ failed \(exit status:\s*(?:6|7|28|35|52|56|97)\)|could not connect|connection refused|timed out|not a socks5 proxy|proxyfailed/i

function isDownloadNetworkError(error: unknown): boolean {
  if (errorKind(error) === 'offline') return true
  const combined = `${errorMessage(error)} ${errorDetail(error) ?? ''}`
  return NETWORK_DOWNLOAD_RE.test(combined)
}

function networkFailureHint(exitKind: ExitKind): string {
  if (exitKind === 'socks5' || exitKind === 'http') {
    return t('Network error — check your proxy settings (HTTP/SOCKS5 type, address, credentials) and restart the machine.')
  }
  return t('Network error — check your network exit settings and try again.')
}

function useProvidersWork({
  profileId, exitKind, onChange, onNetwork, onSessions, onView, onQueuedView,
}: {
  profileId: string
  exitKind: ExitKind
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onSessions?: () => void
  onView: (next: HarnessesView) => void
  onQueuedView: (next: HarnessesView) => void
}): Work {
  const [busy, setBusy] = useState<string | null>(null)
  const [failures, setFailures] = useState<Record<string, unknown>>({})
  const pendingHarness = usePendingHarness(profileId)
  const setPartFailure = useCallback((part: string, error: unknown) => {
    setFailures(prev => ({ ...prev, [part]: error }))
  }, [])
  const clearPartFailure = useCallback((part: string) => {
    setFailures(prev => {
      if (!(part in prev)) return prev
      const next = { ...prev }
      delete next[part]
      return next
    })
  }, [])
  const queue = useHarnessQueue({
    profileId,
    onView: onQueuedView,
    onFailure: setPartFailure,
    onClearFailure: clearPartFailure,
  })
  const effectiveBusy = busy ?? queue.activeBusy ?? (pendingHarness ? `${pendingHarness}:install` : null)

  const run = <T,>(what: string, part: string, ask: () => Promise<T>, done: (value: T) => void): Promise<boolean> => {
    setBusy(what)
    clearPartFailure(part)
    return ask()
      .then(value => { done(value); return true }, (error: unknown) => { setPartFailure(part, error); return false })
      .finally(() => setBusy(null))
  }
  return {
    busy: effectiveBusy,
    queued: queue.queued,
    failed: part => {
      if (!(part in failures)) return undefined
      const err = failures[part]
      const networkErr = isDownloadNetworkError(err)
      const wayOut: WayOut | undefined = networkErr
        ? { label: t('Network'), run: onNetwork }
        : runningWayOut(err, onSessions)
      const hint = networkErr && errorKind(err) !== 'offline' ? networkFailureHint(exitKind) : undefined
      return <FailureNote error={err} hint={hint} wayOut={wayOut} />
    },
    harness: (h, action) => {
      if (action === 'install' || action === 'remove') {
        queue.enqueue(h.id, action)
        return
      }
      if (effectiveBusy !== null) return
      void run(`${h.id}:${action}`, `${h.id}:access`, () => api.changeHarness(profileId, h.id, action), onView)
    },
    key: (part, provider, key) => run(part, part, () => api.setProviderKey(profileId, provider, key), onView),
    preset: (p, on) => {
      void run(`${p.id}:telemetry`, `${p.id}:telemetry`,
        () => api.changePresets(profileId, [{ kind: 'set', preset: p.id, on }]), onChange)
    },
    change: (part, ask) => run(part, part, ask, onView),
  }
}

/** Loads who is signed in for a running profile, resetting cleanly whenever
 *  `profileId` or `running` changes and exposing a retry handler. */
function useHarnessAccounts(profileId: string, running: boolean) {
  const key = `${profileId}:${running}`
  const [loaded, setLoaded] = useState<{ key: string; value: HarnessAccountsView } | null>(null)
  const [failed, setFailed] = useState<{ key: string; error: unknown } | null>(null)
  const [retrySeq, setRetrySeq] = useState(0)

  useEffect(() => {
    if (!running) return
    let live = true
    api.harnessAccounts(profileId).then(
      found => { if (live) { setLoaded({ key, value: found }); setFailed(null) } },
      e => { if (live) setFailed({ key, error: e }) },
    )
    return () => { live = false }
  }, [profileId, running, key, retrySeq])

  const value = loaded?.key === key ? loaded.value : null
  const failure = failed?.key === key ? failed.error : null
  const setAccounts = useCallback((next: HarnessAccountsView) => {
    setLoaded({ key, value: next })
    setFailed(null)
  }, [key])
  const retry = useCallback(() => {
    setFailed(null)
    setRetrySeq(n => n + 1)
  }, [])
  return {
    check: accountsCheck(value, failure !== null, running),
    failure,
    setAccounts,
    retry,
  }
}

/** Silently discovers local host configs once on mount (read-only, ignored on error). */
function useDiscoveredHostConfigs(): readonly DiscoveredHostConfig[] {
  const [items, setItems] = useState<readonly DiscoveredHostConfig[]>([])
  useEffect(() => {
    let live = true
    api.discoverHostProviderConfigs().then(
      found => { if (live) setItems(found) },
      () => { /* Background discovery stays silent when unavailable. */ },
    )
    return () => { live = false }
  }, [])
  return items
}

function normalizeEndpointUrl(url: string): string {
  return url.trim().replace(/\/+$/, '').toLowerCase()
}

/** Returns discovered host configs for `harnessId` that are NOT already stored in `view`. */
function unimportedHostConfigsForHarness(
  harnessId: string,
  view: HarnessesView,
  discovered: readonly DiscoveredHostConfig[],
): DiscoveredHostConfig[] {
  const configuredProviders = new Set(view.providers.filter(p => p.hasKey).map(p => p.id.toLowerCase()))
  const configuredTitles = new Set(view.providers.filter(p => p.hasKey).map(p => p.title.toLowerCase()))
  const savedVars = new Set(view.variables.map(v => v.toUpperCase()))
  const savedUrls = new Set(view.endpoints.map(ep => normalizeEndpointUrl(ep.url)))
  const savedNames = new Set(view.endpoints.map(ep => ep.name.trim().toLowerCase()))

  return discovered.filter(item => {
    if (item.harness !== harnessId) return false
    const slug = item.id.split(':').pop()?.trim().toLowerCase() ?? ''
    if (item.hints.some(hint => savedVars.has(hint.trim().toUpperCase()))) return false
    if (item.destination === 'secret-variable' && savedVars.has(item.label.trim().toUpperCase())) return false
    if (item.baseUrl && savedUrls.has(normalizeEndpointUrl(item.baseUrl))) return false
    if (item.kind || item.destination === 'own-model') {
      const candidates = [item.id.replace(':', '-'), slug, item.label].map(s => s.trim().toLowerCase()).filter(Boolean)
      if (candidates.some(name => savedNames.has(name))) return false
    }
    if (item.destination === 'provider-key' || (!item.kind && !item.baseUrl)) {
      const hintIcons = item.hints.map(hint => providerDisplayForVar(hint).iconId).filter(id => id !== 'custom')
      if (
        configuredProviders.has(slug)
        || configuredTitles.has(item.label.trim().toLowerCase())
        || hintIcons.some(id => configuredProviders.has(id))
      ) {
        return false
      }
    }
    return true
  })
}

function ProvidersToolsPanel({ profile, onChange, onNetwork, onSessions, onSignIn, onRestart }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onSessions?: () => void
  onSignIn: (login: string) => void
  onRestart?: () => void
}) {
  const { state, reload } = useLoad(() => api.harnesses(profile.id), profile.id)
  const [view, setView] = useState<{ id: string; value: HarnessesView } | null>(null)
  const accounts = useHarnessAccounts(profile.id, profile.state === 'running')
  const discoveredHostConfigs = useDiscoveredHostConfigs()
  const shown = view?.id === profile.id ? view.value : (state.status === 'ready' ? state.value : null)
  const applyProfileView = useCallback((next: HarnessesView) => setView({ id: profile.id, value: next }), [profile.id])
  const publishProfileView = useCallback((next: HarnessesView) => {
    setView({ id: profile.id, value: next })
    publishHarnessesView(profile.id, next)
  }, [profile.id])
  const work = useProvidersWork({
    profileId: profile.id, exitKind: profile.exit, onChange, onNetwork, onSessions,
    onView: publishProfileView, onQueuedView: applyProfileView,
  })
  const { reach } = useExitReach(profile.id)
  useAutoUpdates(profile.id, applyProfileView)
  useEffect(() => subscribeHarnesses(profile.id, applyProfileView), [profile.id, applyProfileView])

  const installedCount = shown ? shown.harnesses.filter(h => h.installed !== null).length : 0

  return (
    <>
      <Spotlight target="profile:providers">
        <SettingsSection title={t('AI Agents')} icon={<BotIcon aria-hidden />}
          titleAction={installedCount > 0 ? (
            <Badge size="sm" variant="quiet" className="ms-1 tabular-nums">
              {tn(installedCount, { one: '{n} installed', other: '{n} installed' })}
            </Badge>
          ) : undefined}>
          {!shown && state.status === 'loading' ? (
            <SettingsRowsSkeleton rows={SKELETON_ROWS} description control="actions" label={t('Loading AI Agents')} />
          ) : null}
          {!shown && state.status === 'error' ? (
            <div className="flex items-center gap-3 px-3 py-3 text-xs sm:px-4">
              <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
              <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
            </div>
          ) : null}
          {accounts.failure ? (
            <div className="px-3 py-2 text-xs sm:px-4">
              <FailureNote error={accounts.failure} wayOut={runningWayOut(accounts.failure, onSessions)} />
            </div>
          ) : null}
          {shown ? toolRows(shown.harnesses, profile.privacy.presets, shown).map(row => (
            <HarnessCard key={row.id} row={row} view={shown} work={work} profileId={profile.id}
              browserCap={profile.browserCap}
              accounts={accounts.check} onAccounts={accounts.setAccounts} onRetryAccounts={accounts.retry}
              onSignIn={onSignIn}
              onNetwork={onNetwork} onSessions={onSessions} onProfileChange={onChange} onRestart={onRestart}
              detectedHostConfigs={row.harness.signsIn && row.harness.providers.length > 0
                ? []
                : unimportedHostConfigsForHarness(row.id, shown, discoveredHostConfigs)}
              closed={failingFor(reach, row.id)[0]?.host} />
          )) : null}
        </SettingsSection>
      </Spotlight>
      {shown ? (
        <EndpointsSection profileId={profile.id} view={shown} work={work} onAdded={publishProfileView}
          blocked={profile.privacy.blocked.map(b => b.name)} />
      ) : null}
      {shown ? <VariablesSection profileId={profile.id} view={shown} work={work} /> : null}
    </>
  )
}
