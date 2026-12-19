/* Pure pagination math shared across paginated cards and full-workspace views:
   page count, clamping, slicing without empty out-of-range pages, and compact
   Geist page number tokens with smart ellipses. */

/** Rows shown per page inside inline profile cards (Events, Agent access, Connections). */
export const INLINE_PAGE_SIZE = 5

/** Rows shown per page inside full-workspace filtered views. */
export const FULL_PAGE_SIZE = 20

/** Maximum page count shown in full without ellipsis (matches fixed 7-slot bar). */
const FULL_PAGE_LIST_LIMIT = 7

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

/** Fixed-slot compact pagination tokens so Previous/Next controls never shift
 *  horizontally across page turns: `[1..total]` when `total <= 7`, and always
 *  exactly 7 tokens when `total > 7`. */
export function paginationTokens(current: number, totalPages: number): PageToken[] {
  const total = Math.max(1, Math.trunc(totalPages))
  if (total <= FULL_PAGE_LIST_LIMIT) {
    return Array.from({ length: total }, (_, i) => i + 1)
  }
  const safe = clampPage(current, total)
  if (safe <= 4) {
    return [1, 2, 3, 4, 5, 'ellipsis', total]
  }
  if (safe >= total - 3) {
    return [1, 'ellipsis', total - 4, total - 3, total - 2, total - 1, total]
  }
  return [1, 'ellipsis', safe - 1, safe, safe + 1, 'ellipsis', total]
}
