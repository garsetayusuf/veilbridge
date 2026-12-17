import { useQuery } from '@tanstack/react-query'
import {
  ArrowLeftRight,
  Ban,
  Bot,
  Clock,
  KeyRound,
  MonitorCheck,
  Server,
  Ticket,
  type LucideIcon,
} from 'lucide-react'

import { failureMessage, failureTitle } from '@/components/query-states'
import { Alert } from '@/components/ui/alert'
import { Card, CardContent } from '@/components/ui/card'
import { Skeleton } from '@/components/ui/skeleton'
import { getActivity, getAgents, getDisplayPolicy } from '@/lib/api'
import { useConnection } from '@/lib/connection'
import { formatUptime } from '@/lib/uptime'

function OverviewPage() {
  const { state, status, error } = useConnection()
  const failure = state === 'connecting' || state === 'connected' ? null : state

  const agents = useQuery({ queryKey: ['agents'], queryFn: getAgents, retry: false })
  const activity = useQuery({ queryKey: ['activity'], queryFn: getActivity, retry: false })
  const policy = useQuery({ queryKey: ['display-policy'], queryFn: getDisplayPolicy, retry: false })

  const statusLoading = state === 'connecting'
  const hooked = agents.data?.agents.filter((agent) => agent.layer !== null).length
  const totalAgents = agents.data?.agents.length
  const restore =
    policy.data?.restore_in_responses === 'display_only'
      ? 'display only'
      : policy.data?.restore_in_responses === 'never'
        ? 'off'
        : '—'

  return (
    <div className="space-y-6">
      <section aria-label="Daemon status" className="grid gap-4 sm:grid-cols-2 xl:grid-cols-4">
        <Stat label="Version" value={status?.version ?? '—'} hint="local daemon" icon={Server} loading={statusLoading} />
        <Stat
          label="Uptime"
          value={status ? formatUptime(status.uptime_secs) : '—'}
          hint="since last restart"
          icon={Clock}
          loading={statusLoading}
        />
        <Stat label="Secrets" value={status?.secrets ?? '—'} hint="names only" icon={KeyRound} loading={statusLoading} />
        <Stat
          label="Vault tokens"
          value={status?.tokens ?? '—'}
          hint="vault tokens"
          icon={Ticket}
          loading={statusLoading}
        />
        <Stat
          label="Requests"
          value={status?.requests ?? '—'}
          hint="served by the daemon"
          icon={ArrowLeftRight}
          loading={statusLoading}
        />
        <Stat
          label="Agents protected"
          value={hooked !== undefined && totalAgents ? `${hooked} / ${totalAgents}` : '—'}
          hint="hooks in place"
          icon={Bot}
          loading={agents.isPending}
        />
        <Stat
          label="Refusals recorded"
          value={activity.data?.lines.length ?? '—'}
          hint="last 200 kept"
          icon={Ban}
          loading={activity.isPending}
        />
        <Stat
          label="Display restore"
          value={restore}
          hint="reversible values on screen"
          icon={MonitorCheck}
          loading={policy.isPending}
        />
      </section>

      {failure ? (
        <Alert tone={failure === 'unauthorized' ? 'warning' : 'danger'} title={failureTitle(failure)}>
          {failureMessage(failure, error)}
        </Alert>
      ) : null}
    </div>
  )
}

function Stat({
  label,
  value,
  hint,
  icon: Icon,
  loading = false,
}: {
  label: string
  value: string | number
  hint: string
  icon: LucideIcon
  loading?: boolean
}) {
  return (
    <Card className="h-full">
      <CardContent className="flex h-full flex-col gap-1">
        <div className="flex items-start justify-between gap-2">
          <p className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">{label}</p>
          <Icon className="size-4 shrink-0 text-faint" aria-hidden="true" />
        </div>
        {loading ? (
          <Skeleton className="h-10 w-24" />
        ) : (
          <p className="font-mono text-[32px] leading-10 font-semibold tabular-nums">{value}</p>
        )}
        <p className="text-[13px] text-muted-foreground">{hint}</p>
      </CardContent>
    </Card>
  )
}

export { OverviewPage }
