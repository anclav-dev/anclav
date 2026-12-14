/* Pure pagination math shared across paginated cards and full-workspace views:
   page count, clamping, slicing without empty out-of-range pages, and compact
   Geist page number tokens with smart ellipses. */

/** Rows shown per page inside inline profile cards (Events, Agent access, Connections). */
export const INLINE_PAGE_SIZE = 5

/** Rows shown per page inside full-workspace filtered views. */
export const FULL_PAGE_SIZE = 20

/** Maximum page count shown in full without ellipsis. */
const FULL_PAGE_LIST_LIMIT = 5

export type PageToken = number | 'ellipsis'

/** Total number of pages for `total` rows (always at least 1). */
export function pageCount(total: number, pageSize = INLINE_PAGE_SIZE): number {
  return Math.max(1, Math.ceil(Math.max(0, total) / pageSize))
}

/** Clamps a 1-based page number to `[1, totalPages]`. */
export function clampPage(page: number, totalPages: number): number {
  return Math.min(Math.max(1, Math.trunc(page)), Math.max(1, totalPages))
}

/** Slices `rows` for 1-based `page` after clamping so a non-empty list never
 *  yields an empty page. */
export function slicePage<T>(rows: readonly T[], page: number, pageSize = INLINE_PAGE_SIZE): {
  items: T[]
  page: number
  totalPages: number
  from: number
  to: number
} {
  const totalPages = pageCount(rows.length, pageSize)
  const safePage = clampPage(page, totalPages)
  const start = (safePage - 1) * pageSize
  const items = rows.slice(start, start + pageSize)
  const from = items.length === 0 ? 0 : start + 1
  const to = start + items.length
  return { items, page: safePage, totalPages, from, to }
}

/** Compact pagination tokens: `1`, optional `…`, `current - 1..current + 1`,
 *  optional `…`, `totalPages` — never hiding just one page behind an ellipsis. */
export function paginationTokens(current: number, totalPages: number): PageToken[] {
  const total = Math.max(1, Math.trunc(totalPages))
  if (total <= FULL_PAGE_LIST_LIMIT) {
    return Array.from({ length: total }, (_, i) => i + 1)
  }
  const safe = clampPage(current, total)
  const kept = new Set<number>([1, total])
  for (let p = safe - 1; p <= safe + 1; p++) {
    if (p >= 1 && p <= total) kept.add(p)
  }
  const sorted = [...kept].sort((a, b) => a - b)
  const out: PageToken[] = []
  for (const p of sorted) {
    const prev = out.at(-1)
    if (typeof prev === 'number') {
      if (p - prev === 2) out.push(prev + 1)
      else if (p - prev > 2) out.push('ellipsis')
    }
    out.push(p)
  }
  return out
}
