import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Copy } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState } from '@/components/query-states'
import { StatusBadge } from '@/components/status-badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Spinner } from '@/components/ui/spinner'
import { Switch } from '@/components/ui/switch'
import { getDisplayPolicy, updateDisplayPolicy, type RestoreInResponses } from '@/lib/api'
import i18n from '@/lib/i18n'
import { toastError } from '@/lib/toast'

function PoliciesPage() {
  const client = useQueryClient()
  const query = useQuery({ queryKey: ['display-policy'], queryFn: getDisplayPolicy, retry: false })
  const update = useMutation({
    mutationFn: (restore: RestoreInResponses) => updateDisplayPolicy(restore),
    onSuccess: () => {
      toast.success(i18n.t('toast.displayPolicySaved'))
      return client.invalidateQueries({ queryKey: ['display-policy'] })
    },
    onError: (error, variables) => toastError(error, () => update.mutate(variables)),
  })

  const displayOnly = query.data?.restore_in_responses === 'display_only'

  return (
    <div className="space-y-6">
      <PageHeader page="/policies" />

      <section aria-labelledby="display-heading" className="space-y-3">
        <h2 id="display-heading" className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
          {i18n.t('policies.display')}
        </h2>
        <Card>
          {query.isPending ? (
            <CardContent className="space-y-3" aria-busy="true">
              <Skeleton className="h-5 w-64" />
              <Skeleton className="h-4 w-full max-w-xl" />
              <Skeleton className="h-4 w-full max-w-md" />
            </CardContent>
          ) : query.isError && !query.data ? (
            <ErrorState error={query.error} subject="policies" onRetry={() => void query.refetch()} />
          ) : (
            <CardContent className="flex items-start justify-between gap-6">
              <div className="min-w-0 space-y-2">
                <div className="flex flex-wrap items-center gap-2">
                  <h3 id="restore-title" className="text-base font-semibold">
                    {i18n.t('policies.restoreTitle')}
                  </h3>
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
                    {i18n.t('policies.saving')}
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
      </section>

      <Card>
        <CardContent className="flex items-start justify-between gap-6">
          <div className="min-w-0 space-y-2">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="text-base font-semibold">{i18n.t('policies.failClosedTitle')}</h3>
              <StatusBadge tone="success">{i18n.t('policies.locked')}</StatusBadge>
            </div>
            <p className="max-w-2xl text-[13px] text-muted-foreground">{i18n.t('policies.failClosedBody')}</p>
          </div>
          <Switch checked onCheckedChange={() => {}} disabled aria-label={i18n.t('policies.failClosedTitle')} />
        </CardContent>
      </Card>

      <section aria-labelledby="config-heading" className="space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h2 id="config-heading" className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
            {i18n.t('policies.effectiveConfig')}
          </h2>
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              void navigator.clipboard
                .writeText(`fail_closed: on (locked)\nrestore_in_responses: ${query.data?.restore_in_responses ?? 'unknown'}`)
                .then(() => toast.success(i18n.t('common.copied')))
                .catch(() => toast.error(i18n.t('errors.requestFailed')))
            }}
          >
            <Copy className="size-3.5" aria-hidden="true" />
            {i18n.t('common.copy')}
          </Button>
        </div>
        <Card>
          <CardContent>
            <dl className="grid grid-cols-[auto_1fr] gap-x-8 gap-y-1.5 font-mono text-[13px]">
              <dt className="text-muted-foreground">fail_closed</dt>
              <dd>{i18n.t('policies.lockedOn')}</dd>
              <dt className="text-muted-foreground">restore_in_responses</dt>
              <dd>{query.data?.restore_in_responses ?? '—'}</dd>
            </dl>
          </CardContent>
        </Card>
        <p className="text-xs text-muted-foreground">
          Not configurable from the dashboard yet: gateway, egress, personal data. Fail closed is locked on by design -
          the agent is blocked when the daemon cannot answer.
        </p>
      </section>
    </div>
  )
}

export { PoliciesPage }
