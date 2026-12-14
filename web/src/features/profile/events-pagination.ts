/* Re-exports shared pure pagination math (`shared/lib/pagination.ts`) with the
   Overview «Events» section's page size. */
export {
  clampPage,
  INLINE_PAGE_SIZE as PAGE_SIZE,
  pageCount,
  paginationTokens,
  slicePage,
  type PageToken,
} from '~/shared/lib/pagination'
