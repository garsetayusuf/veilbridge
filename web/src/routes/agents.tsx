import { useQuery } from '@tanstack/react-query'
import { Bot } from 'lucide-react'

import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Card } from '@/components/ui/card'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { getAgents, type AgentEntry } from '@/lib/api'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const layers: Record<'managed' | 'user', { tone: Tone; label: string }> = {
  managed: { tone: 'success', label: 'System-wide' },
  user: { tone: 'warning', label: 'User-level' },
}

function AgentsPage() {
  const query = useQuery({
    queryKey: ['agents'],
    queryFn: getAgents,
    retry: false,
    refetchInterval: 15_000,
  })

  const agents = query.data?.agents ?? []

  return (
    <div className="space-y-6">
      {agents.some((agent) => agent.layer === 'user') ? (
        <Alert tone="info" title="User-level hooks can be switched off by the agent">
          Install them system-wide instead: <code className="font-mono text-[13px]">sudo veilbridge hooks install &lt;agent&gt; --managed</code>
        </Alert>
      ) : null}

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label="agents" />
        ) : query.isError ? (
          <ErrorState error={query.error} subject="agents" onRetry={() => void query.refetch()} />
        ) : agents.length === 0 ? (
          <EmptyState />
        ) : (
          <Table className="min-w-[640px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className={headClass}>Agent</TableHead>
                <TableHead className={headClass}>Layer</TableHead>
                <TableHead className={headClass}>Problems</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {agents.map((agent) => (
                <AgentRow key={agent.agent} agent={agent} />
              ))}
            </TableBody>
          </Table>
        )}
      </Card>
    </div>
  )
}

function AgentRow({ agent }: { agent: AgentEntry }) {
  const layer = agent.layer ? layers[agent.layer] : { tone: 'neutral' as Tone, label: 'Not installed' }

  return (
    <TableRow className="hover:bg-surface-raised">
      <TableCell className="px-4 font-mono text-[13px]">{agent.agent}</TableCell>
      <TableCell className="px-4">
        <StatusBadge tone={layer.tone}>{layer.label}</StatusBadge>
      </TableCell>
      <TableCell className="px-4 whitespace-normal">
        {agent.problems.length === 0 ? (
          <StatusBadge tone="success">Healthy</StatusBadge>
        ) : (
          <div className="space-y-1.5">
            <StatusBadge tone="danger">
              {agent.problems.length === 1 ? '1 problem' : `${agent.problems.length} problems`}
            </StatusBadge>
            <ul className="list-disc space-y-0.5 pl-4 text-[13px] text-danger">
              {agent.problems.map((problem, index) => (
                <li key={`${index}-${problem}`}>{problem}</li>
              ))}
            </ul>
          </div>
        )}
      </TableCell>
    </TableRow>
  )
}

function EmptyState() {
  return (
    <div className="flex flex-col items-center px-6 py-16 text-center">
      <Bot className="size-5 text-muted-foreground" aria-hidden="true" />
      <p className="mt-3 text-base font-semibold">No agents reported</p>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
        Install hooks with <code className="font-mono">veilbridge hooks install &lt;agent&gt;</code> - each agent appears
        here with the layer its hooks live in.
      </p>
    </div>
  )
}

export { AgentsPage }
