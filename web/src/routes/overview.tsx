import { useEffect, useState, type ReactNode } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import { Copy, FileUp, FlaskConical, Plus, ShieldCheck, Stethoscope, Wrench } from 'lucide-react'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button, buttonVariants } from '@/components/ui/button'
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
  const requests = useRequestSeries(status?.requests)

  const waiting = state === 'connecting'
  const offline = !waiting && state !== 'connected'
  const agentList = agents.data?.agents
  const protectedCount = agentList?.filter((agent) => agent.layer !== null).length

  return (
    <div className="space-y-6">
      <PageHeader page="/" />

      <section aria-label={i18n.t('overview.daemon')} className="grid gap-4 md:grid-cols-2 xl:grid-cols-4">
        <DaemonCard state={state} status={status} />
        <StatCard label={i18n.t('overview.secretsKnown')} loading={waiting} value={status?.secrets ?? '-'} hint={i18n.t('overview.namesOnly')} />
        <StatCard label={i18n.t('overview.vaultTokens')} loading={waiting} value={status?.tokens ?? '-'} hint={i18n.t('overview.vaultTokensHint')} />
        <StatCard
          label={i18n.t('overview.agentsProtected')}
          loading={agents.isPending}
          value={protectedCount !== undefined && agentList?.length ? i18n.t('overview.agentsOf', { done: protectedCount, total: agentList.length }) : '-'}
          hint={i18n.t('overview.hooksHint')}
        />
      </section>

      <RequestsCard status={status} samples={requests} loading={waiting} />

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
                {status ? i18n.t('overview.uptimeLine', { uptime: formatUptimeCompact(status.uptime_secs) }) : '-'}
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
  samples,
  loading,
}: {
  status: ReturnType<typeof useConnection>['status']
  samples: Sample[]
  loading: boolean
}) {
  return (
    <Card>
      <CardContent className="space-y-3">
        <div className="flex flex-wrap items-end justify-between gap-3">
          <div className="space-y-0.5">
            <p className={caption}>{i18n.t('overview.requests')}</p>
            {loading ? (
              <Skeleton className="h-10 w-20" />
            ) : (
              <p className="font-mono text-[32px] leading-10 font-semibold tabular-nums">{status?.requests ?? '-'}</p>
            )}
          </div>
          <p className="text-[13px] text-muted-foreground">{i18n.t('overview.requestSeries')}</p>
        </div>

        <RequestsChart samples={samples} />
      </CardContent>
    </Card>
  )
}

function RequestsChart({ samples }: { samples: Sample[] }) {
  const [active, setActive] = useState<number | null>(null)

  if (samples.length < 3) {
    return (
      <div className="space-y-1">
        <div className="h-16 border-b border-border" aria-hidden="true" />
        <p className="font-mono text-xs text-faint">{i18n.t('overview.collecting')}</p>
      </div>
    )
  }

  const values = samples.map((sample) => sample.value)
  const min = Math.min(...values)
  const max = Math.max(...values)
  const span = max - min || 1
  const points = samples.map((sample, index) => ({
    x: (index / (samples.length - 1)) * 100,
    y: 100 - ((sample.value - min) / span) * 88 - 6,
  }))
  const line = points.map((point) => `${point.x},${point.y}`).join(' ')
  const area = `0,100 ${line} 100,100`
  const spanSeconds = (samples.length - 1) * 5
  const activeSample = active !== null ? samples[active] : null
  const activePoint = active !== null ? points[active] : null

  const move = (direction: number) => {
    setActive((current) => {
      const base = current ?? samples.length - 1
      return Math.min(samples.length - 1, Math.max(0, base + direction))
    })
  }

  return (
    <div className="space-y-1.5">
      <div className="flex gap-3">
        <div className="flex w-6 shrink-0 flex-col justify-between py-0.5 text-right font-mono text-xs text-faint">
          <span>{max}</span>
          <span>{min}</span>
        </div>
        <div
          role="img"
          tabIndex={0}
          aria-label={i18n.t('overview.requestChartLabel')}
          onKeyDown={(event) => {
            if (event.key !== 'ArrowLeft' && event.key !== 'ArrowRight') return
            event.preventDefault()
            move(event.key === 'ArrowRight' ? 1 : -1)
          }}
          onFocus={() => setActive((current) => current ?? samples.length - 1)}
          onBlur={() => setActive(null)}
          onPointerMove={(event) => {
            const rect = event.currentTarget.getBoundingClientRect()
            const ratio = (event.clientX - rect.left) / rect.width
            setActive(Math.min(samples.length - 1, Math.max(0, Math.round(ratio * (samples.length - 1)))))
          }}
          onPointerLeave={() => setActive(null)}
          className="relative h-20 min-w-0 flex-1 rounded-sm focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
        >
          <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true" className="absolute inset-0 size-full">
            <line
              x1="0"
              y1="100"
              x2="100"
              y2="100"
              stroke="currentColor"
              strokeWidth="1"
              vectorEffect="non-scaling-stroke"
              className="text-border"
            />
            <polygon points={area} fill="currentColor" className="text-primary/10" />
            <polyline
              points={line}
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              strokeLinecap="round"
              strokeLinejoin="round"
              vectorEffect="non-scaling-stroke"
              className="animate-[vb-fade-in_180ms_cubic-bezier(0.2,0,0,1)] text-primary"
            />
          </svg>
          {activePoint ? (
            <span
              aria-hidden="true"
              className="absolute size-2 -translate-x-1/2 -translate-y-1/2 rounded-full border border-background bg-primary"
              style={{ left: `${activePoint.x}%`, top: `${activePoint.y}%` }}
            />
          ) : null}
        </div>
      </div>
      <div className="flex justify-between pl-9 font-mono text-xs text-faint">
        <span>-{spanSeconds}s</span>
        <span>-{Math.round(spanSeconds / 2)}s</span>
        <span>{i18n.t('common.now')}</span>
      </div>
      <p className="min-h-4 font-mono text-xs text-muted-foreground">
        {activeSample
          ? i18n.t('overview.requestPoint', {
              count: activeSample.value,
              time: new Date(activeSample.at).toLocaleTimeString(),
            })
          : ''}
      </p>
    </div>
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
          <p className="font-mono text-[32px] leading-10 font-semibold tabular-nums">{value ?? '-'}</p>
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
              <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{i18n.t('overview.time')}</TableHead>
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
                <TableRow key={`${index}-${line}`} className="group h-12 hover:bg-surface-raised">
                  <TableCell className="sticky left-0 z-10 bg-card px-4 font-mono text-xs text-faint group-hover:bg-surface-raised">{entry.time}</TableCell>
                  <TableCell className="px-4 font-mono text-[13px]">{entry.agent ?? '-'}</TableCell>
                  <TableCell className="px-4 text-[13px] text-muted-foreground">{entry.event ?? '-'}</TableCell>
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
        <div>
          <Link to="/doctor" className={buttonVariants({ variant: 'outline' })}>
            <Stethoscope className="size-4" aria-hidden="true" />
            {i18n.t('overview.runDoctor')}
          </Link>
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
      className="flex h-16 flex-col justify-center gap-1 rounded-md border border-input px-3 text-left transition-colors duration-[120ms] hover:bg-surface-hover focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-ring"
    >
      <span className="flex items-center gap-2 text-sm font-medium text-foreground">
        <Icon className="size-4 shrink-0" aria-hidden="true" />
        {label}
      </span>
      <span className="truncate pl-6 text-xs text-muted-foreground">{hint}</span>
    </Link>
  )
}

interface Sample {
  value: number
  at: number
}

/** The last 20 request counts seen while this page is open, with their times. */
function useRequestSeries(value?: number): Sample[] {
  const [series, setSeries] = useState<Sample[]>([])

  useEffect(() => {
    if (value === undefined) return
    setSeries((current) =>
      current[current.length - 1]?.value === value ? current : [...current, { value, at: Date.now() }].slice(-20),
    )
  }, [value])

  return series
}

function parseLine(line: string): { time: string; agent: string | null; event: string | null } {
  const [unix, agent, event] = line.trim().split(/\s+/)
  if (!/^\d+$/.test(unix ?? '')) return { time: '-', agent: null, event: null }
  return {
    time: new Date(Number(unix) * 1000).toLocaleTimeString(),
    agent: agent ?? null,
    event: event ?? null,
  }
}

export { OverviewPage }
