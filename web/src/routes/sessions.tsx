import { useState } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Users } from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { JsonDialog } from '@/components/json-dialog'
import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { getSessions, type SessionEntry } from '@/lib/api'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

function SessionsPage() {
  const { t } = useTranslation()
  const query = useQuery({
    queryKey: ['sessions'],
    queryFn: getSessions,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })

  const [inspect, setInspect] = useState<SessionEntry | null>(null)
  const sessions = query.data?.sessions ?? []

  return (
    <div className="space-y-6">
      <PageHeader page="/sessions" />

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label={t('sessions.loading')} />
        ) : query.data ? (
          sessions.length === 0 ? (
            <EmptyState
              icon={<Users className="size-5 text-muted-foreground" aria-hidden="true" />}
              title={t('sessions.emptyTitle')}
              body={t('sessions.emptyBody')}
              action={
                <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                  {t('common.refresh')}
                </Button>
              }
            />
          ) : (
            <Table className="min-w-[720px]">
              <TableHeader>
                <TableRow className="hover:bg-transparent">
                  <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{t('sessions.colSession')}</TableHead>
                  <TableHead className={headClass}>{t('sessions.colProject')}</TableHead>
                  <TableHead className={headClass}>{t('sessions.colFirstSeen')}</TableHead>
                  <TableHead className={headClass}>{t('sessions.colLastSeen')}</TableHead>
                  <TableHead className={`${headClass} text-right`}>{t('sessions.colRequests')}</TableHead>
                </TableRow>
              </TableHeader>
              <TableBody>
                {sessions.map((session) => (
                  <SessionRow
                    key={`${session.session}-${session.project}`}
                    session={session}
                    onInspect={setInspect}
                  />
                ))}
              </TableBody>
            </Table>
          )
        ) : (
          <ErrorState error={query.error} subject={t('sessions.subject')} onRetry={() => void query.refetch()} />
        )}
      </Card>

      <JsonDialog
        open={inspect !== null}
        onClose={() => setInspect(null)}
        title={t('sessions.detailsTitle')}
        data={inspect}
      />
    </div>
  )
}

function SessionRow({ session, onInspect }: { session: SessionEntry; onInspect: (session: SessionEntry) => void }) {
  const { t, i18n } = useTranslation()
  const first = toDate(session.first_seen)
  const last = toDate(session.last_seen)

  return (
    <TableRow
      className="h-12 cursor-pointer hover:bg-surface-raised focus-visible:ring-2 focus-visible:ring-ring focus-visible:outline-none focus-visible:ring-inset"
      tabIndex={0}
      role="button"
      aria-label={t('sessions.viewDetails', { session: session.session })}
      onClick={() => onInspect(session)}
      onKeyDown={(event) => {
        if (event.key === 'Enter' || event.key === ' ') {
          event.preventDefault()
          onInspect(session)
        }
      }}
    >
      <TableCell className="max-w-56 truncate px-4 font-mono text-[13px]" title={session.session}>
        {session.session}
      </TableCell>
      <TableCell className="max-w-56 truncate px-4 font-mono text-[13px] text-muted-foreground" title={session.project}>
        {session.project || '-'}
      </TableCell>
      <TableCell className="px-4 font-mono text-xs text-muted-foreground">{first ? first.toLocaleString() : '-'}</TableCell>
      <TableCell
        className="px-4 text-[13px] text-muted-foreground"
        title={last ? last.toLocaleString() : undefined}
      >
        {last ? relative(last, i18n.language, t('common.now')) : '-'}
      </TableCell>
      <TableCell className="px-4 text-right font-mono text-[13px] tabular-nums">{session.requests}</TableCell>
    </TableRow>
  )
}

function toDate(value: number | string): Date | null {
  if (typeof value === 'number') return new Date(value < 1e12 ? value * 1000 : value)
  const parsed = new Date(value)
  return Number.isNaN(parsed.getTime()) ? null : parsed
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

export { SessionsPage }
