import { useQuery } from '@tanstack/react-query'
import { ScrollText } from 'lucide-react'

import { LinesList } from '@/components/lines-list'
import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { getAudit } from '@/lib/api'
import i18n from '@/lib/i18n'

function AuditPage() {
  const query = useQuery({
    queryKey: ['audit'],
    queryFn: getAudit,
    retry: false,
    refetchInterval: 10_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  return (
    <div className="space-y-6">
      <PageHeader page="/audit" />

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label="audit lines" />
        ) : query.data ? (
          <LinesList
            lines={query.data.lines}
            listLabel="Audit lines"
            searchPlaceholder={i18n.t('audit.searchPlaceholder')}
            icon={<ScrollText className="size-5 text-muted-foreground" aria-hidden="true" />}
            emptyTitle="No audit events yet"
            emptyBody="Auth events and refusals appear here, newest first - names and reasons only, never a value."
            emptyAction={
              <Button variant="secondary" size="sm" onClick={() => void query.refetch()}>
                Refresh
              </Button>
            }
          />
        ) : (
          <ErrorState error={query.error} subject="the audit log" onRetry={() => void query.refetch()} />
        )}
      </Card>
    </div>
  )
}

export { AuditPage }
