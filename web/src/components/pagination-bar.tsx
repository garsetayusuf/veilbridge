import { useTranslation } from 'react-i18next'

import type { Pagination } from '@/lib/pagination'

import {
  Pagination as PaginationRoot,
  PaginationContent,
  PaginationEllipsis,
  PaginationItem,
  PaginationLink,
  PaginationNext,
  PaginationPrevious,
} from './ui/pagination'
import { Select } from './ui/select'

/** Counts, rows-per-page and the page controls under a long list. */
function PaginationBar({
  total,
  pagination,
  pageSize,
  onPageSizeChange,
}: {
  total: number
  pagination: Pagination
  pageSize: number
  onPageSizeChange: (size: number) => void
}) {
  const { t } = useTranslation()

  if (total === 0) return null
  const { page, pageCount, start, end, setPage } = pagination

  return (
    <div className="flex flex-wrap items-center justify-between gap-3 border-t border-border px-4 py-3">
      <div className="flex items-center gap-3 text-[13px] text-muted-foreground">
        <span>{t('common.showing', { from: start + 1, to: end, total })}</span>
        <label className="flex items-center gap-1.5">
          <span className="sr-only">{t('common.rowsPerPage')}</span>
          <Select
            aria-label={t('common.rowsPerPage')}
            className="h-7 w-16 px-2 text-xs"
            value={String(pageSize)}
            onChange={(event) => onPageSizeChange(Number(event.target.value))}
          >
            {[10, 20, 50].map((size) => (
              <option key={size} value={size}>
                {size}
              </option>
            ))}
          </Select>
        </label>
      </div>

      <PaginationRoot className="mx-0 w-auto">
        <PaginationContent>
          <PaginationItem>
            <PaginationPrevious disabled={page <= 1} onClick={() => setPage(page - 1)} />
          </PaginationItem>
          {pageItems(page, pageCount).map((item, index) =>
            item === 'ellipsis' ? (
              <PaginationItem key={`ellipsis-${index}`}>
                <PaginationEllipsis />
              </PaginationItem>
            ) : (
              <PaginationItem key={item}>
                <PaginationLink
                  isActive={item === page}
                  aria-label={t('common.pageNumber', { number: item })}
                  onClick={() => setPage(item)}
                >
                  {item}
                </PaginationLink>
              </PaginationItem>
            ),
          )}
          <PaginationItem>
            <PaginationNext disabled={page >= pageCount} onClick={() => setPage(page + 1)} />
          </PaginationItem>
        </PaginationContent>
      </PaginationRoot>

      <p aria-live="polite" className="sr-only">
        {t('common.pageOf', { page, count: pageCount })}
      </p>
    </div>
  )
}

/** First, last and the current page with a neighbour on each side. */
function pageItems(page: number, pageCount: number): Array<number | 'ellipsis'> {
  if (pageCount <= 7) return Array.from({ length: pageCount }, (_, index) => index + 1)

  const items: Array<number | 'ellipsis'> = [1]
  const from = Math.max(2, page - 1)
  const to = Math.min(pageCount - 1, page + 1)

  if (from > 2) items.push('ellipsis')
  for (let value = from; value <= to; value += 1) items.push(value)
  if (to < pageCount - 1) items.push('ellipsis')
  items.push(pageCount)
  return items
}

export { PaginationBar }
