import { useQuery } from '@tanstack/react-query'
import { ShieldCheck } from 'lucide-react'

import { LinesList } from '@/components/lines-list'
import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { getActivity } from '@/lib/api'
import i18n from '@/lib/i18n'

function ActivityPage() {
  const query = useQuery({
    queryKey: ['activity'],
    queryFn: getActivity,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  return (
    <div className="space-y-6">
      <PageHeader page="/activity" />

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label="activity" />
        ) : query.data ? (
          <LinesList
            lines={query.data.lines}
            listLabel="Recent refusals"
            searchPlaceholder={i18n.t('activity.searchPlaceholder')}
            icon={<ShieldCheck className="size-5 text-muted-foreground" aria-hidden="true" />}
            emptyTitle="Nothing refused yet"
            emptyBody="Prompts, files and tool results that Veilbridge stops appear here - names and reasons only, never a value."
            emptyAction={
              <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                Refresh
              </Button>
            }
          />
        ) : (
          <ErrorState error={query.error} subject="activity" onRetry={() => void query.refetch()} />
        )}
      </Card>
    </div>
  )
}

export { ActivityPage }
