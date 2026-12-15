/* T3 Code-style host pressure alert for the sidebar footer and folded rail.
   Hidden while host RAM, CPU, and disk are calm or dismissed; surfaces a
   compact warning row (expanded) or badged rail icon (folded) whose popover
   explains the pressure, lists top 3 heaviest running profiles with 1-click
   Stop, and offers 3 dismissal horizons. */
import { useEffect, useRef, useState } from 'react'
import { AlertTriangleIcon, XIcon } from 'lucide-react'

import { api, type HeavyMachine, type HostPressure, type PressureKind, type ProfileState } from '~/shared/api'
import { useHostPressure, type DismissMode } from '~/shared/host-pressure'
import { t } from '~/shared/i18n'
import { bytesWord } from '~/shared/profile-words'
import { useProfiles } from '~/shared/profiles-store'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Popover, PopoverPopup, PopoverTitle, PopoverTrigger } from '~/shared/ui/popover'
import { SidebarMenuButton } from '~/shared/ui/sidebar'
import { Spinner } from '~/shared/ui/spinner'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { VisibleText } from '~/shared/ui/visible-text'

function pressureTitle(kinds: readonly PressureKind[]): string {
  if (kinds.length > 1) return t('High system load')
  if (kinds[0] === 'memory') return t('High memory usage')
  if (kinds[0] === 'cpu') return t('High CPU load')
  return t('Low disk space')
}

function pressureExplanation(kinds: readonly PressureKind[], diskFreeBytes?: number): string {
  if (kinds.length > 1) {
    return kinds.includes('disk') && diskFreeBytes !== undefined
      ? t('This computer is under heavy load ({free} free on disk). Stop an unused machine to relieve pressure.', { free: bytesWord(diskFreeBytes) })
      : t('This computer is under heavy system load. Stop an unused machine to relieve pressure.')
  }
  if (kinds[0] === 'disk') {
    return diskFreeBytes !== undefined
      ? t('Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.', { free: bytesWord(diskFreeBytes) })
      : t('This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.')
  }
  if (kinds[0] === 'cpu') {
    return t('This computer’s processor is under sustained heavy load. Stop a busy machine to restore responsiveness.')
  }
  return t('This computer is running low on memory. Stop a heavy machine to free RAM.')
}

function formatMachineStats(machine: HeavyMachine): string {
  const ram = bytesWord(machine.memoryBytes)
  return machine.cpuPercent === undefined ? ram : `${ram} · ${Math.round(machine.cpuPercent)}%`
}

function HeavyProfileRow({ machine, stopping, onSelect, onStop }: {
  machine: HeavyMachine
  stopping: boolean
  onSelect?: () => void
  onStop: () => void
}) {
  return (
    <li className="flex items-center justify-between gap-2 py-1">
      <div className="flex min-w-0 flex-1 flex-col">
        {onSelect ? (
          <InlineButton tone="default" className="min-w-0 justify-start text-xs font-medium" onClick={onSelect}>
            <span className="truncate"><VisibleText text={machine.name} /></span>
          </InlineButton>
        ) : (
          <span className="truncate text-xs font-medium text-foreground"><VisibleText text={machine.name} /></span>
        )}
        <span className="font-mono text-2xs text-muted-foreground tabular-nums">{formatMachineStats(machine)}</span>
      </div>
      <Button size="micro" variant="outline" disabled={stopping} onClick={onStop}>
        {stopping ? <Spinner size="xs" aria-hidden /> : null}
        {t('Stop')}
      </Button>
    </li>
  )
}

function PressurePopoverBody({ kinds, pressure, onClose, onSelectProfile, onDismiss, onRefresh }: {
  kinds: readonly PressureKind[]
  pressure: HostPressure
  onClose: () => void
  onSelectProfile?: (id: string) => void
  onDismiss: (mode: DismissMode) => void
  onRefresh: () => Promise<void>
}) {
  const [stoppingId, setStoppingId] = useState<string | null>(null)
  const { state: profilesState } = useProfiles()
  const prevStatesRef = useRef<Map<string, ProfileState>>(new Map())

  const liveStates = new Map<string, ProfileState>()
  if (profilesState.status === 'ready') {
    for (const p of profilesState.profiles) liveStates.set(p.id, p.state)
  }

  useEffect(() => {
    if (profilesState.status !== 'ready') return
    const next = new Map<string, ProfileState>(profilesState.profiles.map(p => [p.id, p.state]))
    const newlyStopped = pressure.heaviestProfiles.some(m => {
      const prev = prevStatesRef.current.get(m.id)
      return prev !== undefined && prev !== 'stopped' && next.get(m.id) === 'stopped'
    })
    prevStatesRef.current = next
    if (newlyStopped) void onRefresh()
  }, [profilesState, pressure.heaviestProfiles, onRefresh])

  const heaviest = (kinds.includes('memory') || kinds.includes('cpu'))
    ? pressure.heaviestProfiles.filter(m => liveStates.get(m.id) !== 'stopped').slice(0, 3)
    : []

  const handleStop = async (id: string) => {
    if (stoppingId) return
    setStoppingId(id)
    try {
      await api.stopMachine(id)
      void onRefresh()
    } catch (err) {
      showError(err)
    } finally {
      setStoppingId(cur => (cur === id ? null : cur))
    }
  }
  const chooseDismiss = (mode: DismissMode) => { onClose(); onDismiss(mode) }

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center gap-1.5">
        <AlertTriangleIcon aria-hidden className="size-3.5 shrink-0 text-warning-foreground" />
        <PopoverTitle>{pressureTitle(kinds)}</PopoverTitle>
      </div>
      <p className="text-xs leading-relaxed text-muted-foreground">{pressureExplanation(kinds, pressure.diskFreeBytes)}</p>
      {heaviest.length > 0 ? (
        <ul className="flex flex-col divide-y divide-border/60 border-t border-border/60 pt-1">
          {heaviest.map(machine => (
            <HeavyProfileRow
              key={machine.id}
              machine={machine}
              stopping={stoppingId === machine.id || liveStates.get(machine.id) === 'stopping'}
              onSelect={onSelectProfile ? () => { onClose(); onSelectProfile(machine.id) } : undefined}
              onStop={() => { void handleStop(machine.id) }}
            />
          ))}
        </ul>
      ) : null}
      <div className="flex flex-col gap-1 border-t border-border/60 pt-2">
        <span className="text-2xs text-muted-foreground">{t('Dismiss notice')}</span>
        <div className="flex flex-wrap items-center gap-x-1.5 gap-y-0.5 text-2xs">
          <InlineButton tone="muted" className="text-2xs" onClick={() => chooseDismiss('untilClear')}>{t('Until it clears')}</InlineButton>
          <span aria-hidden className="text-muted-foreground">·</span>
          <InlineButton tone="muted" className="text-2xs" onClick={() => chooseDismiss('hour')}>{t('For 1 hour')}</InlineButton>
          <span aria-hidden className="text-muted-foreground">·</span>
          <InlineButton tone="muted" className="text-2xs" onClick={() => chooseDismiss('tomorrow')}>{t('Until tomorrow')}</InlineButton>
        </div>
      </div>
    </div>
  )
}

interface NoticeProps {
  pressure: HostPressure
  activeKinds: readonly PressureKind[]
  onSelectProfile?: (id: string) => void
  onDismiss: (mode: DismissMode) => void
  onRefresh: () => Promise<void>
}

function ExpandedPressureNotice({ pressure, activeKinds, onSelectProfile, onDismiss, onRefresh }: NoticeProps) {
  const [open, setOpen] = useState(false)
  const label = pressureTitle(activeKinds)
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <div
        data-sidebar-host-pressure
        data-keep-menu
        className="group/pressure flex w-full items-center rounded-md border border-warning/32 bg-warning-surface text-warning-foreground transition-colors duration-hover hover:bg-warning/24"
      >
        <PopoverTrigger render={
          <Button variant="ghost" size="sm" className="h-7 min-w-0 flex-1 justify-start gap-2 rounded-md border-0 bg-transparent px-2 text-xs text-warning-foreground hover:bg-transparent focus-visible:ring-inset" />
        }>
          <AlertTriangleIcon aria-hidden className="size-3.5 shrink-0 text-warning-foreground" />
          <span className="min-w-0 flex-1 truncate">{label}</span>
        </PopoverTrigger>
        <IconButton
          size="icon-xs"
          variant="ghost-muted"
          label={t('Dismiss notice')}
          className="me-0.5 shrink-0 text-warning-foreground/80 opacity-0 transition-opacity duration-hover group-hover/pressure:opacity-100 group-focus-within/pressure:opacity-100 hover:bg-warning/16 hover:text-warning-foreground focus-visible:opacity-100"
          onClick={() => { setOpen(false); onDismiss('untilClear') }}
        >
          <XIcon aria-hidden />
        </IconButton>
      </div>
      <PopoverPopup side="right" align="end" width="sm" padding="compact" sideOffset={8}>
        <PressurePopoverBody
          kinds={activeKinds} pressure={pressure} onClose={() => setOpen(false)}
          onSelectProfile={onSelectProfile} onDismiss={onDismiss} onRefresh={onRefresh}
        />
      </PopoverPopup>
    </Popover>
  )
}

function RailPressureNotice({ pressure, activeKinds, onSelectProfile, onDismiss, onRefresh }: NoticeProps) {
  const [open, setOpen] = useState(false)
  const [tipOpen, setTipOpen] = useState(false)
  const label = pressureTitle(activeKinds)
  return (
    <Tooltip open={!open && tipOpen} onOpenChange={setTipOpen}>
      <Popover open={open} onOpenChange={next => { setOpen(next); if (next) setTipOpen(false) }}>
        <TooltipTrigger render={
          <PopoverTrigger render={<SidebarMenuButton size="icon" aria-label={label} data-sidebar-host-pressure-rail data-keep-menu />} />
        }>
          <span className="relative inline-flex items-center justify-center">
            <AlertTriangleIcon aria-hidden className="text-warning-foreground" />
            <Dot tone="attention" aria-hidden className="absolute -top-0.5 -right-0.5" />
          </span>
        </TooltipTrigger>
        <PopoverPopup side="right" align="end" width="sm" padding="compact" sideOffset={8}>
          <PressurePopoverBody kinds={activeKinds} pressure={pressure} onClose={() => setOpen(false)}
            onSelectProfile={onSelectProfile} onDismiss={onDismiss} onRefresh={onRefresh} />
        </PopoverPopup>
      </Popover>
      <TooltipPopup side="right">{label}</TooltipPopup>
    </Tooltip>
  )
}

/** Expanded sidebar footer warning row with quick-dismiss and details popover. */
export function SidebarHostPressure({ onSelectProfile }: { onSelectProfile?: (id: string) => void } = {}) {
  const { pressure, activeKinds, dismiss, refresh } = useHostPressure()
  if (!pressure || activeKinds.length === 0) return null
  return <ExpandedPressureNotice pressure={pressure} activeKinds={activeKinds} onSelectProfile={onSelectProfile} onDismiss={dismiss} onRefresh={refresh} />
}

/** Compact icon-only trigger for the folded 56 px sidebar rail, opening the same popover. */
export function SidebarHostPressureRailButton({ onSelectProfile }: { onSelectProfile?: (id: string) => void } = {}) {
  const { pressure, activeKinds, dismiss, refresh } = useHostPressure()
  if (!pressure || activeKinds.length === 0) return null
  return <RailPressureNotice pressure={pressure} activeKinds={activeKinds} onSelectProfile={onSelectProfile} onDismiss={dismiss} onRefresh={refresh} />
}
