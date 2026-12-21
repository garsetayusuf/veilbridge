import { useState } from 'react'

import { useQuery } from '@tanstack/react-query'
import { ShieldCheck } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { LinesList } from '@/components/lines-list'
import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { getActivity } from '@/lib/api'
import i18n from '@/lib/i18n'
import { cn } from '@/lib/utils'

function ActivityPage() {
  const { t } = useTranslation()
  const [live, setLive] = useState(true)
  const query = useQuery({
    queryKey: ['activity'],
    queryFn: getActivity,
    retry: false,
    refetchInterval: live ? 5_000 : false,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  return (
    <div className="space-y-6">
      <PageHeader
        page="/activity"
        actions={
          <div className="flex items-center gap-3">
            {query.dataUpdatedAt ? (
              <span className="text-xs text-faint">
                {t('activity.updated', { time: new Date(query.dataUpdatedAt).toLocaleTimeString() })}
              </span>
            ) : null}
            <Button variant="outline" size="sm" aria-pressed={live} onClick={() => setLive((value) => !value)}>
              <span
                aria-hidden="true"
                className={cn('size-1.5 rounded-full', live ? 'bg-success' : 'bg-muted-foreground')}
              />
              {t('activity.live')}
            </Button>
          </div>
        }
      />

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label={t('activity.subject')} />
        ) : query.data ? (
          <LinesList
            lines={query.data.lines}
            listLabel={t('activity.listLabel')}
            searchPlaceholder={i18n.t('activity.searchPlaceholder')}
            icon={<ShieldCheck className="size-5 text-muted-foreground" aria-hidden="true" />}
            emptyTitle={t('activity.emptyTitle')}
            emptyBody={t('activity.emptyBody')}
            emptyAction={
              <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                {t('common.refresh')}
              </Button>
            }
          />
        ) : (
          <ErrorState error={query.error} subject={t('activity.subject')} onRetry={() => void query.refetch()} />
        )}
      </Card>
    </div>
  )
}

export { ActivityPage }
