import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { toast } from 'sonner'

import { ErrorState, FailureAlert } from '@/components/query-states'
import { StatusBadge } from '@/components/status-badge'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { getDisplayPolicy, updateDisplayPolicy, type RestoreInResponses } from '@/lib/api'
import { toastError } from '@/lib/toast'

function PoliciesPage() {
  const client = useQueryClient()
  const query = useQuery({ queryKey: ['display-policy'], queryFn: getDisplayPolicy, retry: false })
  const update = useMutation({
    mutationFn: (restore: RestoreInResponses) => updateDisplayPolicy(restore),
    onSuccess: () => {
      toast.success('Display policy saved.')
      return client.invalidateQueries({ queryKey: ['display-policy'] })
    },
    onError: (error) => toastError(error),
  })

  const displayOnly = query.data?.restore_in_responses === 'display_only'

  return (
    <div className="space-y-6">
      <Card>
        {query.isPending ? (
          <CardContent className="space-y-3" aria-busy="true">
            <Skeleton className="h-5 w-64" />
            <Skeleton className="h-4 w-full max-w-xl" />
            <Skeleton className="h-4 w-full max-w-md" />
          </CardContent>
        ) : query.isError ? (
          <ErrorState error={query.error} subject="policies" onRetry={() => void query.refetch()} />
        ) : (
          <CardContent className="flex items-start justify-between gap-6">
            <div className="min-w-0 space-y-2">
              <div className="flex flex-wrap items-center gap-2">
                <h2 id="restore-title" className="text-base font-semibold">
                  Restore reversible values in responses
                </h2>
                <StatusBadge tone={displayOnly ? 'warning' : 'neutral'}>
                  {displayOnly ? 'display only' : 'never'}
                </StatusBadge>
              </div>
              <p id="restore-help" className="max-w-2xl text-[13px] text-muted-foreground">
                Display only puts reversible values back on this screen so you can read them. Use-only and redacted
                values are never restored.
              </p>
              <p className="max-w-2xl text-[13px] text-warning">
                It only restores reversible values on screen - never into the agent's context.
              </p>
            </div>
            <div className="flex shrink-0 items-center gap-2 pt-1">
              {update.isPending ? (
                <span className="flex items-center gap-1.5 text-xs text-faint">
                  <Spinner className="size-3" />
                  Saving...
                </span>
              ) : null}
              <Switch
                checked={displayOnly}
                onCheckedChange={(next) => update.mutate(next ? 'display_only' : 'never')}
                disabled={update.isPending}
                aria-labelledby="restore-title"
                aria-describedby="restore-help"
              />
            </div>
          </CardContent>
        )}
      </Card>

      {update.isError ? <FailureAlert error={update.error} /> : null}
    </div>
  )
}

export { PoliciesPage }
