/* The menu bar window (`tray.html`, apps/desktop/src/tray.rs): anclav's
   total now, then each running machine on one line — its state as a dot,
   its name, its CPU and memory numbers, «Stop» — then the other profiles
   quieter with «Start», then «Open anclav» and «Quit». A row opens its
   profile in the app. The numbers are the app's meter, read each second
   only while this window is open (it exists only then). The window takes
   the page's height. */
import { useEffect, useRef, useState } from 'react'
import { ExternalLinkIcon, LockIcon, LogOutIcon, PlayIcon, PowerIcon, SettingsIcon, SquareIcon } from 'lucide-react'

import { api, type ProfileSummary, type Usage, type Use } from '~/shared/api'
import { t } from '~/shared/i18n'
import { formatTrayIdleBadge } from '~/shared/idle-status'
import { cn } from '~/shared/lib/cn'
import { useProfiles } from '~/shared/profiles-store'
import { bytesWord, stateTone } from '~/shared/profile-words'
import { panicLockSummary } from '~/shared/secret-store-words'
import { Button, IconButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { ListRowButton, OpenRow } from '~/shared/ui/list-row'
import { RowsSkeleton, Skeleton } from '~/shared/ui/skeleton'
import { showError } from '~/shared/ui/error-toast'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { useLiveNow } from '~/shared/use-live-now'

import { type TrayRow, trayModel } from './tray-model'

const EVERY_MS = 1000
const TRAY_IDLE_TICK_MS = 15_000
/** The machines' columns: name, CPU, memory, «Stop». */
const GRID = 'grid grid-cols-[minmax(0,1fr)_3rem_4rem_1.25rem] items-center gap-x-2'

function useTrayIdleNow(rows: readonly TrayRow[]): number {
  let intervalMs: number | null = null
  for (const r of rows) {
    if (r.state !== 'running' || r.runtimeMode === 'direct_host') continue
    if (r.idle?.state === 'grace') { intervalMs = EVERY_MS; break }
    if (r.idle?.state === 'idle') intervalMs = TRAY_IDLE_TICK_MS
  }
  return useLiveNow(intervalMs)
}

/** The meter each second while the window is shown. */
function useTrayUsage(): Usage | null {
  const [usage, setUsage] = useState<Usage | null>(null)
  useEffect(() => {
    let live = true
    let asking = false
    let timer: ReturnType<typeof setTimeout> | null = null
    const once = () => {
      timer = null
      if (asking || document.hidden) return
      asking = true
      api.usage().then(next => {
        if (live) setUsage(next)
      }, () => undefined).finally(() => {
        asking = false
        if (live && !document.hidden && timer === null) timer = setTimeout(once, EVERY_MS)
      })
    }
    const onVisibility = () => {
      if (document.hidden) {
        if (timer !== null) {
          clearTimeout(timer)
          timer = null
        }
      } else if (timer === null) {
        once()
      }
    }
    once()
    document.addEventListener('visibilitychange', onVisibility)
    return () => {
      live = false
      if (timer !== null) clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [])
  return usage
}

/** The window follows the page's height, including the popup surface's vertical borders. */
function useFit(root: React.RefObject<HTMLDivElement | null>) {
  useEffect(() => {
    const el = root.current
    if (!el) return
    const fit = () => {
      const parent = el.parentElement
      const style = parent ? getComputedStyle(parent) : null
      const border = style
        ? (parseFloat(style.borderTopWidth) || 0) + (parseFloat(style.borderBottomWidth) || 0)
        : 0
      void api.trayFit(Math.ceil(el.getBoundingClientRect().height + border))
    }
    const observer = new ResizeObserver(fit)
    observer.observe(el)
    return () => observer.disconnect()
  }, [root])
}

function cpuWord(use: Use | null): string {
  return use?.cpu === undefined ? '—' : t('{n} %', { n: Math.round(use.cpu) })
}

export function TrayWindow() {
  const { state, reload } = useProfiles()
  const profiles = state.status === 'ready' ? state.profiles : []
  const usage = useTrayUsage()
  const model = trayModel(profiles, usage)
  const idleNowMs = useTrayIdleNow(model.up)
  const [stoppingAll, setStoppingAll] = useState(false)
  const [lockingAll, setLockingAll] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  useFit(root)
  const lockAll = () => {
    if (lockingAll || stoppingAll) return
    setLockingAll(true)
    api.panicLockAll().then(res => {
      showToast(panicLockSummary(res), res.errors.length > 0 ? 'error' : 'success')
    }, showError).finally(() => setLockingAll(false))
  }
  const quitAndStop = () => {
    if (stoppingAll || lockingAll) return
    setStoppingAll(true)
    void api.trayQuit(true)
  }
  return (
    <div className="h-full overflow-y-auto popup-surface">
      <div ref={root} className="flex flex-col p-1 text-sm text-foreground">
        <div className="flex h-7 items-center justify-between gap-3 px-2 text-xs">
          <span className="font-medium text-foreground">anclav</span>
          {model.total
            ? <span className="text-muted-foreground tabular-nums">{t('CPU {cpu} · {memory}', { cpu: cpuWord(model.total), memory: bytesWord(model.total.memory) })}</span>
            : state.status === 'error' ? null : <Skeleton className="h-3 w-24" />}
        </div>
        <Separator />
        {state.status === 'loading' ? <div className="px-2 py-1"><RowsSkeleton rows={2} /></div> : null}
        {state.status === 'error' ? (
          <div role="alert" className="flex flex-col items-start gap-1.5 px-2 py-2 text-xs">
            <span className="font-medium text-foreground">{t("Couldn't load profiles")}</span>
            {state.message ? <span className="text-muted-foreground"><VisibleText text={state.message} /></span> : null}
            <Button size="xs" variant="outline" onClick={reload}>{t('Retry')}</Button>
          </div>
        ) : null}
        {model.up.length > 0 ? (
          <div className="flex flex-col">
            <div aria-hidden className={cn(GRID, 'h-6 px-2 text-2xs text-muted-foreground')}>
              <span className="truncate">{t('Running now')}</span>
              <span className="text-end">{t('CPU')}</span>
              <span className="text-end">{t('Memory')}</span>
              <span />
            </div>
            {model.up.map(r => <Machine key={r.id} row={r} profile={profiles.find(p => p.id === r.id)} nowMs={idleNowMs} />)}
          </div>
        ) : state.status === 'ready' ? (
          <div className="flex h-7 items-center px-2 text-xs text-muted-foreground">
            {profiles.length === 0 ? t('No profiles yet') : t('No machine is running')}
          </div>
        ) : null}
        {model.down.length > 0 ? (
          <>
            <Separator />
            {model.down.map(r => <Stopped key={r.id} row={r} profile={profiles.find(p => p.id === r.id)} />)}
          </>
        ) : null}
        <Separator />
        <ListRowButton
          size="dense"
          leading={<ExternalLinkIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          label={t('Open anclav')}
          onClick={() => { void api.trayOpenMain() }}
        />
        <ListRowButton
          size="dense"
          leading={<SettingsIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          label={t('Settings')}
          onClick={() => { void api.trayOpenSettings() }}
        />
        <Separator />
        <ListRowButton
          size="dense"
          leading={<LockIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          label={lockingAll ? t('Locking all…') : t('Lock all')}
          disabled={lockingAll || stoppingAll}
          onClick={lockAll}
        />
        <ListRowButton
          size="dense"
          leading={<LogOutIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          label={t('Quit')}
          disabled={stoppingAll || lockingAll}
          onClick={() => { void api.trayQuit() }}
        />
        <ListRowButton
          size="dense"
          leading={<PowerIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          label={stoppingAll ? t('Stopping machines…') : t('Quit & stop machines')}
          disabled={stoppingAll || lockingAll}
          onClick={quitAndStop}
        />
      </div>
    </div>
  )
}

function Separator() {
  return <div role="separator" className="mx-2 my-1 h-px bg-border" />
}

function Machine({ row: r, profile, nowMs }: { row: TrayRow; profile: ProfileSummary | undefined; nowMs: number }) {
  const idleBadge = r.state === 'running' && r.runtimeMode !== 'direct_host'
    ? formatTrayIdleBadge(r.idle, nowMs)
    : null
  return (
    <OpenRow rounded size="dense" label={t('Open {name}', { name: r.name })} onOpen={() => { void api.trayOpenProfile(r.id) }}>
      <div className={cn(GRID, 'h-6 text-xs tabular-nums')}>
        <span className="flex min-w-0 items-center gap-1.5">
          <Dot tone={stateTone(r.state, profile?.exitDown, profile?.imageOlder)} />
          <span className="truncate font-medium"><VisibleText text={r.name} /></span>
          {idleBadge ? (
            <span
              data-tray-idle={r.idle?.state}
              className={cn(
                'shrink-0 rounded-xs px-1 text-3xs leading-4 tabular-nums',
                idleBadge.tone === 'warn'
                  ? 'bg-warning/16 font-medium text-warning-foreground'
                  : 'bg-foreground/8 text-muted-foreground',
              )}
            >
              {idleBadge.label}
            </span>
          ) : null}
        </span>
        <span className="text-end text-muted-foreground">{cpuWord(r.use)}</span>
        <span className="text-end text-muted-foreground">{r.use ? bytesWord(r.use.memory) : '—'}</span>
        <IconButton size="icon-micro" label={t('Stop')} disabled={r.state !== 'running'}
          onClick={() => { api.stopMachine(r.id).catch(showError) }}>
          <SquareIcon aria-hidden />
        </IconButton>
      </div>
    </OpenRow>
  )
}

function Stopped({ row: r, profile }: { row: TrayRow; profile: ProfileSummary | undefined }) {
  return (
    <OpenRow rounded size="dense" label={t('Open {name}', { name: r.name })} onOpen={() => { void api.trayOpenProfile(r.id) }}>
      <div className="flex h-6 items-center justify-between gap-2 text-xs">
        <span className="flex min-w-0 items-center gap-2">
          <Dot tone={stateTone(r.state, profile?.exitDown)} />
          <span className="truncate text-muted-foreground"><VisibleText text={r.name} /></span>
        </span>
        <IconButton size="icon-micro" label={t('Start')} onClick={() => { api.startMachine(r.id).catch(showError) }}>
          <PlayIcon aria-hidden />
        </IconButton>
      </div>
    </OpenRow>
  )
}
