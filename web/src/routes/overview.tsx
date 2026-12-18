import { useEffect, useState, type ReactNode } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import { Copy, FileUp, FlaskConical, Plus, ShieldCheck, Wrench } from 'lucide-react'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Skeleton } from '@/components/ui/skeleton'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { getActivity, getAgents } from '@/lib/api'
import { useConnection } from '@/lib/connection'
import i18n from '@/lib/i18n'
import { toast } from 'sonner'
import { formatUptimeCompact } from '@/lib/uptime'

const caption = 'text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'
const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const decisionTones: Record<string, { tone: Tone; labelKey: string }> = {
  protected: { tone: 'success', labelKey: 'common.protected' },
  blocked: { tone: 'danger', labelKey: 'common.blocked' },
  withheld: { tone: 'warning', labelKey: 'common.withheld' },
}

function OverviewPage() {
  const { state, status } = useConnection()
  const activity = useQuery({
    queryKey: ['activity'],
    queryFn: getActivity,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false,
  })
  const agents = useQuery({ queryKey: ['agents'], queryFn: getAgents, retry: false })
  const requests = useSeries(status?.requests)

  const waiting = state === 'connecting'
  const offline = !waiting && state !== 'connected'
  const agentList = agents.data?.agents
  const protectedCount = agentList?.filter((agent) => agent.layer !== null).length

  return (
    <div className="space-y-6">
      <PageHeader page="/" />

      <section aria-label={i18n.t('overview.daemon')} className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
        <DaemonCard state={state} status={status} />
        <StatCard label={i18n.t('overview.secretsKnown')} loading={waiting} value={status?.secrets ?? '—'} hint={i18n.t('overview.namesOnly')} />
        <StatCard label={i18n.t('overview.vaultTokens')} loading={waiting} value={status?.tokens ?? '—'} hint={i18n.t('overview.vaultTokensHint')} />
        <StatCard
          label={i18n.t('overview.agentsProtected')}
          loading={agents.isPending}
          value={protectedCount !== undefined && agentList?.length ? i18n.t('overview.agentsOf', { done: protectedCount, total: agentList.length }) : '—'}
          hint={i18n.t('overview.hooksHint')}
        />
      </section>

      <RequestsCard status={status} values={requests} loading={waiting} />

      {offline ? (
        <Alert tone="danger" title={i18n.t('connection.offline')}>
          <p>{i18n.t('overview.offlineBody')}</p>
          <span className="mt-2 flex items-center gap-2">
            <code className="rounded-sm border border-border bg-background px-1.5 py-0.5 font-mono text-[13px]">
              veilbridge serve daemon
            </code>
            <Button
              variant="ghost"
              size="icon"
              aria-label={i18n.t('common.copy')}
              title={i18n.t('common.copy')}
              onClick={() => {
                void navigator.clipboard
                  .writeText('veilbridge serve daemon')
                  .then(() => toast.success(i18n.t('common.copied')))
                  .catch(() => toast.error(i18n.t('errors.requestFailed')))
              }}
            >
              <Copy />
            </Button>
          </span>
        </Alert>
      ) : null}

      <RecentActivity
        lines={activity.data?.lines}
        loading={activity.isPending}
        error={activity.isError && !activity.data ? activity.error : null}
        onRetry={() => void activity.refetch()}
      />

      <SetupCard
        scope={
          agentList === undefined
            ? 'unreported'
            : agentList.some((agent) => agent.layer === 'managed')
              ? 'managed'
              : agentList.some((agent) => agent.layer === 'user')
                ? 'user'
                : 'none'
        }
        connection={state}
        loading={agents.isPending}
      />

      <QuickActions />
    </div>
  )
}

function DaemonCard({
  state,
  status,
}: {
  state: ReturnType<typeof useConnection>['state']
  status: ReturnType<typeof useConnection>['status']
}) {
  const loading = state === 'connecting'
  const offline = !loading && state !== 'connected'

  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-1.5">
        <p className={caption}>{i18n.t('overview.daemon')}</p>
        {loading ? (
          <>
            <Skeleton className="h-7 w-28" />
            <Skeleton className="h-4 w-20" />
          </>
        ) : (
          <>
            <p
              className={`flex items-center gap-2 text-xl leading-7 font-semibold ${offline ? 'text-danger' : 'text-foreground'}`}
            >
              <span
                aria-hidden="true"
                className={`size-2 shrink-0 rounded-full ${offline ? 'bg-danger' : 'bg-success'}`}
              />
              {offline ? i18n.t('overview.offline') : i18n.t('overview.running')}
            </p>
            {offline ? null : (
              <p className="text-[13px] whitespace-nowrap text-muted-foreground">
                {status ? i18n.t('overview.uptimeLine', { uptime: formatUptimeCompact(status.uptime_secs) }) : '—'}
              </p>
            )}
            {status ? <p className="font-mono text-xs text-faint">v{status.version}</p> : null}
          </>
        )}
      </CardContent>
    </Card>
  )
}

function RequestsCard({
  status,
  values,
  loading,
}: {
  status: ReturnType<typeof useConnection>['status']
  values: number[]
  loading: boolean
}) {
  return (
    <Card>
      <CardContent className="flex min-h-28 flex-wrap items-center justify-between gap-4 py-4">
        <div className="flex min-w-0 items-baseline gap-3">
          {loading ? (
            <Skeleton className="h-8 w-16" />
          ) : (
            <p className="font-mono text-[28px] leading-8 font-semibold tabular-nums">{status?.requests ?? '—'}</p>
          )}
          <p className="truncate text-[13px] text-muted-foreground">{i18n.t('overview.requestSeries')}</p>
        </div>
        <div className="w-full max-w-64">
          <Sparkline values={values} label={i18n.t('overview.requestSeries')} />
        </div>
      </CardContent>
    </Card>
  )
}

function StatCard({
  label,
  value,
  hint,
  badge,
  extra,
  loading,
}: {
  label: string
  value?: string | number
  hint?: string
  badge?: ReactNode
  extra?: ReactNode
  loading: boolean
}) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-1">
        <p className={caption}>{label}</p>
        {loading ? (
          <Skeleton className="h-10 w-24" />
        ) : (
          <p className="font-mono text-[32px] leading-10 font-semibold tabular-nums">{value ?? '—'}</p>
        )}
        {badge}
        {extra}
        {hint ? <p className="truncate text-[13px] text-muted-foreground">{hint}</p> : null}
      </CardContent>
    </Card>
  )
}

function RecentActivity({
  lines,
  loading,
  error,
  onRetry,
}: {
  lines?: string[]
  loading: boolean
  error: unknown
  onRetry: () => void
}) {
  return (
    <Card className="overflow-hidden">
      <div className="flex items-center justify-between gap-3 border-b border-border px-4 py-3">
        <h2 className="text-base font-semibold">{i18n.t('overview.recentActivity')}</h2>
        <Link to="/activity" className="text-[13px] font-medium text-primary hover:underline">
          {i18n.t('overview.viewActivity')}
        </Link>
      </div>
      {loading ? (
        <LoadingRows label="activity" />
      ) : error ? (
        <ErrorState error={error} subject="activity" onRetry={onRetry} />
      ) : !lines || lines.length === 0 ? (
        <EmptyState
          icon={<ShieldCheck className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={i18n.t('overview.noActivity')}
          body={i18n.t('overview.noActivityBody')}
          action={
            <Link to="/activity" className="text-[13px] font-medium text-primary hover:underline">
              {i18n.t('overview.viewActivity')}
            </Link>
          }
          className="py-10"
        />
      ) : (
        <Table className="min-w-[640px]">
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead className={headClass}>{i18n.t('overview.time')}</TableHead>
              <TableHead className={headClass}>{i18n.t('overview.agent')}</TableHead>
              <TableHead className={headClass}>{i18n.t('overview.event')}</TableHead>
              <TableHead className={headClass}>{i18n.t('overview.decision')}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {lines.slice(0, 8).map((line, index) => {
              const entry = parseLine(line)
              const decision = entry.event ? decisionTones[entry.event] : undefined
              return (
                <TableRow key={`${index}-${line}`} className="h-12 hover:bg-surface-raised">
                  <TableCell className="px-4 font-mono text-xs text-faint">{entry.time}</TableCell>
                  <TableCell className="px-4 font-mono text-[13px]">{entry.agent ?? '—'}</TableCell>
                  <TableCell className="px-4 text-[13px] text-muted-foreground">{entry.event ?? '—'}</TableCell>
                  <TableCell className="px-4">
                    {decision ? (
                      <StatusBadge tone={decision.tone}>{i18n.t(decision.labelKey)}</StatusBadge>
                    ) : (
                      <StatusBadge tone="neutral">{entry.event ?? i18n.t('overview.notReported')}</StatusBadge>
                    )}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      )}
    </Card>
  )
}

function SetupCard({
  scope,
  connection,
  loading,
}: {
  scope: 'managed' | 'user' | 'none' | 'unreported'
  connection: ReturnType<typeof useConnection>['state']
  loading: boolean
}) {
  const scopeBadge =
    scope === 'managed'
      ? { tone: 'success' as Tone, label: i18n.t('agents.managed') }
      : scope === 'user'
        ? { tone: 'warning' as Tone, label: i18n.t('agents.user') }
        : scope === 'none'
          ? { tone: 'neutral' as Tone, label: i18n.t('agents.notInstalled') }
          : { tone: 'neutral' as Tone, label: i18n.t('overview.notReported') }
  const reachable = connection === 'connected'

  return (
    <Card>
      <CardContent className="space-y-4">
        <h2 className="text-base font-semibold">{i18n.t('overview.setup')}</h2>
        <ul className="space-y-2">
          <SetupRow label={i18n.t('overview.hooksInstalled')} loading={loading} badge={<StatusBadge tone={scopeBadge.tone}>{scopeBadge.label}</StatusBadge>} />
          <SetupRow label={i18n.t('overview.bootService')} badge={<StatusBadge tone="neutral">{i18n.t('overview.notReported')}</StatusBadge>} />
          <SetupRow
            label={i18n.t('overview.daemonReachable')}
            badge={<StatusBadge tone={reachable ? 'success' : 'danger'}>{i18n.t(`connection.${connection}`)}</StatusBadge>}
          />
        </ul>
        <div className="flex flex-wrap items-center gap-3">
          <Button variant="outline" disabled title={i18n.t('overview.doctorHint')}>
            {i18n.t('overview.runDoctor')}
          </Button>
          <p className="text-xs text-muted-foreground">{i18n.t('overview.doctorHint')}</p>
        </div>
      </CardContent>
    </Card>
  )
}

function SetupRow({ label, badge, loading = false }: { label: string; badge: ReactNode; loading?: boolean }) {
  return (
    <li className="flex items-center justify-between gap-3 text-[13px]">
      <span className="text-muted-foreground">{label}</span>
      {loading ? <Skeleton className="h-5 w-24" /> : badge}
    </li>
  )
}

function QuickActions() {
  return (
    <Card>
      <CardContent className="space-y-4">
        <div className="space-y-0.5">
          <h2 className="text-base font-semibold">{i18n.t('overview.quickActions')}</h2>
          <p className="text-[13px] text-muted-foreground">{i18n.t('overview.quickActionsHint')}</p>
        </div>
        <div className="grid gap-2 sm:grid-cols-2 xl:grid-cols-4">
          <QuickAction to="/secrets" icon={Plus} label={i18n.t('secrets.addSecret')} hint={i18n.t('overview.addSecretHint')} />
          <QuickAction to="/secrets" icon={FileUp} label={i18n.t('overview.importEnv')} hint={i18n.t('overview.importEnvHint')} />
          <QuickAction to="/agents" icon={Wrench} label={i18n.t('overview.installHooks')} hint={i18n.t('overview.installHooksHint')} />
          <QuickAction
            to="/playground"
            icon={FlaskConical}
            label={i18n.t('page.playground.title')}
            hint={i18n.t('overview.playgroundHint')}
          />
        </div>
      </CardContent>
    </Card>
  )
}

function QuickAction({
  to,
  icon: Icon,
  label,
  hint,
}: {
  to: '/secrets' | '/agents' | '/playground'
  icon: typeof Plus
  label: string
  hint: string
}) {
  return (
    <Link
      to={to}
      className="flex h-16 flex-col justify-center gap-1 rounded-md border border-input px-3 text-left transition-colors duration-150 hover:bg-surface-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
    >
      <span className="flex items-center gap-2 text-sm font-medium text-foreground">
        <Icon className="size-4 shrink-0" aria-hidden="true" />
        {label}
      </span>
      <span className="truncate pl-6 text-xs text-muted-foreground">{hint}</span>
    </Link>
  )
}

function useSeries(value?: number): number[] {
  const [series, setSeries] = useState<number[]>([])

  useEffect(() => {
    if (value === undefined) return
    setSeries((current) => (current[current.length - 1] === value ? current : [...current, value].slice(-20)))
  }, [value])

  return series
}

function Sparkline({ values, label }: { values: number[]; label: string }) {
  // A two-point line is just a diagonal stroke: show a baseline until there is a shape.
  if (values.length < 3) {
    return (
      <span className="block">
        <span className="sr-only">{label}</span>
        <svg aria-hidden="true" viewBox="0 0 100 28" preserveAspectRatio="none" className="h-6 w-full">
          <line
            x1="0"
            y1="26"
            x2="100"
            y2="26"
            stroke="currentColor"
            strokeWidth="1"
            vectorEffect="non-scaling-stroke"
            className="text-border"
          />
        </svg>
        <span className="mt-1 block text-xs text-faint">{i18n.t('overview.collecting')}</span>
      </span>
    )
  }

  const min = Math.min(...values)
  const max = Math.max(...values)
  const span = max - min || 1
  const points = values
    .map((value, index) => `${(index / (values.length - 1)) * 100},${28 - ((value - min) / span) * 24}`)
    .join(' ')

  return (
    <span className="block">
      <span className="sr-only">{label}</span>
      <svg aria-hidden="true" viewBox="0 0 100 28" preserveAspectRatio="none" className="h-6 w-full">
        <polyline
          points={points}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
          className="text-primary"
        />
      </svg>
    </span>
  )
}

function parseLine(line: string): { time: string; agent: string | null; event: string | null } {
  const [unix, agent, event] = line.trim().split(/\s+/)
  if (!/^\d+$/.test(unix ?? '')) return { time: '—', agent: null, event: null }
  return {
    time: new Date(Number(unix) * 1000).toLocaleTimeString(),
    agent: agent ?? null,
    event: event ?? null,
  }
}

export { OverviewPage }
