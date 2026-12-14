/* Bottom multi-tab & 50/50 split Terminal drawer (`app/TerminalDrawer.tsx`):
   - Anchored below the active workspace surface (`ControlHub`, `Files`, or
     `Browser`), below `ProfileTopBar`, and beside `AppSidebar` (never overlaps
     either).
   - Top drag handle resizes height smoothly (`160px..75%`, persisted in
     `STORAGE_KEYS.terminalHeight`); `Maximize` expands to 100% below
     `ProfileTopBar`.
   - Compact 34 px header with scrollable multi-tab strip (`Terminal 1`, …),
     `+` new tab, `Split` 2 side-by-side panes, `Maximize`/`Restore`, and
     `Hide` (`×`, keeps running shells alive in `features/terminal/sessions`). */
import { Suspense, useEffect, useRef, useState } from 'react'
import {
  Columns2Icon, Maximize2Icon, Minimize2Icon, PlusIcon, SquareTerminalIcon, XIcon,
} from 'lucide-react'

import { TerminalPane } from '~/features/terminal'
import { api } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { useProfileState } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { IconButton } from '~/shared/ui/button'
import { ClosableTab } from '~/shared/ui/closable-tab'
import { showError } from '~/shared/ui/error-toast'
import { Skeleton } from '~/shared/ui/skeleton'

import {
  DEFAULT_TERMINAL_HEIGHT, MAX_FALLBACK_TERMINAL_HEIGHT, MAX_TERMINAL_HEIGHT_RATIO,
  MIN_TERMINAL_HEIGHT, type TerminalDrawerState, type TerminalFocus,
} from './workspace-mode-model'
import {
  clearTerminalAutoStart, closeTerminalTab, resetTerminalHeight, setTerminalHeight,
  startMachineForTerminal, useTerminalAutoStarting, useTerminalHeight, workspaces,
} from './workspace-mode-store'

const HEIGHT_STEP = 16
const noop = () => {}

function terminalTitle(slot: number): string {
  return t('Terminal {n}', { n: slot })
}

function TerminalHeightHandle({ heightPx, drawerRef }: {
  heightPx: number
  drawerRef: React.RefObject<HTMLElement | null>
}) {
  const drag = useRef<{ y: number; start: number; parentHeight: number } | null>(null)
  const [maxHeight, setMaxHeight] = useState(MAX_FALLBACK_TERMINAL_HEIGHT)

  useEffect(() => () => {
    if (drag.current) {
      drag.current = null
      document.body.classList.remove('is-resizing-row')
    }
  }, [])

  const finish = () => {
    if (!drag.current) return
    drag.current = null
    document.body.classList.remove('is-resizing-row')
  }
  const measureParent = () => {
    const h = drawerRef.current?.parentElement?.getBoundingClientRect().height || 0
    if (h > 0) setMaxHeight(Math.max(MIN_TERMINAL_HEIGHT, Math.floor(h * MAX_TERMINAL_HEIGHT_RATIO)))
    return h
  }

  return (
    <div
      role="separator"
      aria-orientation="horizontal"
      aria-label={t('Terminal height')}
      aria-valuemin={MIN_TERMINAL_HEIGHT}
      aria-valuemax={maxHeight}
      aria-valuenow={heightPx}
      tabIndex={0}
      data-terminal-resize-handle
      className="h-1 w-full shrink-0 cursor-row-resize touch-none bg-transparent transition-colors duration-hover hover:bg-foreground/32 active:bg-foreground/50 focus-visible:bg-ring focus-visible:outline-none"
      onPointerDown={e => {
        if (e.button !== 0) return
        e.preventDefault()
        const rendered = Math.round(drawerRef.current?.getBoundingClientRect().height || 0)
        const start = rendered > 0 ? rendered : heightPx
        drag.current = { y: e.clientY, start, parentHeight: measureParent() }
        e.currentTarget.setPointerCapture(e.pointerId)
        document.body.classList.add('is-resizing-row')
      }}
      onPointerMove={e => {
        const d = drag.current
        if (!d) return
        setTerminalHeight(d.start + (d.y - e.clientY), d.parentHeight)
      }}
      onPointerUp={finish}
      onPointerCancel={finish}
      onLostPointerCapture={finish}
      onDoubleClick={() => resetTerminalHeight()}
      onKeyDown={e => {
        const by = e.key === 'ArrowUp' ? HEIGHT_STEP : e.key === 'ArrowDown' ? -HEIGHT_STEP : 0
        if (!by) return
        e.preventDefault()
        setTerminalHeight(heightPx + by, measureParent())
      }}
    />
  )
}

function SplitTerminalCell({
  profile, slot, pane, focused, running, starting, onStart, onOpenOutside,
}: {
  profile: string
  slot: number
  pane: TerminalFocus
  focused: boolean
  running: boolean
  starting: boolean
  onStart: () => void
  onOpenOutside: () => void
}) {
  const [toolbar, setToolbar] = useState<HTMLDivElement | null>(null)
  const title = terminalTitle(slot)
  return (
    <div
      data-terminal-pane={pane}
      data-terminal-slot={slot}
      data-terminal-focused={focused ? '' : undefined}
      onPointerDownCapture={() => workspaces.focusTerminalPane(profile, pane)}
      onFocusCapture={() => workspaces.focusTerminalPane(profile, pane)}
      className="flex min-h-0 min-w-0 flex-col bg-background"
    >
      <div
        className={cn(
          'flex h-6 shrink-0 items-center justify-between gap-1 border-b border-border/60 px-2 text-2xs transition-colors duration-hover',
          focused ? 'bg-accent/60 text-foreground' : 'bg-sidebar text-muted-foreground',
        )}
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <SquareTerminalIcon aria-hidden className="size-3 shrink-0" />
          <span className="truncate font-medium">{title}</span>
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          <div ref={setToolbar} className="flex items-center gap-0.5" />
          <IconButton
            size="icon-micro"
            label={t('Close “{name}”', { name: title })}
            onClick={() => closeTerminalTab(profile, slot)}
          >
            <XIcon aria-hidden />
          </IconButton>
        </div>
      </div>
      <Suspense fallback={<Skeleton className="m-2 min-h-0 flex-1" />}>
        <TerminalPane
          key={`${profile}:${slot}`}
          profileId={profile}
          slot={slot}
          title={title}
          running={running}
          starting={starting}
          controls={{ focused, onFocus: () => workspaces.focusTerminalPane(profile, pane), toolbar }}
          onStart={onStart}
          onOpenOutside={onOpenOutside}
        />
      </Suspense>
    </div>
  )
}

function TerminalHeader({
  profile, terminal, toolbarRef,
}: {
  profile: string
  terminal: TerminalDrawerState
  toolbarRef: (el: HTMLDivElement | null) => void
}) {
  const isSplit = terminal.splitSlot !== null
  const focusedSlot = isSplit && terminal.focusedPane === 'split' ? terminal.splitSlot : terminal.activeSlot
  return (
    <header
      data-terminal-header
      className="flex h-8.5 shrink-0 items-center justify-between gap-1 border-b border-border/60 bg-sidebar pe-2"
    >
      <div className="flex h-full min-w-0 flex-1 items-stretch">
        <div
          role="tablist"
          aria-label={t('Terminal tabs')}
          className="flex h-full min-w-0 items-stretch overflow-x-auto [scrollbar-width:none]"
        >
          {terminal.tabs.map(slot => {
            const title = terminalTitle(slot)
            const visible = slot === terminal.activeSlot || slot === terminal.splitSlot
            const focused = slot === focusedSlot
            return (
              <ClosableTab
                key={slot}
                look="editor"
                active={visible}
                quiet={isSplit && !focused}
                data-terminal-tab={slot}
                closeLabel={t('Close “{name}”', { name: title })}
                onActivate={() => workspaces.selectTerminal(profile, slot)}
                onClose={() => closeTerminalTab(profile, slot)}
              >
                <SquareTerminalIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
                <span className="truncate">{title}</span>
              </ClosableTab>
            )
          })}
        </div>
        <div className="flex shrink-0 items-center px-1">
          <IconButton label={t('New terminal')} onClick={() => workspaces.newTerminal(profile)}>
            <PlusIcon aria-hidden />
          </IconButton>
        </div>
      </div>
      <div className="flex shrink-0 items-center gap-0.5">
        {!isSplit ? <div ref={toolbarRef} className="flex items-center gap-0.5" /> : null}
        <IconButton
          label={isSplit ? t('Unsplit terminal') : t('Split terminal')}
          aria-pressed={isSplit}
          data-pressed={isSplit ? '' : undefined}
          onClick={() => workspaces.toggleSplitTerminal(profile)}
        >
          <Columns2Icon aria-hidden />
        </IconButton>
        <IconButton
          label={terminal.maximized ? t('Restore terminal size') : t('Maximize terminal')}
          aria-pressed={terminal.maximized}
          data-pressed={terminal.maximized ? '' : undefined}
          onClick={() => workspaces.toggleMaximizeTerminal(profile)}
        >
          {terminal.maximized ? <Minimize2Icon aria-hidden /> : <Maximize2Icon aria-hidden />}
        </IconButton>
        <IconButton label={t('Hide terminal')} onClick={() => workspaces.hideTerminal(profile)}>
          <XIcon aria-hidden />
        </IconButton>
      </div>
    </header>
  )
}

export function TerminalDrawer({ profile, terminal }: {
  profile: string
  terminal: TerminalDrawerState
}) {
  const drawerRef = useRef<HTMLElement | null>(null)
  const [singleToolbar, setSingleToolbar] = useState<HTMLDivElement | null>(null)
  const state = useProfileState(profile)
  const autoStarting = useTerminalAutoStarting(profile)
  const heightPx = useTerminalHeight()

  useEffect(() => {
    if (state && state !== 'stopped' && state !== 'failed') clearTerminalAutoStart(profile)
  }, [profile, state])

  if (!terminal.open) return null

  const running = state === 'running'
  const starting = !running && (state === 'starting' || autoStarting)
  const isSplit = terminal.splitSlot !== null
  const activeSlot = terminal.tabs.includes(terminal.activeSlot) ? terminal.activeSlot : (terminal.tabs[0] ?? 1)
  const onStart = () => {
    if (state === 'stopped' || state === 'failed') startMachineForTerminal(profile)
    else startMachineWithCheck(profile).catch(showError)
  }
  const onOpenOutside = () => { api.openInTerminal(profile).catch(showError) }

  return (
    <section
      ref={drawerRef}
      aria-label={t('Terminal')}
      data-terminal-drawer
      data-terminal-maximized={terminal.maximized ? '' : undefined}
      style={terminal.maximized ? undefined : { height: `${heightPx || DEFAULT_TERMINAL_HEIGHT}px`, maxHeight: '75%' }}
      className={cn(
        'flex min-h-0 min-w-0 flex-col bg-background animate-sheet-up motion-reduce:animate-none',
        terminal.maximized ? 'flex-1' : 'shrink-0 border-t border-border/60',
      )}
    >
      {!terminal.maximized ? <TerminalHeightHandle heightPx={heightPx} drawerRef={drawerRef} /> : null}
      <TerminalHeader profile={profile} terminal={terminal} toolbarRef={setSingleToolbar} />
      {isSplit && terminal.splitSlot !== null ? (
        <div data-terminal-split className="grid min-h-0 flex-1 grid-cols-2 divide-x divide-border/60">
          <SplitTerminalCell
            profile={profile}
            slot={activeSlot}
            pane="primary"
            focused={terminal.focusedPane === 'primary'}
            running={running}
            starting={starting}
            onStart={onStart}
            onOpenOutside={onOpenOutside}
          />
          <SplitTerminalCell
            profile={profile}
            slot={terminal.splitSlot}
            pane="split"
            focused={terminal.focusedPane === 'split'}
            running={running}
            starting={starting}
            onStart={onStart}
            onOpenOutside={onOpenOutside}
          />
        </div>
      ) : (
        <div data-terminal-pane="primary" data-terminal-slot={activeSlot} className="flex min-h-0 min-w-0 flex-1 flex-col">
          <Suspense fallback={<Skeleton className="m-2 min-h-0 flex-1" />}>
            <TerminalPane
              key={`${profile}:${activeSlot}`}
              profileId={profile}
              slot={activeSlot}
              title={terminalTitle(activeSlot)}
              running={running}
              starting={starting}
              controls={{ focused: true, onFocus: noop, toolbar: singleToolbar }}
              onStart={onStart}
              onOpenOutside={onOpenOutside}
            />
          </Suspense>
        </div>
      )}
    </section>
  )
}
