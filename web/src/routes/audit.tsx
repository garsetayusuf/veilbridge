import { useQuery } from '@tanstack/react-query'
import { ScrollText } from 'lucide-react'

import { PageHeader } from '@/components/page-header'
import { LinesList } from '@/components/lines-list'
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
          <LoadingRows label={i18n.t('audit.subject')} />
        ) : query.data ? (
          <LinesList
            lines={query.data.lines}
            listLabel={i18n.t('audit.listLabel')}
            searchPlaceholder={i18n.t('audit.searchPlaceholder')}
            icon={<ScrollText className="size-5 text-muted-foreground" aria-hidden="true" />}
            emptyTitle={i18n.t('audit.emptyTitle')}
            emptyBody={i18n.t('audit.emptyBody')}
            emptyAction={
              <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                {i18n.t('common.refresh')}
              </Button>
            }
          />
        ) : (
          <ErrorState error={query.error} subject={i18n.t('audit.subject')} onRetry={() => void query.refetch()} />
        )}
      </Card>
    </div>
  )
}

export { AuditPage }
