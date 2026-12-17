/* The profile's Overview: one card that sums it up, a row per thing (the
   machine metrics without duplicate power buttons, Connect for developer and
   Clean Linux profiles, where it is online, what was kept from leaving today,
   the providers, the projects, notes & tags, the privacy check). */
import { useEffect, useState } from 'react'
import {
  BoxIcon, BotIcon, FolderSyncIcon, MapPinIcon, PlugIcon, RefreshCwIcon, ShieldIcon,
} from 'lucide-react'

import { api, type BlockedCount, type ExitAddress, type HarnessesView, type ProfileDetail } from '~/shared/api'
import { hasFlag } from '~/shared/flag-svgs'
import { Flag } from '~/shared/ui/flag'
import { t } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { subscribeHarnesses, usePendingHarness } from '~/shared/machine-work'
import { useUsage } from '~/shared/lib/use-usage'
import { isAgentsEnabled, showsProjectsAndConnect } from '~/shared/profile-modes'
import { useProfileSummary } from '~/shared/profiles-store'
import { stateHint, stateTone } from '~/shared/profile-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { SecretText } from '~/shared/ui/secret-text'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Spotlight } from '~/shared/ui/spotlight'
import { SummaryRow } from '~/shared/ui/summary-row'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'

import { ConnectEditorDialog } from './ConnectEditorDialog'
import { NotesTagsRow } from './NotesTagsRow'
import { ReadyCheckRow } from './ReadyCheckRow'
import {
  SEP, addressWords, blockedWords, machineFacts, projectsWords, providersWords, todayStart,
} from './overview-words'
import { useDiskUse } from './useDiskUse'
import { machineWord } from './machine-flow'
import { useMachine } from './useMachine'
import { useProjects } from './useProjects'
import { Hint } from '~/shared/ui/hint'

export function OverviewSection({ profile, onChange, onOpenProviders, onNetwork, onRestart }: {
  profile: ProfileDetail
  onChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
  onNetwork?: () => void
  onRestart?: () => void
}) {
  const { view } = useMachine(profile.id, profile.state)
  const running = view.shown === 'running'
  const agentsEnabled = isAgentsEnabled(profile)
  const showProjectsAndConnect = showsProjectsAndConnect(profile)
  return (
    <SettingsSection>
      <MachineRow profile={profile} view={view} />
      {showProjectsAndConnect ? (
        <ConnectRow profile={profile} onChange={onChange} onOpenProviders={onOpenProviders} />
      ) : null}
      <AddressRow profile={profile} running={running} onRestart={onRestart} />
      <BlockedRow id={profile.id} />
      {agentsEnabled ? <ProvidersRow id={profile.id} running={running} /> : null}
      {showProjectsAndConnect ? <ProjectsRow id={profile.id} /> : null}
      <NotesTagsRow profile={profile} onChange={onChange} />
      <ReadyCheckRow profile={profile} running={running} onNetwork={onNetwork} />
    </SettingsSection>
  )
}

/** One-click entry point to the guided «Connect external app» dialog. */
function ConnectRow({ profile, onChange, onOpenProviders }: {
  profile: ProfileDetail
  onChange?: (p: ProfileDetail) => void
  onOpenProviders?: () => void
}) {
  const [dialogOpen, setDialogOpen] = useState(false)
  const enabled = profile.sshConfigEnabled
  const alias = profile.sshAlias || `anclav-${profile.id}`
  return (
    <>
      <Spotlight target="profile:connect" variant="row">
        <SummaryRow icon={<PlugIcon />} title={t('Connect')} summary=""
          after={
            <span className={enabled ? 'font-mono text-foreground/80 select-text' : 'font-mono text-muted-foreground'}>
              {alias}
            </span>
          }
          hint={t('For Cursor, Zed, OpenCode, Claude Desktop (+11 more)')}
          control={(
            <Button size="xs" variant="outline" onClick={() => setDialogOpen(true)}>
              <PlugIcon aria-hidden />
              {t('Connect…')}
            </Button>
          )} />
      </Spotlight>
      <ConnectEditorDialog
        profile={profile}
        open={dialogOpen}
        onClose={() => setDialogOpen(false)}
        onProfileChange={onChange}
        onOpenProviders={onOpenProviders}
      />
    </>
  )
}

function MachineRow({ profile: p, view }: {
  profile: ProfileDetail
  view: ReturnType<typeof useMachine>['view']
}) {
  const use = useUsage()?.machines[p.id]
  const state = machineWord(view, p)
  const running = view.shown === 'running'
  const disk = useDiskUse(p.id, running)
  return (
    <SummaryRow icon={<BoxIcon />} title={t('Machine')}
      dot={<Dot tone={stateTone(view.shown, p.exitDown)} hint={stateHint(view.shown, p.exitDown, p.imageOlder, p)} />}
      summary={running && !use ? null : [state, ...machineFacts(running ? use : undefined, disk)].join(SEP)} />
  )
}

/** Where the running machine's exit is, asked of it once per run (it answers
 *  with what it found as it started); `undefined` while that comes. */
function useExitAddress(id: string, asking: boolean) {
  const [found, setFound] = useState<{ id: string; address: ExitAddress | null } | null>(null)
  useEffect(() => {
    if (!asking) return
    let live = true
    api.exitAddress(id, false).then(
      address => { if (live) setFound({ id, address }) },
      () => { if (live) setFound({ id, address: {} }) },
    )
    return () => {
      live = false
      setFound(null)
    }
  }, [id, asking])
  return { address: found?.id === id ? found.address : undefined, set: (address: ExitAddress | null) => setFound({ id, address }) }
}

/** Asked of the running machine, so through the exit it started with: a
 *  changed one shows here only after a restart, and the row says so. */
function AddressRow({ profile, running, onRestart }: {
  profile: ProfileDetail
  running: boolean
  onRestart?: () => void
}) {
  const changed = running && profile.exitChanged
  const none = profile.exitView.kind === 'none' && !changed
  const isTor = running && !changed && profile.exitView.kind === 'tor'
  const { address, set } = useExitAddress(profile.id, running && !none)
  const [checking, setChecking] = useState(false)
  const [rotating, setRotating] = useState(false)
  const again = () => {
    setChecking(true)
    api.exitAddress(profile.id, true)
      .then(set, (e: unknown) => showError(e))
      .finally(() => setChecking(false))
  }
  const newCircuit = () => {
    setRotating(true)
    api.newTorCircuit(profile.id)
      .then(() => api.exitAddress(profile.id, true))
      .then(next => {
        set(next)
        showToast(t('New Tor circuit ready'), 'success')
      }, (e: unknown) => showError(e))
      .finally(() => setRotating(false))
  }
  const found = address ? addressWords(address) : null
  const summary = none ? t('Offline')
    : !running ? t('Found out when the machine starts')
      : address === undefined || checking || rotating ? null
        : address === null ? t('Not found') : found?.summary ?? null
  return (
    <SummaryRow icon={running && !none && hasFlag(address?.country) ? <Flag code={address?.country} /> : <MapPinIcon />}
      title={t('Where you are online')} summary={summary}
      after={running && !none && !checking && !rotating ? addressAfter(address, found?.ip) : null}
      hint={changed ? (
        <span className="flex flex-wrap items-center gap-x-2">
          <span>{t('The exit was changed after the start: this is the address of the one it started with.')}</span>
          {onRestart ? <InlineButton onClick={onRestart}>{t('Restart now')}</InlineButton> : null}
        </span>
      ) : t('What sites see: the machine\'s exit address.')}
      control={
        <div className="flex items-center gap-1.5">
          {isTor ? (
            <Hint wrap text={t('Take a new route through Tor; sites see a different address')}>
              <Button size="xs" variant="outline" disabled={checking || rotating} onClick={newCircuit}>
                {rotating ? <Spinner /> : <RefreshCwIcon aria-hidden />}
                {t('New Tor circuit')}
              </Button>
            </Hint>
          ) : null}
          <Hint wrap text={!running || none ? t('Start the machine with a network exit first') : t('Ask again which address sites see')}>
            <Button size="xs" variant="outline" disabled={!running || none || checking || rotating} onClick={again}>
              {checking ? <Spinner /> : null}
              {t('Check now')}
            </Button>
          </Hint>
        </div>
      } />
  )
}

/** The address, kept hidden; or, when it is not known, what happened to copy. */
function addressAfter(address: ExitAddress | null | undefined, ip: string | undefined) {
  if (ip) return <SecretText text={ip} showLabel={t('Show the address')} />
  const detail = address?.detail
  if (!detail) return null
  return (
    <InlineButton onClick={() => { void navigator.clipboard.writeText(detail) }}>
      {t('Copy details')}
    </InlineButton>
  )
}

/** What the presets and the profile's own list refused since midnight here,
 *  read again whenever the connection log changed (asks during a read make one
 *  more read after it). */
function useBlockedToday(id: string): BlockedCount | null {
  const [value, setValue] = useState<{ id: string; blocked: BlockedCount } | null>(null)
  useEffect(() => {
    let live = true
    let reading = false
    let again = false
    const read = () => {
      if (reading) {
        again = true
        return
      }
      reading = true
      api.blockedSince(id, todayStart(new Date()))
        .then(blocked => { if (live) setValue({ id, blocked }) }, () => { /* the next change retries */ })
        .finally(() => {
          reading = false
          if (again && live) {
            again = false
            read()
          }
        })
    }
    read()
    const stop = api.onConnections(changed => { if (changed === id) read() })
    return () => {
      live = false
      stop()
    }
  }, [id])
  return value?.id === id ? value.blocked : null
}

function BlockedRow({ id }: { id: string }) {
  const blocked = useBlockedToday(id)
  return (
    <SummaryRow icon={<ShieldIcon />} title={t('Protection')}
      summary={blocked ? blockedWords(blocked) : null}
      hint={t('Requests kept from leaving the machine.')} />
  )
}

function ProvidersRow({ id, running }: { id: string; running: boolean }) {
  const harnesses = useLoad(() => api.harnesses(id), id)
  const [live, setLive] = useState<{ id: string; view: HarnessesView } | null>(null)
  useEffect(() => subscribeHarnesses(id, view => setLive({ id, view })), [id])
  const pendingHarness = usePendingHarness(id)
  const profileSummary = useProfileSummary(id)
  // Only a running machine can tell who signed in.
  const signIns = useLoad(
    () => (running ? api.harnessAccounts(id) : Promise.resolve({ stopped: true, accounts: [], unreadable: [] })),
    `${id}:${running}`,
  )
  const view = live?.id === id ? live.view : harnesses.state.status === 'ready' ? harnesses.state.value : null
  const installed = view ? view.harnesses.filter(h => h.installed !== null) : null
  const signedIn = signIns.state.status === 'ready' ? signIns.state.value.accounts.map(a => a.id) : []
  const activeInstallId = pendingHarness ?? profileSummary?.install?.package ?? null
  const activeTitle = activeInstallId
    ? (view?.harnesses.find(h => h.id === activeInstallId)?.title ?? activeInstallId)
    : null
  const baseSummary = !view && harnesses.state.status === 'error' ? harnesses.state.message
    : installed ? providersWords(installed.length, installed.filter(h => signedIn.includes(h.id)).map(h => h.title))
      : null
  const summary = activeTitle && (!installed || installed.length === 0) ? '' : baseSummary
  const after = activeTitle ? (
    <span className="inline-flex items-center gap-1.5">
      <Spinner size="xs" />
      <span>{t('Installing {harnesses}…', { harnesses: activeTitle })}</span>
    </span>
  ) : null
  return <SummaryRow icon={<BotIcon />} title={t('AI Agents')} summary={summary} after={after} />
}

function ProjectsRow({ id }: { id: string }) {
  const { projects, state } = useProjects(id)
  const summary = projects ? projectsWords(projects) : state.status === 'error' ? state.message : null
  return <SummaryRow icon={<FolderSyncIcon />} title={t('Projects')} summary={summary} />
}
