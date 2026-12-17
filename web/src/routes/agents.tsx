import { useState, type ReactNode } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bot } from 'lucide-react'
import { toast } from 'sonner'

import { ErrorState, failureMessage, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button, buttonVariants } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Dialog } from '@/components/ui/dialog'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { ApiError, classifyError, getAgents, installHooks, repairHooks, uninstallHooks, type AgentEntry } from '@/lib/api'
import { toastError } from '@/lib/toast'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const layers: Record<'managed' | 'user', { tone: Tone; label: string }> = {
  managed: { tone: 'success', label: 'System-wide' },
  user: { tone: 'warning', label: 'User-level' },
}

interface Feedback {
  tone: 'success' | 'warning' | 'danger'
  title: string
  children?: ReactNode
}

function AgentsPage() {
  const [feedback, setFeedback] = useState<Feedback | null>(null)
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

      {feedback ? (
        <Alert tone={feedback.tone} title={feedback.title}>
          {feedback.children}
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
          <Table className="min-w-[720px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className={headClass}>Agent</TableHead>
                <TableHead className={headClass}>Layer</TableHead>
                <TableHead className={headClass}>Problems</TableHead>
                <TableHead className={headClass}>Actions</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {agents.map((agent) => (
                <AgentRow key={agent.agent} agent={agent} onFeedback={setFeedback} />
              ))}
            </TableBody>
          </Table>
        )}
      </Card>
    </div>
  )
}

function AgentRow({ agent, onFeedback }: { agent: AgentEntry; onFeedback: (feedback: Feedback) => void }) {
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
      <TableCell className="px-4 whitespace-normal">
        <AgentActions agent={agent} onFeedback={onFeedback} />
      </TableCell>
    </TableRow>
  )
}

function AgentActions({ agent, onFeedback }: { agent: AgentEntry; onFeedback: (feedback: Feedback) => void }) {
  const client = useQueryClient()
  const [confirmOpen, setConfirmOpen] = useState(false)

  const install = useMutation({
    mutationFn: () => installHooks(agent.agent),
    onSuccess: () => {
      toast.success(`Hooks installed for ${agent.agent}.`)
      onFeedback({ tone: 'success', title: `Hooks installed for ${agent.agent}.` })
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => {
      toastError(error)
      onFeedback(hookFailure('install', agent.agent, error))
    },
  })

  const uninstall = useMutation({
    mutationFn: () => uninstallHooks(agent.agent),
    onSuccess: () => {
      toast.success(`Hooks removed from ${agent.agent}.`)
      onFeedback({ tone: 'success', title: `Hooks removed from ${agent.agent}.` })
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => {
      toastError(error)
      onFeedback(hookFailure('uninstall', agent.agent, error))
    },
  })

  const repair = useMutation({
    mutationFn: () => repairHooks(agent.agent),
    onSuccess: () => {
      toast.success(`Hooks repaired for ${agent.agent}.`)
      onFeedback({ tone: 'success', title: `Hooks repaired for ${agent.agent}.` })
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => {
      toastError(error)
      onFeedback(hookFailure('repair', agent.agent, error))
    },
  })

  if (agent.layer === null) {
    return (
      <Button size="sm" variant="outline" onClick={() => install.mutate()} loading={install.isPending}>
        {install.isPending ? 'Installing...' : 'Install hooks'}
      </Button>
    )
  }

  if (agent.layer === 'user') {
    return (
      <>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" onClick={() => repair.mutate()} loading={repair.isPending}>
            {repair.isPending ? 'Repairing...' : 'Repair'}
          </Button>
          <Button size="sm" variant="outline" onClick={() => setConfirmOpen(true)} loading={uninstall.isPending}>
            {uninstall.isPending ? 'Removing...' : 'Uninstall'}
          </Button>
        </div>
        <Dialog
          open={confirmOpen}
          onClose={() => setConfirmOpen(false)}
          title={`Uninstall hooks for ${agent.agent}?`}
          description="The agent stops being protected by Veilbridge until hooks are installed again."
        >
          <div className="flex justify-end gap-2">
            {/* data-autofocus: the Dialog focuses it on open, so a destructive confirm starts on cancel. */}
            <button
              type="button"
              data-autofocus
              className={buttonVariants({ variant: 'outline' })}
              onClick={() => setConfirmOpen(false)}
            >
              Cancel
            </button>
            <Button
              variant="destructive"
              onClick={() => {
                setConfirmOpen(false)
                uninstall.mutate()
              }}
            >
              Uninstall
            </Button>
          </div>
        </Dialog>
      </>
    )
  }

  return (
    <div className="max-w-72 space-y-1.5">
      <Button size="sm" variant="outline" disabled>
        Repair
      </Button>
      <p className="text-[13px] text-muted-foreground">
        System-wide: run{' '}
        <code className="font-mono text-xs text-foreground">veilbridge hooks install {agent.agent} --managed</code> as
        root.
      </p>
    </div>
  )
}

function hookFailure(action: 'install' | 'uninstall' | 'repair', agent: string, error: unknown): Feedback {
  // A 403 here is the daemon refusing a managed (root-owned) install, not the host guard.
  if (error instanceof ApiError && error.status === 403) {
    return {
      tone: 'warning',
      title: 'Root needed',
      children: (
        <>
          System-wide hooks for {agent} are installed as root: {error.message}
        </>
      ),
    }
  }

  const failure = classifyError(error)
  return {
    tone: failure === 'unauthorized' ? 'warning' : 'danger',
    title: `Could not ${action} hooks for ${agent}`,
    children: failureMessage(failure, error),
  }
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
