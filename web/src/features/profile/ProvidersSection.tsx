/* The profile's «Providers» (ADR 0011, ADR 0007, ADR 0016; docs/DESIGN.md §13):
   two clean tabs — «Tools & keys» (harnesses, custom models, secret variables)
   and «Request journal» (`JournalSection`). Subscribes to `profile:providers`
   spotlight jumps so cross-section links always open «Tools & keys». */
import { useCallback, useEffect, useState } from 'react'
import { BotIcon, DownloadIcon, PlugIcon } from 'lucide-react'

import {
  api, errorDetail, errorKind, errorMessage, type ExitKind, type HarnessAccount, type HarnessesView,
  type ProfileDetail,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { useLoad } from '~/shared/lib/use-load'
import { Badge } from '~/shared/ui/badge'
import { Button, InlineButton } from '~/shared/ui/button'
import { FailureNote, type WayOut } from '~/shared/ui/failure-note'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spotlight } from '~/shared/ui/spotlight'
import { Tabs, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'

import { ConnectEditorDialog } from './ConnectEditorDialog'
import { EndpointsSection } from './EndpointsSection'
import { HarnessCard } from './HarnessCard'
import { ImportHostConfigsDialog } from './ImportHostConfigsDialog'
import { JournalSection } from './JournalSection'
import { subscribeHarnesses, usePendingHarness } from './machine-work'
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
  profile, onChange, onNetwork, onSignIn, onRestart, initialTab = 'tools', tab: controlledTab, onTabChange,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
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
  profileId, exitKind, onChange, onNetwork, onView,
}: {
  profileId: string
  exitKind: ExitKind
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onView: (next: HarnessesView) => void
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
    onView,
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
        : undefined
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

function ProvidersToolsPanel({ profile, onChange, onNetwork, onSignIn, onRestart }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  onNetwork: () => void
  onSignIn: (login: string) => void
  onRestart?: () => void
}) {
  const { state, reload } = useLoad(() => api.harnesses(profile.id), profile.id)
  const [view, setView] = useState<{ id: string; value: HarnessesView } | null>(null)
  const [accounts, setAccounts] = useState<HarnessAccount[] | null>(null)
  const [importing, setImporting] = useState(false)
  const [connectOpen, setConnectOpen] = useState(false)
  const shown = view?.id === profile.id ? view.value : (state.status === 'ready' ? state.value : null)
  const setProfileView = useCallback((next: HarnessesView) => setView({ id: profile.id, value: next }), [profile.id])
  const work = useProvidersWork({
    profileId: profile.id, exitKind: profile.exit, onChange, onNetwork, onView: setProfileView,
  })
  const { reach } = useExitReach(profile.id)
  useAutoUpdates(profile.id, setProfileView)
  useEffect(() => subscribeHarnesses(profile.id, setProfileView), [profile.id, setProfileView])

  // Who is signed in: asked each time the tab is shown (back from the terminal
  // where a login ran, too); never on a timer.
  useEffect(() => {
    let live = true
    api.harnessAccounts(profile.id).then(found => { if (live) setAccounts(found) }, () => {})
    return () => { live = false }
  }, [profile.id])

  const installedCount = shown ? shown.harnesses.filter(h => h.installed !== null).length : 0

  return (
    <>
      <Spotlight target="profile:providers">
        <SettingsSection title={t('AI Agents')} icon={<BotIcon aria-hidden />}
          titleAction={installedCount > 0 ? (
            <Badge size="sm" variant="quiet" className="ms-1 tabular-nums">
              {tn(installedCount, { one: '{n} installed', other: '{n} installed' })}
            </Badge>
          ) : undefined}
          headerAction={(
            <div className="flex flex-wrap items-center gap-1.5">
              <Button size="xs" variant="outline" onClick={() => setConnectOpen(true)}>
                <PlugIcon aria-hidden />
                {t('Connect')}
              </Button>
              {shown ? (
                <Button size="xs" variant="outline" onClick={() => setImporting(true)}>
                  <DownloadIcon aria-hidden />
                  {t('Import from this computer…')}
                </Button>
              ) : null}
            </div>
          )}>
          {!shown && state.status === 'loading' ? (
            <div className="px-3 py-2 sm:px-4">
              <RowsSkeleton rows={SKELETON_ROWS} size="picker" label={t('Loading AI Agents')} />
            </div>
          ) : null}
          {!shown && state.status === 'error' ? (
            <div className="flex items-center gap-3 px-3 py-3 text-xs sm:px-4">
              <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
              <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
            </div>
          ) : null}
          {shown ? toolRows(shown.harnesses, profile.privacy.presets, shown).map(row => (
            <HarnessCard key={row.id} row={row} view={shown} work={work} profileId={profile.id}
              browserCap={profile.browserCap}
              accounts={accounts} onAccounts={setAccounts} onSignIn={onSignIn}
              onNetwork={onNetwork} onProfileChange={onChange} onRestart={onRestart}
              closed={failingFor(reach, row.id)[0]?.host} />
          )) : null}
        </SettingsSection>
      </Spotlight>
      <ConnectEditorDialog
        profile={profile}
        open={connectOpen}
        onClose={() => setConnectOpen(false)}
        onProfileChange={onChange}
      />
      {importing ? (
        <ImportHostConfigsDialog profileId={profile.id} open={importing} onClose={() => setImporting(false)}
          onImported={setProfileView} />
      ) : null}
      {shown ? (
        <EndpointsSection profileId={profile.id} view={shown} work={work} onAdded={setProfileView}
          blocked={profile.privacy.blocked.map(b => b.name)} />
      ) : null}
      {shown ? <VariablesSection profileId={profile.id} view={shown} work={work} /> : null}
    </>
  )
}
