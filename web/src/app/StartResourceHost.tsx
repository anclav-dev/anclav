/* Calm pre-start warning dialog when starting a local machine would bring
   allocated VM RAM close to this computer's physical RAM or when free disk
   space is low. Offers 1-click recovery («Stop other VMs & start» / per-VM
   «Stop» on low RAM, «Clear caches & start» on low disk) plus «Start anyway». */
import { useCallback, useEffect, useRef, useState } from 'react'

import { api, type ProfileSummary, type ResourceWarning } from '~/shared/api'
import { num, t } from '~/shared/i18n'
import { refreshProfiles, useProfiles } from '~/shared/profiles-store'
import { onStartResourceAsked, type StartResourceAsk } from '~/shared/start-resources'
import { stopMachineAndWait } from '~/shared/stop-and-wait'
import {
  AlertDialog, AlertDialogClose, AlertDialogDescription, AlertDialogFooter,
  AlertDialogHeader, AlertDialogPopup, AlertDialogTitle,
} from '~/shared/ui/alert-dialog'
import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

const MIB_PER_GIB = 1024

function formatGb(mib: number): string {
  const gb = mib / MIB_PER_GIB
  return num(gb, gb >= 10 ? 0 : 1)
}

function warningTitle(warnings: readonly ResourceWarning[]): string {
  const hasRam = warnings.some(w => w.code === 'lowRam')
  const hasDisk = warnings.some(w => w.code === 'lowDisk')
  if (hasRam && hasDisk) return t('Low memory and disk space')
  if (hasRam) return t('Low memory')
  return t('Low disk space')
}

function warningLines(warnings: readonly ResourceWarning[]): string[] {
  const lines: string[] = []
  for (const w of warnings) {
    if (w.code === 'lowRam') {
      lines.push(t('Starting this machine brings allocated VM memory to {projected} GB of {total} GB on this computer.', {
        projected: formatGb(w.projectedVmsMib),
        total: formatGb(w.hostTotalMib),
      }))
      if (w.hostAvailableMib !== undefined) {
        lines.push(t('{available} GB of memory is currently available.', {
          available: formatGb(w.hostAvailableMib),
        }))
      }
    } else {
      lines.push(t('Only {free} GB of free disk space remains on this computer (below {threshold} GB recommended).', {
        free: formatGb(w.freeMib),
        threshold: formatGb(w.thresholdMib),
      }))
    }
  }
  return lines
}

function RunningVmsList({
  vms,
  stoppingIds,
  busy,
  onStopOne,
}: {
  vms: readonly ProfileSummary[]
  stoppingIds: ReadonlySet<string>
  busy: boolean
  onStopOne: (id: string) => void
}) {
  if (vms.length === 0) return null
  return (
    <div className="mt-3 flex flex-col divide-y divide-border/60 rounded-md border border-border bg-secondary">
      {vms.map(vm => {
        const stopping = stoppingIds.has(vm.id)
        return (
          <div key={vm.id} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
            <div className="flex min-w-0 flex-1 items-center gap-2">
              <span className="truncate font-medium text-foreground">
                <VisibleText text={vm.name} />
              </span>
              <span className="shrink-0 text-muted-foreground tabular-nums">
                {formatGb(vm.hardware.memoryMib)} GB
              </span>
            </div>
            <Button
              size="xs"
              variant="outline"
              disabled={busy || stopping}
              onClick={() => onStopOne(vm.id)}
            >
              {stopping ? <Spinner size="xs" /> : null}
              {t('Stop')}
            </Button>
          </div>
        )
      })}
    </div>
  )
}

function firstRejectedReason(results: readonly PromiseSettledResult<unknown>[]): unknown | null {
  const rejected = results.find((r): r is PromiseRejectedResult => r.status === 'rejected')
  return rejected ? rejected.reason : null
}

function useStartResourceQueue() {
  const [ask, setAsk] = useState<StartResourceAsk | null>(null)
  const queueRef = useRef<StartResourceAsk[]>([])
  const activeRef = useRef<StartResourceAsk | null>(null)

  const settle = useCallback((proceed: boolean) => {
    const current = activeRef.current
    if (!current) return
    activeRef.current = null
    current.resolve(proceed)
    const next = queueRef.current.shift() ?? null
    activeRef.current = next
    setAsk(next)
  }, [])

  useEffect(() => {
    const queue = queueRef.current
    const unsubscribe = onStartResourceAsked(next => {
      if (!activeRef.current) {
        activeRef.current = next
        setAsk(next)
      } else {
        queue.push(next)
      }
    })
    return () => {
      unsubscribe()
      if (activeRef.current) {
        activeRef.current.resolve(false)
        activeRef.current = null
      }
      for (const pending of queue.splice(0)) pending.resolve(false)
    }
  }, [])

  return { ask, settle }
}

export function StartResourceHost() {
  const { ask, settle: settleAsk } = useStartResourceQueue()
  const [stoppingIds, setStoppingIds] = useState<Set<string>>(() => new Set())
  const [stoppedIds, setStoppedIds] = useState<Set<string>>(() => new Set())
  const [busyAction, setBusyAction] = useState<'stop-all' | 'clear-caches' | null>(null)
  const { state: profilesState } = useProfiles()

  const settle = useCallback((proceed: boolean) => {
    setStoppingIds(new Set())
    setStoppedIds(new Set())
    setBusyAction(null)
    settleAsk(proceed)
  }, [settleAsk])

  const warnings = ask?.warnings ?? []
  const hasRam = warnings.some(w => w.code === 'lowRam')
  const hasDisk = warnings.some(w => w.code === 'lowDisk')
  const lines = warningLines(warnings)

  const otherRunningVms = ask && hasRam && profilesState.status === 'ready'
    ? profilesState.profiles.filter(p => (
      p.id !== ask.profileId
      && p.state === 'running'
      && (p.location ?? 'local') === 'local'
      && !stoppedIds.has(p.id)
    ))
    : []

  const stopOne = (id: string) => {
    setStoppingIds(prev => new Set([...prev, id]))
    stopMachineAndWait(id)
      .then(() => {
        setStoppedIds(prev => new Set([...prev, id]))
        refreshProfiles()
      }, showError)
      .finally(() => {
        setStoppingIds(prev => {
          const next = new Set(prev)
          next.delete(id)
          return next
        })
      })
  }

  const stopAllAndStart = async () => {
    if (busyAction !== null) return
    setBusyAction('stop-all')
    const reason = firstRejectedReason(await Promise.allSettled(otherRunningVms.map(vm => stopMachineAndWait(vm.id))))
    refreshProfiles()
    if (reason !== null) { showError(reason); setBusyAction(null); return }
    settle(true)
  }

  const clearCachesAndStart = async () => {
    if (busyAction !== null) return
    setBusyAction('clear-caches')
    const reason = firstRejectedReason(await Promise.allSettled([api.clearHarnessCache(), api.removeOldImages()]))
    if (reason !== null) { showError(reason); setBusyAction(null); return }
    settle(true)
  }

  return (
    <AlertDialog open={ask !== null} onOpenChange={open => { if (!open && busyAction === null) settle(false) }}>
      <AlertDialogPopup>
        <AlertDialogHeader>
          <AlertDialogTitle>{ask ? warningTitle(warnings) : ''}</AlertDialogTitle>
          <AlertDialogDescription>
            <span className="flex flex-col gap-1.5">
              {lines.map((line, idx) => <span key={idx}>{line}</span>)}
            </span>
          </AlertDialogDescription>
          {hasRam ? (
            <RunningVmsList
              vms={otherRunningVms}
              stoppingIds={stoppingIds}
              busy={busyAction !== null}
              onStopOne={stopOne}
            />
          ) : null}
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogClose render={<Button variant="outline" disabled={busyAction !== null} />}>
            {t('Cancel')}
          </AlertDialogClose>
          {hasRam && otherRunningVms.length > 0 ? (
            <Button variant="default" disabled={busyAction !== null} onClick={() => { void stopAllAndStart() }}>
              {busyAction === 'stop-all' ? <Spinner /> : null}
              {t('Stop other VMs & start')}
            </Button>
          ) : null}
          {hasDisk ? (
            <Button
              variant={hasRam && otherRunningVms.length > 0 ? 'outline' : 'default'}
              disabled={busyAction !== null}
              onClick={() => { void clearCachesAndStart() }}
            >
              {busyAction === 'clear-caches' ? <Spinner /> : null}
              {t('Clear caches & start')}
            </Button>
          ) : null}
          <Button
            variant={(hasRam && otherRunningVms.length > 0) || hasDisk ? 'outline' : 'default'}
            disabled={busyAction !== null}
            onClick={() => settle(true)}
          >
            {t('Start anyway')}
          </Button>
        </AlertDialogFooter>
      </AlertDialogPopup>
    </AlertDialog>
  )
}
