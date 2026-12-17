import { useState } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Search, ShieldCheck } from 'lucide-react'

import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Input } from '@/components/ui/input'
import { getActivity } from '@/lib/api'

function ActivityPage() {
  const [filter, setFilter] = useState('')
  const query = useQuery({
    queryKey: ['activity'],
    queryFn: getActivity,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  const lines = query.data?.lines ?? []
  const needle = filter.trim().toLowerCase()
  const shown = needle ? lines.filter((line) => line.toLowerCase().includes(needle)) : lines

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative w-full max-w-sm">
          <Search
            aria-hidden="true"
            className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-faint"
          />
          <Input
            aria-label="Filter activity"
            placeholder="Filter lines..."
            className="pl-9"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
        </div>
        {query.data ? (
          <p className="text-[13px] text-muted-foreground">
            {shown.length} of {lines.length} lines
          </p>
        ) : null}
      </div>

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label="activity" />
        ) : query.isError ? (
          <ErrorState error={query.error} subject="activity" onRetry={() => void query.refetch()} />
        ) : lines.length === 0 ? (
          <EmptyState />
        ) : shown.length === 0 ? (
          <NoMatchState filter={filter.trim()} onClear={() => setFilter('')} />
        ) : (
          <ul aria-label="Recent refusals" className="divide-y divide-border">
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
      </Card>
    </div>
  )
}

function EmptyState() {
  return (
    <div className="flex flex-col items-center px-6 py-16 text-center">
      <ShieldCheck className="size-5 text-muted-foreground" aria-hidden="true" />
      <p className="mt-3 text-base font-semibold">Nothing refused yet</p>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
        Prompts, files and tool results that Veilbridge stops appear here - names and reasons only, never a value.
      </p>
    </div>
  )
}

function NoMatchState({ filter, onClear }: { filter: string; onClear: () => void }) {
  return (
    <div className="flex flex-col items-center px-6 py-16 text-center">
      <Search className="size-5 text-muted-foreground" aria-hidden="true" />
      <p className="mt-3 text-base font-semibold">No lines match</p>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
        Nothing in the recent refusals contains "{filter}".
      </p>
      <Button variant="outline" size="sm" className="mt-3" onClick={onClear}>
        Clear filter
      </Button>
    </div>
  )
}

export { ActivityPage }
