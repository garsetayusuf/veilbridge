import { useEffect, useState } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import {
  ArrowLeftRight,
  Check,
  Circle,
  Clock,
  ExternalLink,
  FlaskConical,
  KeyRound,
  Plus,
  ScrollText,
  Server,
  ShieldCheck,
  Ticket,
  Wrench,
  type LucideIcon,
} from 'lucide-react'

import { PageHeader } from '@/components/page-header'
import { ErrorState } from '@/components/query-states'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { getActivity, getAgents, getSecrets, type AgentEntry } from '@/lib/api'
import { useConnection } from '@/lib/connection'
import i18n from '@/lib/i18n'
import { formatUptime } from '@/lib/uptime'
import { cn } from '@/lib/utils'

const caption = 'text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'
const docsReadKey = 'vb-docs-read'

function OverviewPage() {
  const { state, status } = useConnection()
  const agents = useQuery({ queryKey: ['agents'], queryFn: getAgents, retry: false })
  const secrets = useQuery({ queryKey: ['secrets'], queryFn: getSecrets, retry: false })
  const activity = useQuery({ queryKey: ['activity'], queryFn: getActivity, retry: false })
  const requests = useRequestSeries(status?.requests)

  const agentList = agents.data?.agents
  const protectedCount = agentList?.filter((agent) => agent.layer !== null).length
  const fresh = agentList !== undefined && agentList.every((agent) => agent.layer === null) && status?.secrets === 0

  return (
    <div className="space-y-6">
      <PageHeader page="/" />

      {/* Hero row: varied sizes, not a uniform grid. */}
      <div className="grid gap-4 lg:grid-cols-3">
        <Card className="h-full lg:col-span-2">
          <CardContent className="flex h-full flex-col gap-4">
            <div className="flex items-start justify-between gap-3">
              <div className="min-w-0">
                <p className={caption}>{i18n.t('overview.agentsProtected')}</p>
                {agents.isPending ? (
                  <Skeleton className="mt-2 h-11 w-36" />
                ) : (
                  <p className="mt-1 font-mono text-4xl leading-[44px] font-semibold tabular-nums">
                    {protectedCount ?? '—'}
                    <span className="text-xl text-muted-foreground"> of {agentList?.length ?? '—'}</span>
                  </p>
                )}
              </div>
              <span className="flex size-9 shrink-0 items-center justify-center rounded-md bg-[#0E2A1D] text-success">
                <ShieldCheck className="size-5" aria-hidden="true" />
              </span>
            </div>
            {agents.isError && !agents.data ? (
              <ErrorState error={agents.error} subject="agents" onRetry={() => void agents.refetch()} />
            ) : (
              <>
                <ProgressBar done={protectedCount ?? 0} total={agentList?.length ?? 0} />
                <div className="mt-auto flex items-center justify-between gap-3">
                  <p className="text-[13px] text-muted-foreground">{i18n.t('overview.hooksInPlace')}</p>
                  <Link to="/agents" className="text-[13px] font-medium text-primary hover:underline">
                    Review agents
                  </Link>
                </div>
              </>
            )}
          </CardContent>
        </Card>

        <SecretsHero
          count={secrets.data?.secrets.length}
          classes={secrets.data?.secrets.map((secret) => secret.class)}
          loading={secrets.isPending}
          error={secrets.isError && !secrets.data ? secrets.error : null}
          onRetry={() => void secrets.refetch()}
        />
      </div>

      <DaemonRow status={status} loading={state === 'connecting'} requests={requests} />

      {fresh ? (
        <GetStarted />
      ) : (
        <div className="grid gap-4 lg:grid-cols-3">
          <div className="lg:col-span-2">
            <RecentRefusals lines={activity.data?.lines} loading={activity.isPending} failed={activity.isError} />
          </div>
          <AgentCoverage agents={agentList} loading={agents.isPending} failed={agents.isError} />
        </div>
      )}

      <QuickActions />
    </div>
  )
}

function ProgressBar({ done, total }: { done: number; total: number }) {
  const percent = total > 0 ? Math.round((done / total) * 100) : 0

  return (
    <div
      role="progressbar"
      aria-label={i18n.t('overview.agentsProtected')}
      aria-valuemin={0}
      aria-valuemax={total}
      aria-valuenow={done}
      className="h-1.5 w-full overflow-hidden rounded-full bg-surface-hover"
    >
      <div
        className="h-full rounded-full bg-primary transition-[width] duration-200 motion-reduce:transition-none"
        style={{ width: `${percent}%` }}
      />
    </div>
  )
}

function SecretsHero({
  count,
  classes,
  loading,
  error,
  onRetry,
}: {
  count?: number
  classes?: string[]
  loading: boolean
  error: unknown
  onRetry: () => void
}) {
  const breakdown = classes
    ? Object.entries(
        classes.reduce<Record<string, number>>((counts, value) => ({ ...counts, [value]: (counts[value] ?? 0) + 1 }), {}),
      ).sort(([a], [b]) => a.localeCompare(b))
    : []

  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-4">
        <div className="flex items-start justify-between gap-3">
          <p className={caption}>{i18n.t('overview.secrets')}</p>
          <span className="flex size-9 shrink-0 items-center justify-center rounded-md bg-accent-subtle text-[#CFC7FF]">
            <KeyRound className="size-5" aria-hidden="true" />
          </span>
        </div>
        {loading ? (
          <Skeleton className="h-11 w-20" />
        ) : error ? (
          <ErrorState error={error} subject="secrets" onRetry={onRetry} />
        ) : (
          <>
            <p className="font-mono text-4xl leading-[44px] font-semibold tabular-nums">{count ?? '—'}</p>
            {breakdown.length > 0 ? (
              <div className="flex flex-wrap gap-1.5">
                {breakdown.map(([name, amount]) => (
                  <span
                    key={name}
                    className="rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs text-muted-foreground"
                  >
                    {name} <span className="text-foreground">{amount}</span>
                  </span>
                ))}
              </div>
            ) : (
              <p className="text-[13px] text-muted-foreground">{i18n.t('overview.noSecrets')}</p>
            )}
            <Link to="/secrets" className="mt-auto text-[13px] font-medium text-primary hover:underline">
              Manage secrets
            </Link>
          </>
        )}
      </CardContent>
    </Card>
  )
}

function DaemonRow({
  status,
  loading,
  requests,
}: {
  status?: ReturnType<typeof useConnection>['status']
  loading: boolean
  requests: number[]
}) {
  return (
    <Card>
      <CardContent className="grid grid-cols-2 gap-4 sm:grid-cols-4">
        <DaemonStat label="Version" value={status?.version} icon={Server} loading={loading} />
        <DaemonStat
          label="Uptime"
          value={status ? formatUptime(status.uptime_secs) : undefined}
          icon={Clock}
          loading={loading}
        />
        <DaemonStat label="Vault tokens" value={status?.tokens} icon={Ticket} loading={loading} />
        <div className="min-w-0 space-y-1">
          <div className="flex items-center gap-1.5">
            <ArrowLeftRight className="size-3.5 text-faint" aria-hidden="true" />
            <p className={caption}>{i18n.t('overview.requests')}</p>
          </div>
          {loading ? (
            <Skeleton className="h-6 w-16" />
          ) : (
            <p className="font-mono text-xl leading-6 font-semibold tabular-nums">{status?.requests ?? '—'}</p>
          )}
          <Sparkline values={requests} />
          <p className="text-xs text-muted-foreground">requests since this page opened</p>
        </div>
      </CardContent>
    </Card>
  )
}

function DaemonStat({
  label,
  value,
  icon: Icon,
  loading,
}: {
  label: string
  value?: string | number
  icon: LucideIcon
  loading: boolean
}) {
  return (
    <div className="min-w-0 space-y-1">
      <div className="flex items-center gap-1.5">
        <Icon className="size-3.5 text-faint" aria-hidden="true" />
        <p className={caption}>{label}</p>
      </div>
      {loading ? (
        <Skeleton className="h-6 w-16" />
      ) : (
        <p className="truncate font-mono text-xl leading-6 font-semibold tabular-nums">{value ?? '—'}</p>
      )}
    </div>
  )
}

/** The last 20 request counts seen while this page is open - sampled from the 5 s status poll. */
function useRequestSeries(requests?: number): number[] {
  const [series, setSeries] = useState<number[]>([])

  useEffect(() => {
    if (requests === undefined) return
    setSeries((current) => (current[current.length - 1] === requests ? current : [...current, requests].slice(-20)))
  }, [requests])

  return series
}

function Sparkline({ values }: { values: number[] }) {
  if (values.length < 2) {
    return <p className="font-mono text-xs text-faint">collecting...</p>
  }

  const min = Math.min(...values)
  const max = Math.max(...values)
  const span = max - min || 1
  const points = values
    .map((value, index) => `${(index / (values.length - 1)) * 100},${28 - ((value - min) / span) * 24}`)
    .join(' ')

  return (
    <span className="block">
      <span className="sr-only">
        Requests over the last {values.length} samples: {values[values.length - 1]} now.
      </span>
      <svg aria-hidden="true" viewBox="0 0 100 28" preserveAspectRatio="none" className="h-7 w-full max-w-28">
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

function RecentRefusals({ lines, loading, failed }: { lines?: string[]; loading: boolean; failed: boolean }) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{i18n.t('overview.recentRefusals')}</h2>
          <Link to="/activity" className="text-[13px] font-medium text-primary hover:underline">
            All activity
          </Link>
        </div>
        {loading ? (
          <div className="space-y-2">
            {Array.from({ length: 3 }, (_, index) => (
              <Skeleton key={index} className="h-4 w-full" />
            ))}
          </div>
        ) : failed || lines === undefined ? (
          <p className="text-[13px] text-muted-foreground">
            Refusals unavailable right now.{' '}
            <Link to="/activity" className="text-primary hover:underline">
              Open activity
            </Link>
          </p>
        ) : lines.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">
            No refusals recorded.{' '}
            <Link to="/activity" className="text-primary hover:underline">
              View activity
            </Link>
          </p>
        ) : (
          <ul className="space-y-1.5">
            {lines.slice(0, 5).map((line, index) => (
              <li key={`${index}-${line}`} title={line} className="truncate font-mono text-xs text-muted-foreground">
                {line}
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

function AgentCoverage({ agents, loading, failed }: { agents?: AgentEntry[]; loading: boolean; failed: boolean }) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{i18n.t('overview.agentCoverage')}</h2>
          <span className="text-[13px] text-muted-foreground">
            {agents ? `${agents.filter((agent) => agent.layer !== null).length} / ${agents.length}` : '—'}
          </span>
        </div>
        {loading ? (
          <div className="space-y-2">
            {Array.from({ length: 4 }, (_, index) => (
              <Skeleton key={index} className="h-4 w-full" />
            ))}
          </div>
        ) : failed || agents === undefined ? (
          <p className="text-[13px] text-muted-foreground">
            Agent coverage unavailable right now.{' '}
            <Link to="/agents" className="text-primary hover:underline">
              Open agents
            </Link>
          </p>
        ) : agents.length === 0 ? (
          <p className="text-[13px] text-muted-foreground">
            No agents reported.{' '}
            <Link to="/agents" className="text-primary hover:underline">
              Open agents
            </Link>
          </p>
        ) : (
          <ul className="divide-y divide-border">
            {agents.map((agent) => (
              <li key={agent.agent}>
                <Link
                  to="/agents"
                  className="flex h-8 items-center justify-between gap-3 rounded-sm px-1 text-[13px] transition-colors duration-150 hover:bg-surface-hover"
                >
                  <span className="flex min-w-0 items-center gap-2">
                    <span
                      aria-hidden="true"
                      className={cn('size-1.5 shrink-0 rounded-full', agent.layer ? 'bg-success' : 'bg-muted-foreground')}
                    />
                    <span className="truncate font-mono">{agent.agent}</span>
                  </span>
                  <span className="shrink-0 text-muted-foreground">
                    {agent.layer === 'managed' ? 'System-wide' : agent.layer === 'user' ? 'User-level' : 'Not installed'}
                  </span>
                </Link>
              </li>
            ))}
          </ul>
        )}
      </CardContent>
    </Card>
  )
}

function GetStarted() {
  const [docsRead, setDocsRead] = useState(() => {
    try {
      return localStorage.getItem(docsReadKey) === '1'
    } catch {
      return false
    }
  })
  const steps = [
    { done: false, title: 'Install hooks for an agent', action: { to: '/agents' as const, label: 'Open agents' } },
    { done: false, title: 'Add a secret', action: { to: '/secrets' as const, label: 'Open secrets' } },
    { done: docsRead, title: 'Read the docs', action: null },
  ]
  const done = steps.filter((step) => step.done).length

  const markDocsRead = () => {
    setDocsRead(true)
    try {
      localStorage.setItem(docsReadKey, '1')
    } catch {
      // Private mode can deny storage; the step is done for this visit.
    }
  }

  return (
    <Card>
      <CardContent className="space-y-4">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{i18n.t('overview.getStarted')}</h2>
          <span className="text-[13px] text-muted-foreground">{done} of 3 done</span>
        </div>
        <ol className="space-y-3">
          {steps.map((step) => (
            <li key={step.title} className="flex flex-wrap items-center gap-3">
              {step.done ? (
                <Check className="size-4 shrink-0 text-success" aria-hidden="true" />
              ) : (
                <Circle className="size-4 shrink-0 text-faint" aria-hidden="true" />
              )}
              <span className={cn('text-[13px]', step.done ? 'text-muted-foreground line-through' : 'text-foreground')}>
                {step.title}
              </span>
              {step.action ? (
                <Link to={step.action.to} className="text-[13px] font-medium text-primary hover:underline">
                  {step.action.label}
                </Link>
              ) : (
                <a
                  href="https://veilbridge.dev"
                  target="_blank"
                  rel="noreferrer"
                  onClick={markDocsRead}
                  className="flex items-center gap-1 text-[13px] font-medium text-primary hover:underline"
                >
                  Open veilbridge.dev
                  <ExternalLink className="size-3" aria-hidden="true" />
                </a>
              )}
            </li>
          ))}
        </ol>
      </CardContent>
    </Card>
  )
}

function QuickActions() {
  return (
    <section aria-label={i18n.t('overview.quickActions')} className="grid gap-2 sm:grid-cols-2 xl:grid-cols-4">
      <QuickAction to="/agents" icon={Wrench} label="Install hooks" />
      <QuickAction to="/secrets" icon={Plus} label="Add a secret" />
      <QuickAction to="/audit" icon={ScrollText} label="Read the audit" />
      <QuickAction to="/playground" icon={FlaskConical} label="Open the playground" />
    </section>
  )
}

function QuickAction({
  to,
  icon: Icon,
  label,
}: {
  to: '/agents' | '/secrets' | '/audit' | '/playground'
  icon: LucideIcon
  label: string
}) {
  return (
    <Link
      to={to}
      className="flex h-10 items-center gap-2 rounded-md border border-border bg-surface px-3 text-sm font-medium text-muted-foreground transition-colors duration-150 hover:bg-surface-hover hover:text-foreground"
    >
      <Icon className="size-4" aria-hidden="true" />
      {label}
    </Link>
  )
}

export { OverviewPage }
