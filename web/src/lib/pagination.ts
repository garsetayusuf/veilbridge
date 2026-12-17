import { useState } from 'react'

export interface Pagination {
  page: number
  pageCount: number
  start: number
  end: number
  setPage: (page: number) => void
}

/**
 * Client-side pagination over already-fetched items. The page is derived from the reset
 * key (filters, page size), so changing a filter shows page 1 without an effect.
 */
export function usePagination(itemCount: number, pageSize: number, resetKey = ''): Pagination {
  const key = `${resetKey}:${pageSize}`
  const [state, setState] = useState({ key, page: 1 })
  const pageCount = Math.max(1, Math.ceil(itemCount / pageSize))
  const page = Math.min(state.key === key ? state.page : 1, pageCount)
  const start = (page - 1) * pageSize

  return {
    page,
    pageCount,
    start,
    end: Math.min(start + pageSize, itemCount),
    setPage: (next: number) => setState({ key, page: next }),
  }
}
