/* Compact Geist pagination footer shared across inline cards and full-workspace
   lists: range summary (`1–5 / 13`) on the left, previous/next icon buttons and
   numbered page buttons with smart ellipses on the right. Hidden when there is
   only one page. */
import { ChevronLeftIcon, ChevronRightIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { clampPage, paginationTokens } from '~/shared/lib/pagination'
import { Button, IconButton } from '~/shared/ui/button'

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
  if (totalPages <= 1) return null
  const tokens = paginationTokens(page, totalPages)
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-border/60 px-3 py-2 sm:px-4">
      <span className="text-xs text-muted-foreground tabular-nums">
        {`${from}–${to} / ${total}`}
      </span>
      <nav aria-label={label} className="flex items-center gap-1">
        <IconButton
          label={t('Previous page')}
          disabled={page <= 1}
          onClick={() => onPage(clampPage(page - 1, totalPages))}
        >
          <ChevronLeftIcon aria-hidden />
        </IconButton>
        {tokens.map((token, i) => (token === 'ellipsis' ? (
          <span
            key={`ellipsis-${i}`}
            aria-hidden="true"
            className="inline-flex h-6 min-w-6 items-center justify-center text-xs text-muted-foreground select-none"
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
            className="min-w-6 tabular-nums"
            onClick={() => onPage(clampPage(token, totalPages))}
          >
            {token}
          </Button>
        )))}
        <IconButton
          label={t('Next page')}
          disabled={page >= totalPages}
          onClick={() => onPage(clampPage(page + 1, totalPages))}
        >
          <ChevronRightIcon aria-hidden />
        </IconButton>
      </nav>
    </div>
  )
}
