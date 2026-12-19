/* Compact Geist pagination footer and height-stable body wrapper shared across
   inline cards and full-workspace lists: range summary (`1–5 / 13`) on the left,
   previous/next icon buttons and numbered page buttons with smart ellipses on
   the right. Switching pages keeps both the list body height and the bar's
   viewport Y coordinate fixed so repeated clicks never jump. */
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { ChevronLeftIcon, ChevronRightIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { clampPage, paginationTokens } from '~/shared/lib/pagination'
import { Button, IconButton } from '~/shared/ui/button'

function findScrollParent(el: HTMLElement | null): HTMLElement | null {
  let fallback: HTMLElement | null = null
  let cur = el?.parentElement ?? null
  while (cur) {
    const overflowY = window.getComputedStyle(cur).overflowY
    if (overflowY === 'auto' || overflowY === 'scroll' || overflowY === 'overlay') {
      if (cur.scrollHeight > cur.clientHeight) return cur
      if (!fallback) fallback = cur
    }
    cur = cur.parentElement
  }
  return fallback ?? (document.scrollingElement instanceof HTMLElement ? document.scrollingElement : null)
}

/** Keeps a paginated list's height steady across page turns (especially short
 *  last pages) by remembering the full-page height until pagination ends or
 *  `resetKey` changes. */
export function PaginatedBody({
  active,
  isFullPage = false,
  suspendLock = false,
  page,
  resetKey,
  divided = false,
  className,
  children,
}: {
  /** Whether pagination is active (`totalPages > 1`); height lock clears when `false`. */
  active: boolean
  /** True when the current page holds a full page of rows. */
  isFullPage?: boolean
  /** Pause height measurement while inline row details are expanded. */
  suspendLock?: boolean
  /** Current 1-based page number so full pages re-measure across turns. */
  page?: number
  /** Change when profile, search query, or filter changes to clear locked height. */
  resetKey?: string | number
  /** Apply `.stage-panel-divided` hairlines and SettingsGroup row alignment inside. */
  divided?: boolean
  className?: string
  children: ReactNode
}) {
  const ref = useRef<HTMLDivElement | null>(null)
  const lockedRef = useRef<{ key: string | number | undefined; width: number; height: number } | null>(null)
  const [locked, setLocked] = useState<{ key: string | number | undefined; width: number; height: number } | null>(null)
  const [resizeSeq, setResizeSeq] = useState(0)

  useEffect(() => {
    const el = ref.current
    if (!active || !el || typeof ResizeObserver === 'undefined') return
    let lastWidth = Math.round(el.getBoundingClientRect().width)
    const ro = new ResizeObserver(entries => {
      const entry = entries[0]
      if (!entry) return
      const nextWidth = Math.round(entry.contentRect.width)
      if (nextWidth > 0 && nextWidth !== lastWidth) {
        lastWidth = nextWidth
        lockedRef.current = null
        setLocked(null)
        setResizeSeq(n => n + 1)
      }
    })
    ro.observe(el)
    return () => ro.disconnect()
  }, [active, resetKey])

  useLayoutEffect(() => {
    const el = ref.current
    if (!active) { lockedRef.current = null; return }
    if (!isFullPage || suspendLock || !el) return
    const width = Math.round(el.getBoundingClientRect().width)
    const prev = lockedRef.current
    const widthChanged = prev !== null && prev.key === resetKey && prev.width !== width
    let savedMinHeight: string | null = null
    if (widthChanged && el.style.minHeight) {
      savedMinHeight = el.style.minHeight
      el.style.minHeight = ''
    }
    const measured = Math.ceil(el.getBoundingClientRect().height)
    if (savedMinHeight !== null) el.style.minHeight = savedMinHeight
    if (!(measured > 0)) return
    const sameContext = prev !== null && prev.key === resetKey && prev.width === width
    const nextHeight = sameContext ? Math.max(prev.height, measured) : measured
    if (sameContext && prev.height === nextHeight) return
    const next = { key: resetKey, width, height: nextHeight }
    lockedRef.current = next
    setLocked(next)
  }, [active, isFullPage, suspendLock, page, resetKey, resizeSeq])

  const minHeight = active && locked && locked.key === resetKey ? locked.height : undefined

  return (
    <div
      ref={ref}
      data-slot="paginated-body"
      className={cn(
        divided && 'stage-panel-divided [&>[data-slot=settings-row]]:rounded-none [&>[data-slot=settings-row]]:px-4',
        className,
      )}
      style={minHeight !== undefined ? { minHeight } : undefined}
    >
      {children}
    </div>
  )
}

export function PaginationBar({
  page,
  totalPages,
  from,
  to,
  total,
  label,
  onPage,
}: {
  page: number
  totalPages: number
  from: number
  to: number
  total: number
  label: string
  onPage: (page: number) => void
}) {
  const barRef = useRef<HTMLDivElement | null>(null)
  const anchorRef = useRef<{ top: number; scroller: HTMLElement | null } | null>(null)

  useLayoutEffect(() => {
    const anchor = anchorRef.current
    anchorRef.current = null
    if (!anchor || !barRef.current || !anchor.scroller) return
    const delta = barRef.current.getBoundingClientRect().top - anchor.top
    if (Math.abs(delta) > 0.5) {
      anchor.scroller.scrollTop += delta
    }
  }, [page])

  if (totalPages <= 1) return null

  const go = (target: number) => {
    const next = clampPage(target, totalPages)
    if (next === page) return
    const bar = barRef.current
    if (bar) {
      anchorRef.current = {
        top: bar.getBoundingClientRect().top,
        scroller: findScrollParent(bar),
      }
    }
    onPage(next)
  }

  const tokens = paginationTokens(page, totalPages)
  return (
    <div ref={barRef} data-slot="pagination-bar" className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 px-3 py-2 sm:px-4">
      <span className="text-xs text-muted-foreground tabular-nums">
        {`${from}–${to} / ${total}`}
      </span>
      <nav aria-label={label} className="flex items-center gap-1">
        <IconButton
          label={t('Previous page')}
          disabled={page <= 1}
          onClick={() => go(page - 1)}
        >
          <ChevronLeftIcon aria-hidden />
        </IconButton>
        {tokens.map((token, i) => (token === 'ellipsis' ? (
          <span
            key={`ellipsis-${i}`}
            aria-hidden="true"
            className="inline-flex h-6 w-7 items-center justify-center text-xs text-muted-foreground select-none"
          >
            …
          </span>
        ) : (
          <Button
            key={token}
            size="xs"
            variant={token === page ? 'outline' : 'ghost-muted'}
            aria-current={token === page ? 'page' : undefined}
            aria-label={t('Page {page}', { page: token })}
            data-pressed={token === page ? '' : undefined}
            className="min-w-7 px-1 tabular-nums"
            onClick={() => go(token)}
          >
            {token}
          </Button>
        )))}
        <IconButton
          label={t('Next page')}
          disabled={page >= totalPages}
          onClick={() => go(page + 1)}
        >
          <ChevronRightIcon aria-hidden />
        </IconButton>
      </nav>
    </div>
  )
}
