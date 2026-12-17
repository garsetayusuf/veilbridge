import { useQuery } from '@tanstack/react-query'
import { ScrollText } from 'lucide-react'

import { LinesList } from '@/components/lines-list'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { getAudit } from '@/lib/api'

function AuditPage() {
  const query = useQuery({
    queryKey: ['audit'],
    queryFn: getAudit,
    retry: false,
    refetchInterval: 10_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  return (
    <Card className="overflow-hidden">
      {query.isPending ? (
        <LoadingRows label="audit lines" />
      ) : query.isError ? (
        <ErrorState error={query.error} subject="the audit log" onRetry={() => void query.refetch()} />
      ) : (
        <LinesList
          lines={query.data.lines}
          listLabel="Audit lines"
          filterLabel="Filter audit lines"
          filterPlaceholder="Filter audit lines"
          icon={<ScrollText className="size-5 text-muted-foreground" aria-hidden="true" />}
          emptyTitle="No audit events yet"
          emptyBody="Auth events and refusals appear here, newest first - names and reasons only, never a value."
          emptyAction={
            <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
              Refresh
            </Button>
          }
        />
      )}
    </Card>
  )
}

export { AuditPage }
