/* One machine row in the Home Overview card: custom bare SVG glyph + status
   dot, name, optional folder & capped tags, aligned right columns for exit/
   status, installed agents, and quick start/stop + «⋯» menu. */
import type { MouseEvent } from 'react'
import { PlayIcon, PinIcon, SquareIcon, TriangleAlertIcon, XIcon } from 'lucide-react'

import { useEndingGuard, useMachine } from '~/features/profile'
import type { Glance, ProfileFolder, ProfileSummary } from '~/shared/api'
import { Flag } from '~/shared/ui/flag'
import { t, tn } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { exitDownWords } from '~/shared/network-words'
import { autoStopNoticeText, countryName, stateHint, stateTone, stateWord } from '~/shared/profile-words'
import { dismissStopNotice, useStopNoticeDismissed } from '~/shared/stop-notice-store'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton } from '~/shared/ui/button'
import { CheckboxMark } from '~/shared/ui/checkbox'
import { Dot } from '~/shared/ui/dot'
import { FolderTag } from '~/shared/ui/folder-tag'
import { HarnessIcon } from '~/shared/ui/harness-icon'
import { OpenRow } from '~/shared/ui/list-row'
import { ProfileGlyph } from '~/shared/ui/profile-glyph'
import { RestartIcon } from '~/shared/ui/restart-icon'
import { SecretText } from '~/shared/ui/secret-text'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { SEP } from '~/shared/ui/summary-row'
import { VisibleText } from '~/shared/ui/visible-text'

import { RowFolderMenu } from './OverviewFolders'
import {
  type MachineNote, type Open,
  lastActiveWords, machineNotes,
} from './overview-stats'
import type { ExitAddresses } from './useExitAddress'
import { FullText, Hint } from '~/shared/ui/hint'
import { visibleText } from '~/shared/lib/hidden-chars'

/** Maximum tag pills rendered inline on an overview machine row before collapsing to `+N`. */
const MAX_ROW_TAGS = 2
/** Maximum agent icons shown directly in the fixed-width Agents column before collapsing to 2 + `+N`. */
const MAX_ROW_AGENTS = 3
const COLLAPSED_ROW_AGENTS = 2

export function MachineRow({
  profile: p,
  folder,
  folders,
  glance,
  loaded,
  address,
  now,
  pinned = false,
  bulkMode = false,
  bulkSelected = false,
  onRowClick,
  onSelectMultiple,
  onTogglePin,
  onRename,
  onOpen,
  onClone,
  onCreateFolder,
  onEditAppearance,
  onDelete,
}: {
  profile: ProfileSummary
  folder: ProfileFolder | undefined
  folders: ProfileFolder[]
  glance: Glance | undefined
  loaded: boolean
  address: ExitAddresses[string] | undefined
  now: number
  pinned?: boolean
  bulkMode?: boolean
  bulkSelected?: boolean
  onRowClick?: (event: MouseEvent<HTMLButtonElement>) => boolean
  onSelectMultiple?: () => void
  onTogglePin?: () => void
  onRename?: () => void
  onOpen: Open
  onClone?: () => void
  onCreateFolder: () => void
  onEditAppearance: (anchor: HTMLElement | null) => void
  onDelete?: () => void
}) {
  const running = p.state === 'running'
  const stopNoticeDismissed = useStopNoticeDismissed(p.id)
  const notes = machineNotes(p, glance).filter(n => n.kind !== 'autoStopped' || !stopNoticeDismissed)
  return (
    <OpenRow
      label={p.name}
      selected={bulkSelected}
      onOpen={e => {
        if (onRowClick?.(e)) return
        onOpen(p.id)
      }}
    >
      <div className="flex min-h-7 items-center gap-4">
        <span data-slot="machine-identity" className="flex min-w-0 flex-1 items-center gap-2 overflow-hidden">
          {bulkMode ? <CheckboxMark checked={bulkSelected} /> : null}
          <span className="relative flex shrink-0">
            <ProfileGlyph icon={p.icon} color={p.color} className="size-4 text-muted-foreground" />
            <Dot tone={stateTone(p.state, p.exitDown, p.imageOlder)} hint={stateHint(p.state, p.exitDown, p.imageOlder, p)}
              className="absolute -right-0.5 -bottom-0.5" />
          </span>
          <span className={cn('min-w-16 truncate font-medium', !running && 'text-muted-foreground')}>
            <VisibleText text={p.name} />
          </span>
          {pinned ? (
            <Hint text={t('Pinned: kept at the top of the list')}>
              <span aria-label={t('Pinned')} className="flex shrink-0 items-center text-muted-foreground">
                <PinIcon aria-hidden className="size-3" />
              </span>
            </Hint>
          ) : null}
          {folder ? <FolderTag name={folder.name} color={folder.color} /> : null}
          {p.tags && p.tags.length > 0 ? (
            <span className="flex min-w-0 items-center gap-1 overflow-hidden narrow:hidden">
              {p.tags.slice(0, MAX_ROW_TAGS).map(tag => (
                <Badge key={tag} variant="secondary" size="sm" className="max-w-20 font-normal text-muted-foreground">
                  <FullText text={tag} />
                </Badge>
              ))}
              {p.tags.length > MAX_ROW_TAGS ? (
                <Hint text={visibleText(p.tags.slice(MAX_ROW_TAGS).join(', '))}>
                  <Badge variant="quiet" size="sm" className="tabular-nums">+{p.tags.length - MAX_ROW_TAGS}</Badge>
                </Hint>
              ) : null}
            </span>
          ) : null}
        </span>
        <span className="flex shrink-0 items-center gap-4 text-xs text-muted-foreground tabular-nums">
          <span data-slot="machine-exit" className="flex w-44 min-w-0 shrink-0 items-center justify-end gap-1.5 overflow-hidden narrow:w-32">
            {running ? <Where profile={p} address={address} /> : (
              <span className="min-w-0 truncate">{[stateWord(p.state, p), loaded ? lastActiveWords(glance, now) : null].filter(Boolean).join(SEP)}</span>
            )}
          </span>
          <span data-slot="machine-agents" className="flex w-16 shrink-0 items-center justify-end gap-1 overflow-hidden">
            <RowAgents harnesses={p.agentsEnabled !== false ? glance?.harnesses : undefined} loaded={loaded} />
          </span>
          <span className="flex shrink-0 items-center gap-0.5">
            <RowPowerButton profile={p} />
            <RowFolderMenu
              profile={p} folders={folders} pinned={pinned}
              onSelectMultiple={onSelectMultiple} onTogglePin={onTogglePin} onRename={onRename}
              onClone={onClone} onCreateFolder={onCreateFolder} onEditAppearance={onEditAppearance} onDelete={onDelete}
            />
          </span>
        </span>
      </div>
      {notes.map(note => <NoteLine key={note.kind} note={note} profile={p} onOpen={onOpen} />)}
    </OpenRow>
  )
}

/** Quick start/stop button at the trailing end of a machine row. */
function RowPowerButton({ profile: p }: { profile: ProfileSummary }) {
  const machine = useMachine(p.id, p.state)
  const guard = useEndingGuard(p.id, machine.act, machine.restart)
  const running = p.state === 'running'
  const busy = machine.view.busy
  return (
    <>
      {guard.dialog}
      <IconButton
        label={running ? t('Stop') : t('Start')}
        hint={running ? t('Turn this machine off') : t('Turn this machine on')}
        disabled={busy}
        onClick={running ? guard.stop : machine.act}
      >
        {busy ? <Spinner size="xs" /> : running ? <SquareIcon aria-hidden /> : <PlayIcon aria-hidden />}
      </IconButton>
    </>
  )
}

/** Compact installed-agents cell: up to 3 icons directly, or 2 icons + `+N` badge when > 3. */
function RowAgents({ harnesses, loaded }: { harnesses: Glance['harnesses'] | undefined; loaded: boolean }) {
  if (!loaded) return <Skeleton className="h-3.5 w-12" />
  if (!harnesses || harnesses.length === 0) return null
  const overflow = harnesses.length > MAX_ROW_AGENTS ? harnesses.length - COLLAPSED_ROW_AGENTS : 0
  const shown = overflow > 0 ? harnesses.slice(0, COLLAPSED_ROW_AGENTS) : harnesses
  return (
    <>
      {shown.map(h => (
        <Hint key={h.id} text={t('{name} is installed', { name: h.title })}>
          <span className="flex shrink-0"><HarnessIcon id={h.id} title={h.title} className="size-3.5 shrink-0" /></span>
        </Hint>
      ))}
      {overflow > 0 ? (
        <Hint text={harnesses.slice(COLLAPSED_ROW_AGENTS).map(h => h.title).join(', ')}>
          <Badge variant="quiet" size="sm" className="tabular-nums">+{overflow}</Badge>
        </Hint>
      ) : null}
    </>
  )
}

/** «United Kingdom · •••.•••»: the exit's country and its address, hidden. */
function Where({ profile: p, address }: { profile: ProfileSummary; address: ExitAddresses[string] | undefined }) {
  if (p.exit === 'none') {
    return <Hint text={t('No internet: this profile\'s exit is set to Offline')}><span className="min-w-0 truncate">{t('Offline')}</span></Hint>
  }
  if (address === undefined) return <Skeleton className="h-3 w-32" />
  return (
    <>
      <Hint text={address?.country ? t('The country sites see this machine in') : t('Could not find where the exit comes out')}>
        <span className="min-w-0 truncate">
          <Flag code={address?.country} className="me-1.5 align-[-2px]" />
          {address?.country ? countryName(address.country) : t('Not found')}
        </span>
      </Hint>
      {address?.ip ? (
        <span className="max-w-20 min-w-0 overflow-hidden narrow:hidden">
          <SecretText text={address.ip} showLabel={t('Show the address')} />
        </span>
      ) : null}
    </>
  )
}

function noteWords(note: MachineNote): string {
  switch (note.kind) {
    case 'behind': return t('Machine update available')
    case 'updates': return tn(note.count, { one: '{n} AI agent update', other: '{n} AI agent updates' })
    case 'autoStopped': return autoStopNoticeText(note.reason, note.batteryPercent)
    case 'exitDown': return exitDownWords(note.why)
    case 'leak': return t('The privacy check found this computer')
  }
}

function NoteLine({ note, profile: p, onOpen }: { note: MachineNote; profile: ProfileSummary; onOpen: Open }) {
  return (
    <div
      data-auto-stop-notice={note.kind === 'autoStopped' ? '' : undefined}
      className="flex min-h-7 items-center gap-2 ps-4 text-xs text-foreground"
    >
      <TriangleAlertIcon aria-hidden className={cn('size-3.5 shrink-0', note.kind === 'leak' ? 'text-destructive' : 'text-warning')} />
      <span className="min-w-0 flex-1">{noteWords(note)}</span>
      {note.kind === 'behind' || note.kind === 'autoStopped' ? (
        <span className="flex shrink-0 items-center gap-1">
          <MachineAction profile={p} restart={note.kind === 'behind'} reason={note.kind === 'autoStopped' ? note.reason : undefined} />
          {note.kind === 'autoStopped' ? (
            <IconButton
              size="icon-xs"
              label={t('Dismiss notice')}
              hint={t('Hide this notice')}
              onClick={() => dismissStopNotice(p.id)}
            >
              <XIcon aria-hidden />
            </IconButton>
          ) : null}
        </span>
      ) : (
        <Hint text={note.kind === 'exitDown' ? t('Open network settings to fix or change the exit')
          : note.kind === 'updates' ? t('Open AI agents to install the updates') : t('Open the profile to see what the check found')}>
          <Button size="xs" variant="outline"
            onClick={() => onOpen(p.id, note.kind === 'updates' ? 'providers' : note.kind === 'exitDown' ? 'network' : 'overview')}>
            {note.kind === 'exitDown' ? t('Network') : t('Open')}
          </Button>
        </Hint>
      )}
    </div>
  )
}

/** «Restart» onto the current image or «Start» after an automatic stop,
 *  through the machine's own flow (asking first when something would end). */
function MachineAction({ profile: p, restart, reason }: { profile: ProfileSummary; restart: boolean; reason?: 'idle' | 'lowBattery' }) {
  const machine = useMachine(p.id, p.state)
  const guard = useEndingGuard(p.id, machine.act, machine.restart)
  const busy = machine.view.busy
  const startHint = reason === 'lowBattery'
    ? t('It was stopped due to low battery; start it again')
    : t('It was stopped for being unused; start it again')
  return (
    <>
      {guard.dialog}
      <Hint wrap text={restart ? t('Restart onto the newer machine version; asks first if work would end') : startHint}>
        {restart ? (
          <Button size="xs" variant="outline" disabled={busy} onClick={guard.restart}>
            {busy ? <Spinner /> : <RestartIcon aria-hidden />}
            {t('Restart')}
          </Button>
        ) : <StartButton size="xs" variant="outline" busy={busy} disabled={busy} onClick={machine.act} />}
      </Hint>
    </>
  )
}
