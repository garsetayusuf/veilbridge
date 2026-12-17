import { useState, type ReactNode } from 'react'
import { Search } from 'lucide-react'

import { Button } from './ui/button'
import { Input } from './ui/input'

/** A filterable monospace list of daemon-sanitized lines, with empty and no-match states. */
function LinesList({
  lines,
  listLabel,
  filterLabel,
  filterPlaceholder = 'Filter lines...',
  emptyTitle,
  emptyBody,
  emptyAction,
  icon,
}: {
  lines: string[]
  listLabel: string
  filterLabel: string
  filterPlaceholder?: string
  emptyTitle: string
  emptyBody: string
  emptyAction?: ReactNode
  icon: ReactNode
}) {
  const [filter, setFilter] = useState('')
  const needle = filter.trim().toLowerCase()
  const shown = needle ? lines.filter((line) => line.toLowerCase().includes(needle)) : lines

  return (
    <>
      <div className="flex flex-wrap items-center gap-3 border-b border-border px-4 py-3">
        <div className="relative w-full max-w-sm">
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-faint"
          />
          <Input
            aria-label={filterLabel}
            placeholder={filterPlaceholder}
            className="pl-9"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
        </div>
        <p className="text-[13px] text-muted-foreground">
          {shown.length} of {lines.length} lines
        </p>
      </div>

      {lines.length === 0 ? (
        <div className="flex flex-col items-center px-6 py-16 text-center">
          {icon}
          <p className="mt-3 text-base font-semibold">{emptyTitle}</p>
          <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">{emptyBody}</p>
          {emptyAction ? <div className="mt-4">{emptyAction}</div> : null}
        </div>
      ) : shown.length === 0 ? (
        <div className="flex flex-col items-center px-6 py-16 text-center">
          <Search className="size-5 text-muted-foreground" aria-hidden="true" />
          <p className="mt-3 text-base font-semibold">No lines match</p>
          <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
            Nothing here contains "{filter.trim()}".
          </p>
          <Button variant="outline" size="sm" className="mt-3" onClick={() => setFilter('')}>
            Clear filter
          </Button>
        </div>
      ) : (
        <ul aria-label={listLabel} className="divide-y divide-border">
          {shown.map((line, index) => (
            <li
              key={`${index}-${line}`}
              className="px-4 py-2 font-mono text-[13px] leading-5 break-words whitespace-pre-wrap text-muted-foreground hover:bg-surface-raised"
            >
              {line}
            </li>
          ))}
        </ul>
      )}
    </>
  )
}

export { LinesList }
