import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { ShieldCheck } from 'lucide-react'
import { useTranslation } from 'react-i18next'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { decideApproval, getApprovals, type ApprovalView } from '@/lib/api'
import { toastError } from '@/lib/toast'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const statusTones: Record<ApprovalView['status'], Tone> = {
  pending: 'warning',
  approved: 'success',
  denied: 'danger',
  expired: 'neutral',
}

function ApprovalsPage() {
  const { t } = useTranslation()
  const query = useQuery({
    queryKey: ['approvals'],
    queryFn: getApprovals,
    retry: false,
    refetchInterval: 3_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  const approvals = query.data?.approvals ?? []

  return (
    <div className="space-y-6">
      <PageHeader page="/approvals" />

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label={t('approvals.loading')} />
        ) : query.data ? (
          approvals.length === 0 ? (
            <EmptyState
              icon={<ShieldCheck className="size-5 text-muted-foreground" aria-hidden="true" />}
              title={t('approvals.emptyTitle')}
              body={t('approvals.emptyBody')}
              action={
                <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                  {t('common.refresh')}
                </Button>
              }
            />
          ) : (
            <Table className="min-w-[860px]">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead className={headClass}>{t('approvals.colId')}</TableHead>
                  <TableHead className={headClass}>{t('approvals.colStatus')}</TableHead>
                  <TableHead className={headClass}>{t('approvals.colCommand')}</TableHead>
                  <TableHead className={headClass}>{t('approvals.colSession')}</TableHead>
                  <TableHead className={headClass}>{t('approvals.colEnv')}</TableHead>
                  <TableHead className={headClass}>{t('approvals.colCreated')}</TableHead>
                  <TableHead className={`${headClass} text-right`}>{t('approvals.colActions')}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {approvals.map((approval) => (
                  <ApprovalRow key={approval.id} approval={approval} />
                ))}
              </TableBody>
            </Table>
          )
        ) : (
          <ErrorState error={query.error} subject={t('approvals.subject')} onRetry={() => void query.refetch()} />
        )}
      </Card>
    </div>
  )
}

function ApprovalRow({ approval }: { approval: ApprovalView }) {
  const { t, i18n } = useTranslation()
  const client = useQueryClient()

  const decide = useMutation({
    mutationFn: (approve: boolean) => decideApproval(approval.id, approve),
    onSuccess: (_data, approve) => {
      toast.success(t(approve ? 'approvals.approvedToast' : 'approvals.deniedToast'))
      return client.invalidateQueries({ queryKey: ['approvals'] })
    },
    onError: (error, approve) => toastError(error, () => decide.mutate(approve)),
  })

  const created = toDate(approval.created_at)
  const pending = approval.status === 'pending'

  return (
    <TableRow className="hover:bg-surface-raised">
      <TableCell className="px-4 font-mono text-[13px] tabular-nums">{approval.id}</TableCell>
      <TableCell className="px-4">
        <StatusBadge tone={statusTones[approval.status] ?? 'neutral'}>
          {t(`approvals.status.${approval.status}`, { defaultValue: approval.status })}
        </StatusBadge>
      </TableCell>
      <TableCell className="max-w-72 truncate px-4 font-mono text-[13px]" title={approval.command}>
        {approval.command || '—'}
      </TableCell>
      <TableCell
        className="max-w-56 truncate px-4 font-mono text-[13px] text-muted-foreground"
        title={approval.session}
      >
        {approval.session || '—'}
      </TableCell>
      <TableCell className="max-w-48 truncate px-4 font-mono text-xs text-muted-foreground" title={approval.env.join(', ')}>
        {approval.env.length > 0 ? approval.env.join(', ') : '—'}
      </TableCell>
      <TableCell className="px-4 text-[13px] text-muted-foreground" title={created ? created.toLocaleString() : undefined}>
        {created ? relative(created, i18n.language, t('common.now')) : '—'}
      </TableCell>
      <TableCell className="px-4 text-right">
        {pending ? (
          <span className="flex justify-end gap-2">
            <Button
              size="sm"
              onClick={() => decide.mutate(true)}
              loading={decide.isPending && decide.variables === true}
              disabled={decide.isPending}
              aria-label={t('approvals.approveNamed', { id: approval.id })}
            >
              {t('approvals.approve')}
            </Button>
            <Button
              size="sm"
              variant="outline"
              onClick={() => decide.mutate(false)}
              loading={decide.isPending && decide.variables === false}
              disabled={decide.isPending}
              aria-label={t('approvals.denyNamed', { id: approval.id })}
            >
              {t('approvals.deny')}
            </Button>
          </span>
        ) : (
          <span className="text-xs text-faint">—</span>
        )}
      </TableCell>
    </TableRow>
  )
}

function toDate(value: number): Date | null {
  const date = new Date(value < 1e12 ? value * 1000 : value)
  return Number.isNaN(date.getTime()) ? null : date
}

function relative(when: Date, language: string, now: string): string {
  const seconds = Math.round((when.getTime() - Date.now()) / 1000)
  if (Math.abs(seconds) < 45) return now
  const formatter = new Intl.RelativeTimeFormat(language, { numeric: 'auto' })
  const minutes = Math.round(seconds / 60)
  if (Math.abs(minutes) < 60) return formatter.format(minutes, 'minute')
  const hours = Math.round(minutes / 60)
  if (Math.abs(hours) < 24) return formatter.format(hours, 'hour')
  return formatter.format(Math.round(hours / 24), 'day')
}

export { ApprovalsPage }
