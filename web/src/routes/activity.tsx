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
            <Button variant="secondary" size="sm" aria-pressed={live} onClick={() => setLive((value) => !value)}>
              <span
                aria-hidden="true"
                className={cn('size-1.5 rounded-full', live ? 'animate-pulse bg-success' : 'bg-muted-foreground')}
              />
              {t('activity.live')}
            </Button>
          </div>
        }
      />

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
              <Button variant="secondary" size="sm" onClick={() => void query.refetch()}>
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
