/* Reusable noVNC browser viewer shared by standalone `BrowserWindow` and
   embedded `BrowserPane` (ADR 0009, 0010, 0013). */
import { useEffect, useEffectEvent, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react'
import RFB from '@novnc/novnc'

import { api, CoreError, type BrowserWindowState, type CoreErrorData } from '~/shared/api'
import { t } from '~/shared/i18n'
import { usePageVisible } from '~/shared/hooks/usePageVisible'
import { InlineButton } from '~/shared/ui/button'
import { BrowserCanvasSkeleton } from '~/shared/ui/surface-skeletons'

import { BrowserFailed } from './BrowserFailed'
import { CopyGate, SWITCH_WINDOW_KEYS } from './keys'
import { keysFor } from './view-keys'
import { applyViewportMode, planViewport, type ViewportPlan } from './view-crop'
import { ViewChannel } from './view-channel'

/** `paused`: was live, and its screen was let go while the page is hidden. */
type Phase = { kind: 'starting' } | { kind: 'live' } | { kind: 'paused' } | { kind: 'closed' } | { kind: 'failed'; error: unknown }

export const SCREEN_WITHIN_MS = 60_000
const EARLY_DISCONNECT_MAX_RETRIES = 5
const EARLY_DISCONNECT_RETRY_MS = 250
const consumedSeq = new Map<string, number>()

export type BrowserSurfaceHandle = {
  switchWindow: () => void
  focus: () => void
  suppressClipboard: (on: boolean) => void
}

export type BrowserSurfaceProps = {
  profileId?: string
  url?: string
  requestSeq?: number
  embedded?: boolean
  screenWithin?: number
  onState?: (state: BrowserWindowState) => void
  surfaceRef?: React.RefObject<BrowserSurfaceHandle | null>
}

function useBrowserSurfaceHandle(
  surfaceRef: React.RefObject<BrowserSurfaceHandle | null> | undefined,
  rfb: React.RefObject<RFB | null>, copyGate: React.RefObject<CopyGate>,
) {
  useImperativeHandle(surfaceRef, () => ({
    switchWindow: () => {
      const view = rfb.current
      if (!view) return
      for (const k of SWITCH_WINDOW_KEYS) view.sendKey(k.keysym, k.code ?? '', k.down)
      view.focus()
    },
    focus: () => { rfb.current?.focus() },
    suppressClipboard: (on: boolean) => { copyGate.current.suppress(on) },
  }))
}

function BrowserSurfaceOverlay({
  shown, closedIdle, profileId, onAgain,
}: { shown: Phase; closedIdle: number | null; profileId?: string; onAgain: () => void }) {
  if (shown.kind === 'starting') return <BrowserCanvasSkeleton label={t('Starting the browser')} className="absolute inset-0" />
  if (shown.kind === 'closed') {
    return (
      <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 text-sm">
        <span className="text-foreground">{closedMessage(closedIdle)}</span>
        <InlineButton tone="muted" onClick={onAgain}>{t('Open again')}</InlineButton>
      </div>
    )
  }
  if (shown.kind === 'failed') return <BrowserFailed error={shown.error} retry={onAgain} profileId={profileId} />
  return null
}

export function BrowserSurface({
  profileId, url, requestSeq, embedded = false, screenWithin = SCREEN_WITHIN_MS, onState, surfaceRef,
}: BrowserSurfaceProps) {
  const stageRef = useRef<HTMLDivElement | null>(null)
  const screen = useRef<HTMLDivElement | null>(null)
  const rfb = useRef<RFB | null>(null)
  const copyGate = useRef(new CopyGate())
  const [phase, setPhase] = useState<Phase>({ kind: 'starting' })
  const [failure, setFailure] = useState<CoreErrorData | null>(null)
  const [closedIdle, setClosedIdle] = useState<number | null>(null)
  const [asked, setAsked] = useState(false)
  const [run, setRun] = useState<number | null>(null)
  const [ended, setEnded] = useState<number | null>(null)
  const [avail, setAvail] = useState<[number, number] | null>(null)
  const [fbSize, setFbSize] = useState<[number, number] | null>(null)
  const stageSize = useStageSize(stageRef)
  const sessionRef = useRef(0)
  const openGenRef = useRef(0)
  const stateSeqRef = useRef(0)
  const [ownId, setOwnId] = useState<string | null>(profileId ?? null)
  const ownIdRef = useRef<string | null>(profileId ?? null)
  const runRef = useRef<number | null>(null)

  const applyState = (s: BrowserWindowState, fromBroadcast: boolean) => {
    const expected = profileId ?? ownIdRef.current
    if (fromBroadcast && !expected && s.id) return
    if (expected && s.id && s.id !== expected) return
    if (fromBroadcast) stateSeqRef.current += 1
    runRef.current = s.run
    onState?.(s)
    setRun(s.run); setFailure(s.failed); setClosedIdle(s.closedIdle ?? null)
  }
  const syncState = (session: number) => {
    const seq = stateSeqRef.current
    api.browserState(profileId).then(s => {
      if (sessionRef.current !== session || stateSeqRef.current !== seq) return
      if (!profileId && s.id) {
        ownIdRef.current = s.id
        setOwnId(s.id)
      }
      applyState(s, false)
    }, () => {})
  }
  const openBrowser = (targetUrl?: string, refreshState = false) => {
    const session = sessionRef.current, gen = ++openGenRef.current, stateSeq = stateSeqRef.current
    api.browserOpen(profileId, targetUrl).then(
      view => {
        if (sessionRef.current !== session || openGenRef.current !== gen) return
        setAvail([view.avail[0], view.avail[1]]); setAsked(true)
        if (refreshState && stateSeqRef.current === stateSeq) syncState(session)
      },
      (e: unknown) => {
        if (sessionRef.current !== session || openGenRef.current !== gen) return
        setPhase({ kind: 'failed', error: e })
        if (refreshState) syncState(session)
      },
    )
  }
  const again = () => {
    setPhase({ kind: 'starting' }); setFailure(null); setClosedIdle(null); setEnded(null); setAsked(false)
    openBrowser(undefined, true)
  }

  const visible = usePausedWhileHidden(setPhase)
  const showing = asked && visible && run !== null && run !== ended ? run : null
  useVncConnection(screen, rfb, copyGate, showing, profileId, embedded, setEnded, setPhase, setFbSize, s => applyState(s, false))
  useBrowserSurfaceHandle(surfaceRef, rfb, copyGate)

  const shown = shownPhase(phase, showing, visible, asked, failure)
  useDeadline(shown.kind === 'starting' && asked && visible, screenWithin, error => setPhase({ kind: 'failed', error }))

  const onPage = useEffectEvent(() => (shown.kind === 'live' ? openBrowser() : again()))
  const onBroadcastState = useEffectEvent((s: BrowserWindowState) => applyState(s, true))
  const onMount = useEffectEvent((session: number) => {
    syncState(session)
    openBrowser(takePendingUrl(profileId, url, requestSeq), runRef.current === null)
  })
  const onNavigateOpen = useEffectEvent((targetUrl: string) => openBrowser(targetUrl))

  useEffect(() => {
    ownIdRef.current = profileId ?? null
    runRef.current = null
    const session = ++sessionRef.current
    const stopState = api.onBrowserState(s => onBroadcastState(s))
    const stopPage = profileId ? () => {} : api.onBrowserPage(() => onPage())
    onMount(session)
    return () => { sessionRef.current += 1; stopState(); stopPage() }
  }, [profileId])

  useEffect(() => {
    if (!profileId || !url || !requestSeq) return
    const nextUrl = takePendingUrl(profileId, url, requestSeq)
    if (nextUrl) onNavigateOpen(nextUrl)
  }, [profileId, url, requestSeq])

  const plan = planViewport(stageSize, avail, fbSize)
  useViewportSync(rfb, plan, stageSize, phase.kind)
  const hostStyle = hostStyleFor(plan, avail)
  return (
    <div ref={stageRef} data-browser-surface
      className="relative flex min-h-0 min-w-0 flex-1 items-center justify-center overflow-hidden bg-background"
      onPointerDown={() => { rfb.current?.focus() }}>
      <div ref={screen} className="relative shrink-0 overflow-hidden [&>div]:overflow-hidden!" style={hostStyle} />
      <BrowserSurfaceOverlay shown={shown} closedIdle={closedIdle} profileId={profileId ?? ownId ?? undefined} onAgain={again} />
    </div>
  )
}

function shownPhase(phase: Phase, showing: number | null, visible: boolean, asked: boolean, failure: CoreErrorData | null): Phase {
  if (phase.kind === 'live' && showing === null) return { kind: 'closed' }
  if (phase.kind === 'paused') return visible && showing === null ? { kind: 'closed' } : { kind: 'starting' }
  if (phase.kind === 'starting' && asked && failure) return { kind: 'failed', error: new CoreError(failure) }
  return phase
}

function hostStyleFor(plan: ViewportPlan | null, avail: [number, number] | null) {
  if (plan) return plan.hostStyle
  return avail ? { width: '100%', height: '100%', maxWidth: avail[0], maxHeight: avail[1] } : { width: '100%', height: '100%' }
}

function closedMessage(closedIdle: number | null): string {
  if (closedIdle === null) return t('The browser was closed')
  const reason = t('Closed after going unused', undefined, 'browser')
  return closedIdle > 0 ? `${reason} · ${t('{n} min without use', { n: closedIdle })}` : reason
}

function takePendingUrl(profileId: string | undefined, url: string | undefined, seq: number | undefined): string | undefined {
  if (!profileId || !url || !seq) return undefined
  if (consumedSeq.get(profileId) === seq) return undefined
  consumedSeq.set(profileId, seq)
  return url
}

function useStageSize(ref: React.RefObject<HTMLDivElement | null>): [number, number] | null {
  const [size, setSize] = useState<[number, number] | null>(null)
  useEffect(() => {
    const el = ref.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const update = () => {
      const rect = el.getBoundingClientRect()
      const w = Math.floor(rect.width), h = Math.floor(rect.height)
      if (w > 0 && h > 0) setSize(prev => (prev && prev[0] === w && prev[1] === h ? prev : [w, h]))
    }
    update()
    const obs = new ResizeObserver(update)
    obs.observe(el)
    return () => obs.disconnect()
  }, [ref])
  return size
}

function useViewportSync(
  rfb: React.RefObject<RFB | null>, plan: ViewportPlan | null,
  stageSize: [number, number] | null, phaseKind: Phase['kind'],
) {
  const [stageW, stageH] = stageSize ?? []
  const targetW = plan?.target.width, targetH = plan?.target.height, scaleToStage = plan?.scaleToStage
  useLayoutEffect(() => {
    if (!rfb.current || phaseKind !== 'live') return
    if (!stageW || !stageH || !targetW || !targetH || scaleToStage === undefined) return
    applyViewportMode(rfb.current, scaleToStage)
  }, [rfb, phaseKind, stageW, stageH, targetW, targetH, scaleToStage])
}

type VncTarget = { kind: 'ws'; url: string; local: boolean } | { kind: 'channel'; channel: ViewChannel }

async function openVncTarget(onChannelClosed: () => void, profileId?: string): Promise<VncTarget> {
  try {
    const ws = await api.openViewWs(profileId)
    return { kind: 'ws', url: ws.url, local: ws.local }
  } catch {
    const channel = await ViewChannel.open(onChannelClosed, profileId)
    return { kind: 'channel', channel }
  }
}

function closeOrphanTarget(target: VncTarget) {
  if (target.kind === 'channel') { target.channel.close(); return }
  if (typeof WebSocket === 'undefined') return
  try {
    const ws = new WebSocket(target.url)
    ws.onopen = () => ws.close()
    ws.onerror = () => {}
  } catch { /* ignore */ }
}

function attachRfb(
  el: HTMLDivElement,
  target: VncTarget,
  embedded: boolean,
  copy: CopyGate,
  isGone: () => boolean,
  setFbSize: React.Dispatch<React.SetStateAction<[number, number] | null>>,
  onConnect: () => void,
  onDisconnect: () => void,
) {
  const view = target.kind === 'ws' ? new RFB(el, target.url) : new RFB(el, target.channel)
  const remoteWs = target.kind === 'ws' && !target.local
  Object.assign(view, {
    scaleViewport: false, resizeSession: true, focusOnClick: true, background: 'transparent',
    compressionLevel: remoteWs ? 2 : 0, qualityLevel: remoteWs ? 6 : 9,
  })
  const canvas = el.querySelector('canvas')
  const syncFb = () => {
    if (isGone() || !canvas) return
    const w = canvas.width, h = canvas.height
    if (w > 0 && h > 0) setFbSize(prev => (prev && prev[0] === w && prev[1] === h ? prev : [w, h]))
  }
  let stopFb = () => {}
  if (canvas && typeof MutationObserver !== 'undefined') {
    const obs = new MutationObserver(syncFb)
    obs.observe(canvas, { attributes: true, attributeFilter: ['width', 'height'] })
    stopFb = () => obs.disconnect()
  }
  const stopKeys = keysFor(view, el, { embedded, copy })
  view.addEventListener('connect', () => { if (!isGone()) { syncFb(); onConnect() } })
  view.addEventListener('disconnect', onDisconnect)
  syncFb()
  if (!embedded) view.focus()
  return { view, stopFb, stopKeys }
}

/** Opens and tears down the noVNC RFB connection for one live browser `run`. */
function useVncConnection(
  screen: React.RefObject<HTMLDivElement | null>, rfb: React.RefObject<RFB | null>,
  copyGate: React.RefObject<CopyGate>, showing: number | null, profileId: string | undefined,
  embedded: boolean, setEnded: (run: number) => void, setPhase: (phase: Phase) => void,
  setFbSize: React.Dispatch<React.SetStateAction<[number, number] | null>>,
  onRefreshState: (s: BrowserWindowState) => void,
) {
  const syncRefresh = useEffectEvent(onRefreshState)
  useEffect(() => {
    if (showing === null) return
    let gone = false
    let postRetries = 0
    let retryTimer: ReturnType<typeof setTimeout> | null = null
    let stopKeys = () => {}
    let stopFb = () => {}
    const teardown = () => {
      stopFb(); stopFb = () => {}
      stopKeys(); stopKeys = () => {}
      rfb.current?.disconnect(); rfb.current = null
    }
    const markClosed = () => {
      if (gone) return
      setEnded(showing)
      setPhase({ kind: 'closed' })
    }
    const scheduleRetry = (nextAttempt: number) => {
      teardown()
      retryTimer = setTimeout(() => {
        retryTimer = null
        if (!gone) connectAttempt(nextAttempt)
      }, EARLY_DISCONNECT_RETRY_MS)
    }
    const connectAttempt = (attempt: number) => {
      let connected = false
      let handledEnd = false
      const onDisconnect = () => {
        if (gone || handledEnd) return
        handledEnd = true
        if (!connected && attempt < EARLY_DISCONNECT_MAX_RETRIES) { scheduleRetry(attempt + 1); return }
        if (connected && postRetries < EARLY_DISCONNECT_MAX_RETRIES) {
          teardown()
          setPhase({ kind: 'starting' })
          api.browserState(profileId).then(
            s => {
              if (gone) return
              if (s.run === showing) { postRetries += 1; scheduleRetry(0) }
              else {
                syncRefresh(s)
                if (s.run === null && !s.failed) markClosed()
              }
            },
            () => { markClosed() },
          )
          return
        }
        markClosed()
      }
      openVncTarget(onDisconnect, profileId)
        .then(target => {
          if (gone || handledEnd || !screen.current) { closeOrphanTarget(target); return }
          const attached = attachRfb(
            screen.current, target, embedded, copyGate.current, () => gone, setFbSize,
            () => { connected = true; setPhase({ kind: 'live' }) },
            onDisconnect,
          )
          stopFb = attached.stopFb
          stopKeys = attached.stopKeys
          rfb.current = attached.view
        })
        .catch((e: unknown) => {
          if (gone) return
          if (attempt < EARLY_DISCONNECT_MAX_RETRIES) { scheduleRetry(attempt + 1); return }
          setPhase({ kind: 'failed', error: e })
        })
    }
    connectAttempt(0)
    return () => {
      gone = true
      if (retryTimer !== null) clearTimeout(retryTimer)
      teardown()
      setFbSize(null)
    }
  }, [showing, profileId, embedded, screen, rfb, copyGate, setEnded, setPhase, setFbSize])
}

function usePausedWhileHidden(setPhase: React.Dispatch<React.SetStateAction<Phase>>): boolean {
  const visible = usePageVisible()
  useLayoutEffect(() => {
    if (!visible) setPhase(p => (p.kind === 'live' ? { kind: 'paused' } : p))
  }, [visible, setPhase])
  return visible
}

function useDeadline(waiting: boolean, ms: number, late: (error: CoreError) => void) {
  const fire = useEffectEvent(late)
  useEffect(() => {
    if (!waiting) return
    const timer = setTimeout(() => fire(new CoreError({
      kind: 'failed', code: 'browserLate', params: { detail: `no screen within ${Math.round(ms / 1000)} s of asking` },
    })), ms)
    return () => clearTimeout(timer)
  }, [waiting, ms])
}
