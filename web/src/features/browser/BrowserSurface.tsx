/* Reusable noVNC browser viewer shared by both standalone `BrowserWindow` and
   embedded `WorkArea` `BrowserPane` (ADR 0009, 0010, 0013). Connects over the
   desktop's `view.sock` bridge, dynamically resizes the guest `Xvnc` desktop
   edge-to-edge at 1:1 native pixels (clamped `<= avail`), and isolates
   keyboard capture to canvas focus. */
import { useEffect, useEffectEvent, useImperativeHandle, useLayoutEffect, useRef, useState } from 'react'
import RFB from '@novnc/novnc'

import { api, CoreError, errorDetail, errorMessage, type BrowserWindowState, type CoreErrorData } from '~/shared/api'
import { t } from '~/shared/i18n'
import { usePageVisible } from '~/shared/hooks/usePageVisible'
import { InlineButton } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import { BrowserCanvasSkeleton } from '~/shared/ui/surface-skeletons'
import { VisibleText } from '~/shared/ui/visible-text'

import { CopyGate, SWITCH_WINDOW_KEYS } from './keys'
import { keysFor } from './view-keys'
import { applyViewportMode, planViewport, type ViewportPlan } from './view-crop'
import { ViewChannel } from './view-channel'

/** `paused`: was live, and its screen was let go while the page is hidden. */
type Phase = { kind: 'starting' } | { kind: 'live' } | { kind: 'paused' } | { kind: 'closed' } | { kind: 'failed'; error: unknown }

/** How long the surface waits for the screen after the machine took its
 *  request: the machine ends a start that takes no pages after 40 s and says
 *  so; this covers the start before that and a machine that says nothing. */
export const SCREEN_WITHIN_MS = 60_000

/** Last navigation request sequence already sent per profile, so switching away
 *  from an embedded browser tab and returning never re-opens an old URL. */
const consumedSeq = new Map<string, number>()

export type BrowserSurfaceHandle = {
  /** Sends Alt+Tab to the guest window manager to cycle normal / Private windows. */
  switchWindow: () => void
  /** Focuses the live noVNC canvas so guest keyboard/paste input lands in the page. */
  focus: () => void
  /** Suppresses host clipboard sync while an RFB Vault paste is in flight so
   *  Xvnc's `ServerCutText` echo never writes secrets to the host clipboard. */
  suppressClipboard: (on: boolean) => void
}

export type BrowserSurfaceProps = {
  /** Explicit profile id when embedded in `main`; omitted in standalone `browser-*` windows. */
  profileId?: string
  /** Optional URL to open for the current navigation request (`requestSeq`). */
  url?: string
  /** Monotonic sequence for explicit URL navigation requests in embedded tabs. */
  requestSeq?: number
  /** Embedded inside `WorkArea`: keeps main-window shortcuts and avoids stealing focus on mount. */
  embedded?: boolean
  /** Override screen deadline (for tests). */
  screenWithin?: number
  /** Called on profile browser state updates (name, run, failure). */
  onState?: (state: BrowserWindowState) => void
  /** Imperative handle for toolbar actions like cycling guest browser windows. */
  surfaceRef?: React.RefObject<BrowserSurfaceHandle | null>
}

function useBrowserSurfaceHandle(
  surfaceRef: React.RefObject<BrowserSurfaceHandle | null> | undefined,
  rfb: React.RefObject<RFB | null>,
  copyGate: React.RefObject<CopyGate>,
) {
  useImperativeHandle(surfaceRef, () => ({
    switchWindow: () => {
      const view = rfb.current
      if (!view) return
      for (const k of SWITCH_WINDOW_KEYS) view.sendKey(k.keysym, k.code ?? '', k.down)
      view.focus()
    },
    focus: () => {
      rfb.current?.focus()
    },
    suppressClipboard: (on: boolean) => {
      copyGate.current.suppress(on)
    },
  }))
}

export function BrowserSurface({
  profileId,
  url,
  requestSeq,
  embedded = false,
  screenWithin = SCREEN_WITHIN_MS,
  onState,
  surfaceRef,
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

  const openBrowser = (targetUrl?: string) => {
    const session = sessionRef.current
    const gen = ++openGenRef.current
    api.browserOpen(profileId, targetUrl).then(
      view => {
        if (sessionRef.current !== session || openGenRef.current !== gen) return
        setAvail([view.avail[0], view.avail[1]])
        setAsked(true)
      },
      (e: unknown) => {
        if (sessionRef.current !== session || openGenRef.current !== gen) return
        setPhase({ kind: 'failed', error: e })
      },
    )
  }
  const again = () => {
    setPhase({ kind: 'starting' })
    setFailure(null)
    setClosedIdle(null)
    setAsked(false)
    openBrowser()
  }

  const visible = usePausedWhileHidden(setPhase)
  const showing = asked && visible && run !== null && run !== ended ? run : null
  useVncConnection(screen, rfb, copyGate, showing, profileId, embedded, setEnded, setPhase, setFbSize)
  useBrowserSurfaceHandle(surfaceRef, rfb, copyGate)

  const shown = shownPhase(phase, showing, visible, asked, failure)
  useDeadline(shown.kind === 'starting' && asked && visible, screenWithin, error => setPhase({ kind: 'failed', error }))

  const onPage = useEffectEvent(() => (shown.kind === 'live' ? openBrowser() : again()))
  const onMountOpen = useEffectEvent(() => openBrowser(takePendingUrl(profileId, url, requestSeq)))
  const onNavigateOpen = useEffectEvent((targetUrl: string) => openBrowser(targetUrl))
  const reportState = useEffectEvent((s: BrowserWindowState) => {
    if (profileId && s.id && s.id !== profileId) return
    onState?.(s)
    setRun(s.run)
    setFailure(s.failed)
    setClosedIdle(s.closedIdle ?? null)
  })

  useEffect(() => {
    const session = ++sessionRef.current
    const stopState = api.onBrowserState(reportState)
    const stopPage = profileId ? () => {} : api.onBrowserPage(() => onPage())
    api.browserState(profileId).then(s => { if (sessionRef.current === session) reportState(s) }, () => {})
    onMountOpen()
    return () => {
      sessionRef.current += 1
      stopState()
      stopPage()
    }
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
      {/* Horizontal wheel stays native to noVNC (`rfb.js`) so wide tables/canvases
          inside guest pages never get hijacked; `⌘[`/`⌘]` handles guest history navigation. */}
      <div ref={screen} className="relative shrink-0 overflow-hidden [&>div]:overflow-hidden!" style={hostStyle} />
      {shown.kind === 'starting' ? (
        <BrowserCanvasSkeleton label={t('Starting the browser')} className="absolute inset-0" />
      ) : null}
      {shown.kind === 'closed' ? (
        <div className="absolute inset-0 flex flex-col items-center justify-center gap-2 text-sm">
          <span className="text-foreground">{closedMessage(closedIdle)}</span>
          <InlineButton tone="muted" onClick={again}>{t('Open again')}</InlineButton>
        </div>
      ) : null}
      {shown.kind === 'failed' ? <Failed error={shown.error} retry={again} /> : null}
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

/** Tracks the stage box dimensions as integer pixels so live VNC resizing stays
 *  crisp edge-to-edge at any pane width, split ratio, or standalone window size. */
function useStageSize(ref: React.RefObject<HTMLDivElement | null>): [number, number] | null {
  const [size, setSize] = useState<[number, number] | null>(null)
  useEffect(() => {
    const el = ref.current
    if (!el || typeof ResizeObserver === 'undefined') return
    const update = () => {
      const rect = el.getBoundingClientRect()
      const w = Math.floor(rect.width)
      const h = Math.floor(rect.height)
      if (w <= 0 || h <= 0) return
      setSize(prev => (prev && prev[0] === w && prev[1] === h ? prev : [w, h]))
    }
    update()
    const obs = new ResizeObserver(update)
    obs.observe(el)
    return () => obs.disconnect()
  }, [ref])
  return size
}

/** Synchronizes noVNC's `resizeSession` / `scaleViewport` flags synchronously
 *  after DOM layout so `Xvnc` never receives a `SetDesktopSize` above `avail`. */
function useViewportSync(
  rfb: React.RefObject<RFB | null>,
  plan: ViewportPlan | null,
  stageSize: [number, number] | null,
  phaseKind: Phase['kind'],
) {
  const stageW = stageSize?.[0]
  const stageH = stageSize?.[1]
  const targetW = plan?.target.width
  const targetH = plan?.target.height
  const scaleToStage = plan?.scaleToStage
  useLayoutEffect(() => {
    if (!rfb.current || phaseKind !== 'live') return
    if (!stageW || !stageH || !targetW || !targetH || scaleToStage === undefined) return
    applyViewportMode(rfb.current, scaleToStage)
  }, [rfb, phaseKind, stageW, stageH, targetW, targetH, scaleToStage])
}

type VncTarget =
  | { kind: 'ws'; url: string; local: boolean }
  | { kind: 'channel'; channel: ViewChannel }

async function openVncTarget(onChannelClosed: () => void, profileId?: string): Promise<VncTarget> {
  try {
    const ws = await api.openViewWs(profileId)
    return { kind: 'ws', url: ws.url, local: ws.local }
  } catch {
    const channel = await ViewChannel.open(onChannelClosed, profileId)
    return { kind: 'channel', channel }
  }
}

/** Opens and tears down the noVNC RFB connection for one live browser `run`. */
function useVncConnection(
  screen: React.RefObject<HTMLDivElement | null>,
  rfb: React.RefObject<RFB | null>,
  copyGate: React.RefObject<CopyGate>,
  showing: number | null,
  profileId: string | undefined,
  embedded: boolean,
  setEnded: (run: number) => void,
  setPhase: (phase: Phase) => void,
  setFbSize: React.Dispatch<React.SetStateAction<[number, number] | null>>,
) {
  useEffect(() => {
    if (showing === null) return
    let gone = false
    let stopKeys = () => {}
    let stopFb = () => {}
    const markClosed = () => {
      if (gone) return
      setEnded(showing)
      setPhase({ kind: 'closed' })
    }
    openVncTarget(markClosed, profileId)
      .then(target => {
        if (gone || !screen.current) {
          if (target.kind === 'channel') target.channel.close()
          return
        }
        const view = target.kind === 'ws'
          ? new RFB(screen.current, target.url)
          : new RFB(screen.current, target.channel)
        view.scaleViewport = false
        view.resizeSession = true
        view.focusOnClick = true
        view.background = 'transparent'
        view.compressionLevel = target.kind === 'ws' && !target.local ? 2 : 0
        view.qualityLevel = target.kind === 'ws' && !target.local ? 6 : 9
        const canvas = screen.current.querySelector('canvas')
        const syncFb = () => {
          if (gone || !canvas) return
          const w = canvas.width
          const h = canvas.height
          if (w > 0 && h > 0) setFbSize(prev => (prev && prev[0] === w && prev[1] === h ? prev : [w, h]))
        }
        if (canvas && typeof MutationObserver !== 'undefined') {
          const obs = new MutationObserver(syncFb)
          obs.observe(canvas, { attributes: true, attributeFilter: ['width', 'height'] })
          stopFb = () => obs.disconnect()
        }
        stopKeys = keysFor(view, screen.current, { embedded, copy: copyGate.current })
        view.addEventListener('connect', () => {
          if (gone) return
          syncFb()
          setPhase({ kind: 'live' })
        })
        if (target.kind === 'ws') {
          view.addEventListener('disconnect', markClosed)
        }
        syncFb()
        if (!embedded) view.focus()
        rfb.current = view
      })
      .catch((e: unknown) => { if (!gone) setPhase({ kind: 'failed', error: e }) })
    return () => {
      gone = true
      stopFb()
      stopKeys()
      rfb.current?.disconnect()
      rfb.current = null
      setFbSize(null)
    }
  }, [showing, profileId, embedded, screen, rfb, copyGate, setEnded, setPhase, setFbSize])
}

/** Whether the page is on screen; a live screen is paused when it is not. The
 *  screen's connection holds the machine's viewer lease, which keeps the
 *  machine and its browser awake, so it lasts only while someone can see it;
 *  it comes back (the same run) when the page is shown again. */
function usePausedWhileHidden(setPhase: React.Dispatch<React.SetStateAction<Phase>>): boolean {
  const visible = usePageVisible()
  useLayoutEffect(() => {
    if (!visible) setPhase(p => (p.kind === 'live' ? { kind: 'paused' } : p))
  }, [visible, setPhase])
  return visible
}

/** Calls `late` with the typed failure once the view has waited `ms` for its
 *  screen without a break. */
function useDeadline(waiting: boolean, ms: number, late: (error: CoreError) => void) {
  const fire = useEffectEvent(late)
  useEffect(() => {
    if (!waiting) return
    const timer = setTimeout(() => fire(new CoreError({
      kind: 'failed',
      code: 'browserLate',
      params: { detail: `no screen within ${Math.round(ms / 1000)} s of asking` },
    })), ms)
    return () => clearTimeout(timer)
  }, [waiting, ms])
}

/** Why the browser is not on screen, in the person's words; «Retry», and the
 *  machine's own words to copy when there are any. */
function Failed({ error, retry }: { error: unknown; retry: () => void }) {
  const detail = errorDetail(error)
  return (
    <div role="alert" className="absolute inset-0 flex flex-col items-center justify-center gap-2 p-4 text-center text-sm">
      <span className="text-foreground">{t("The browser didn't start")}</span>
      <span className="text-xs text-muted-foreground"><VisibleText text={errorMessage(error)} /></span>
      <div className="flex gap-2">
        <InlineButton tone="muted" onClick={retry}>{t('Retry')}</InlineButton>
        {detail === null ? null : (
          <InlineButton tone="muted" onClick={() => { void clipboard.write(detail).catch(() => {}) }}>
            {t('Copy details')}
          </InlineButton>
        )}
      </div>
    </div>
  )
}
