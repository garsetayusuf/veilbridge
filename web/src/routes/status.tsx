import { useEffect, useState, type ReactNode } from 'react'

import { useQuery } from '@tanstack/react-query'
import { Link } from '@tanstack/react-router'
import {
  ArrowLeftRight,
  Ban,
  Clock,
  Database,
  FolderOpen,
  KeyRound,
  MemoryStick,
  Ticket,
  Timer,
  type LucideIcon,
} from 'lucide-react'
import { useTranslation } from 'react-i18next'

import { PageHeader } from '@/components/page-header'
import { ConnectionBadge } from '@/components/connection'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { getAgents, getStatus, type AgentEntry } from '@/lib/api'
import i18n from '@/lib/i18n'
import { formatUptime } from '@/lib/uptime'

const caption = 'text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'
const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const layers: Record<'managed' | 'user', { tone: Tone; labelKey: string }> = {
  managed: { tone: 'success', labelKey: 'agents.managed' },
  user: { tone: 'warning', labelKey: 'agents.user' },
}

function StatusPage() {
  const { t } = useTranslation()
  const status = useQuery({
    queryKey: ['status'],
    queryFn: getStatus,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false, // pauses while the tab is hidden
  })
  const agents = useQuery({
    queryKey: ['agents'],
    queryFn: getAgents,
    retry: false,
    refetchInterval: 5_000,
    refetchIntervalInBackground: false,
  })

  const data = status.data
  const requests = useSeries(data?.requests)
  const p50 = useSeries(data?.latency_ms_p50)
  const p99 = useSeries(data?.latency_ms_p99)
  const loading = status.isPending

  return (
    <div className="space-y-6">
      <PageHeader page="/status" />

      <Card>
        <CardContent className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-3">
            <ConnectionBadge />
            <span className="font-mono text-[13px] text-muted-foreground">{data ? `v${data.version}` : 'v-'}</span>
            <span className="flex items-center gap-1.5 text-[13px] text-muted-foreground">
              <Clock className="size-3.5 text-faint" aria-hidden="true" />
              {data ? formatUptime(data.uptime_secs) : '-'}
            </span>
          </div>
          <p className="text-xs text-faint">{t('status.refreshNote')}</p>
        </CardContent>
      </Card>

      {status.isError && !data ? (
        <ErrorState error={status.error} subject="daemon status" onRetry={() => void status.refetch()} />
      ) : null}

      <section aria-label={t('status.metrics')} className="grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
        <Metric label={t('status.requests')} value={data?.requests} icon={ArrowLeftRight} loading={loading}>
          <Sparkline values={requests} label={t('status.sparkline')} />
        </Metric>
        <Metric label={t('status.failed')} value={data?.requests_failed} icon={Ban} loading={loading} />
        <Metric
          label={t('status.latencyP50')}
          value={data?.latency_ms_p50 === undefined ? undefined : `${data.latency_ms_p50} ms`}
          icon={Timer}
          loading={loading}
        />
        <Metric
          label={t('status.latencyP99')}
          value={data?.latency_ms_p99 === undefined ? undefined : `${data.latency_ms_p99} ms`}
          icon={Timer}
          loading={loading}
        />
        <Metric label={t('status.memory')} value={formatMemory(data?.memory_rss_bytes)} icon={MemoryStick} loading={loading} />
        <Metric label={t('status.vault')} value={formatBytes(data?.vault_bytes)} icon={Database} loading={loading} />
        <Metric label={t('status.projects')} value={data?.projects} icon={FolderOpen} loading={loading} />
        <Metric label={t('status.secrets')} value={data?.secrets} icon={KeyRound} loading={loading} />
        <Metric label={t('status.tokens')} value={data?.tokens} icon={Ticket} loading={loading} />
      </section>

      <LatencyChart p50={p50} p99={p99} />

      <AgentsCard
        agents={agents.data?.agents}
        loading={agents.isPending}
        error={agents.isError && !agents.data ? agents.error : null}
        onRetry={() => void agents.refetch()}
      />

      <div className="space-y-1 text-xs text-muted-foreground">
        <p>{t('status.noteRuntime')}</p>
        <p>{t('status.noteMemory')}</p>
      </div>
    </div>
  )
}

function Metric({
  label,
  value,
  icon: Icon,
  loading,
  children,
}: {
  label: string
  value?: string | number
  icon: LucideIcon
  loading: boolean
  children?: ReactNode
}) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-1">
        <div className="flex items-start justify-between gap-2">
          <p className={caption}>{label}</p>
          <Icon className="size-4 shrink-0 text-faint" aria-hidden="true" />
        </div>
        {loading ? (
          <Skeleton className="h-8 w-20" />
        ) : (
          <p className="font-mono text-[28px] leading-8 font-semibold tabular-nums">{value ?? '-'}</p>
        )}
        {children}
      </CardContent>
    </Card>
  )
}

/** The last 20 values seen while this page is open. */
function useSeries(value?: number): number[] {
  const [series, setSeries] = useState<number[]>([])

  useEffect(() => {
    if (value === undefined) return
    setSeries((current) => (current[current.length - 1] === value ? current : [...current, value].slice(-20)))
  }, [value])

  return series
}

function Sparkline({ values, label }: { values: number[]; label: string }) {
  if (values.length < 2) {
    return <p className="font-mono text-xs text-faint">{i18n.t('overview.collecting')}</p>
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
      <svg aria-hidden="true" viewBox="0 0 100 28" preserveAspectRatio="none" className="h-7 w-full">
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

function LatencyChart({ p50, p99 }: { p50: number[]; p99: number[] }) {
  const { t } = useTranslation()

  const polyline = (values: number[]) => {
    if (values.length < 2) return ''
    const max = Math.max(...values) || 1
    return values
      .map((value, index) => `${(index / (values.length - 1)) * 100},${40 - (value / max) * 36}`)
      .join(' ')
  }

  return (
    <Card>
      <CardContent className="space-y-3">
        <div className="flex items-center justify-between gap-3">
          <h2 className="text-base font-semibold">{t('status.latencyChart')}</h2>
          <span className="text-xs text-faint">{t('status.samples', { count: p50.length })}</span>
        </div>
        {p50.length < 2 ? (
          <p className="py-6 text-center text-[13px] text-muted-foreground">{t('status.collecting')}</p>
        ) : (
          <svg
            viewBox="0 0 100 40"
            preserveAspectRatio="none"
            className="h-24 w-full"
            role="img"
            aria-label={t('status.latencyChart')}
          >
            <polyline
              points={polyline(p99)}
              fill="none"
              stroke="currentColor"
              strokeWidth="1"
              vectorEffect="non-scaling-stroke"
              className="text-warning/70"
            />
            <polyline
              points={polyline(p50)}
              fill="none"
              stroke="currentColor"
              strokeWidth="1.5"
              vectorEffect="non-scaling-stroke"
              className="text-primary"
            />
          </svg>
        )}
        <div className="flex gap-4 text-xs text-muted-foreground">
          <span className="flex items-center gap-1.5">
            <span className="h-0.5 w-4 bg-primary" aria-hidden="true" />p50
          </span>
          <span className="flex items-center gap-1.5">
            <span className="h-0.5 w-4 bg-warning/70" aria-hidden="true" />p99
          </span>
        </div>
      </CardContent>
    </Card>
  )
}

function AgentsCard({
  agents,
  loading,
  error,
  onRetry,
}: {
  agents?: AgentEntry[]
  loading: boolean
  error: unknown
  onRetry: () => void
}) {
  const { t } = useTranslation()

  return (
    <Card className="overflow-hidden">
      <div className="flex items-center justify-between gap-3 border-b border-border px-4 py-3">
        <h2 className="text-base font-semibold">{t('status.agents')}</h2>
        <Link to="/agents" className="text-[13px] font-medium text-primary hover:underline">
          {t('status.viewAgents')}
        </Link>
      </div>
      {loading ? (
        <LoadingRows label="agents" />
      ) : error ? (
        <ErrorState error={error} subject="agents" onRetry={onRetry} />
      ) : agents && agents.length > 0 ? (
        <Table className="min-w-[640px]">
          <TableHeader>
            <TableRow className="hover:bg-transparent">
              <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{t('status.agent')}</TableHead>
              <TableHead className={headClass}>{t('status.hooksLayer')}</TableHead>
              <TableHead className={headClass}>{t('status.mcp')}</TableHead>
              <TableHead className={`${headClass} text-right`}>{t('status.problems')}</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {agents.map((agent) => {
              const layer = agent.layer ? layers[agent.layer] : null
              return (
                <TableRow key={agent.agent} className="group h-12 hover:bg-surface-raised">
                  <TableCell className="sticky left-0 z-10 bg-card px-4 font-mono text-[13px] group-hover:bg-surface-raised">{agent.agent}</TableCell>
                  <TableCell className="px-4">
                    <StatusBadge tone={layer?.tone ?? 'neutral'}>
                      {layer ? t(layer.labelKey) : t('agents.notInstalled')}
                    </StatusBadge>
                  </TableCell>
                  <TableCell className="px-4">
                    {agent.mcp === undefined ? (
                      <span className="text-[13px] text-muted-foreground">-</span>
                    ) : agent.mcp ? (
                      <StatusBadge tone="success">{t('status.registered')}</StatusBadge>
                    ) : (
                      <span className="text-[13px] text-muted-foreground">{t('status.notRegistered')}</span>
                    )}
                  </TableCell>
                  <TableCell className="px-4 text-right font-mono text-[13px] tabular-nums">
                    {agent.problems.length}
                  </TableCell>
                </TableRow>
              )
            })}
          </TableBody>
        </Table>
      ) : (
        <p className="px-6 py-10 text-center text-[13px] text-muted-foreground">{i18n.t('agents.emptyTitle')}</p>
      )}
    </Card>
  )
}

function formatBytes(bytes?: number): string {
  if (bytes === undefined) return '-'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function formatMemory(bytes?: number): string {
  if (bytes === undefined) return '-'
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

export { StatusPage }
