import { useState } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Bot } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button, buttonVariants } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Dialog } from '@/components/ui/dialog'
import { EmptyState } from '@/components/ui/empty-state'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { ApiError, getAgents, installHooks, repairHooks, setInstructions, setMcp, uninstallHooks, type AgentEntry, type AgentPath } from '@/lib/api'
import { toastError, toastMessage } from '@/lib/toast'
import i18n from '@/lib/i18n'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const layers: Record<'managed' | 'user', { tone: Tone; labelKey: string }> = {
  managed: { tone: 'success', labelKey: 'agents.managed' },
  user: { tone: 'warning', labelKey: 'agents.user' },
}

function AgentsPage() {
  const query = useQuery({
    queryKey: ['agents'],
    queryFn: getAgents,
    retry: false,
    refetchInterval: 15_000,
  })

  const agents = query.data?.agents ?? []
  const envMoved = agents.some((agent) => Object.values(agent.paths ?? {}).some((entry) => entry.source?.startsWith('env:')))

  return (
    <div className="space-y-6">
      <PageHeader page="/agents" />

      {agents.some((agent) => agent.layer === 'user') ? (
        <Alert tone="info" title={i18n.t('agents.userLevelTitle')}>
          {i18n.t('agents.userLevelBody')}{' '}
          <code className="font-mono text-[13px]">sudo veilbridge hooks install &lt;agent&gt; --managed</code>
        </Alert>
      ) : null}

      {envMoved ? <p className="text-[13px] text-muted-foreground">{i18n.t('agents.envFolders')}</p> : null}

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label={i18n.t('agents.subject')} />
        ) : !query.data ? (
          <ErrorState error={query.error} subject={i18n.t('agents.subject')} onRetry={() => void query.refetch()} />
        ) : agents.length === 0 ? (
          <EmptyState
            icon={<Bot className="size-5 text-muted-foreground" aria-hidden="true" />}
            title={i18n.t('agents.emptyTitle')}
            body={i18n.t('agents.emptyBody')}
            action={
              <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                {i18n.t('common.refresh')}
              </Button>
            }
          />
        ) : (
          <Table className="min-w-[1120px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{i18n.t('agents.agent')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.folders')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.layer')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.problems')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.actions')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.mcp')}</TableHead>
                <TableHead className={headClass}>{i18n.t('agents.instructions')}</TableHead>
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
  const layer = agent.layer
    ? { tone: layers[agent.layer].tone, label: i18n.t(layers[agent.layer].labelKey) }
    : { tone: 'neutral' as Tone, label: i18n.t('agents.notInstalled') }

  return (
    <TableRow className="group hover:bg-surface-raised">
      <TableCell className="sticky left-0 z-10 bg-card px-4 font-mono text-[13px] group-hover:bg-surface-raised">{agent.agent}</TableCell>
      <TableCell className="px-4 whitespace-normal">
        <AgentPaths paths={agent.paths} />
      </TableCell>
      <TableCell className="px-4">
        <StatusBadge tone={layer.tone}>{layer.label}</StatusBadge>
      </TableCell>
      <TableCell className="px-4 whitespace-normal">
        {agent.layer === null ? (
          // Nothing is installed, so there is nothing to be broken: no problem list.
          <p className="text-[13px] text-muted-foreground">{i18n.t('agents.notInstalledLine')}</p>
        ) : agent.problems.length === 0 ? (
          <StatusBadge tone="success">{i18n.t('agents.healthy')}</StatusBadge>
        ) : (
          <ProblemList problems={agent.problems} />
        )}
      </TableCell>
      <TableCell className="px-4 whitespace-normal">
        <AgentActions agent={agent} />
      </TableCell>
      <TableCell className="px-4">
        <Extra agent={agent.agent} label={i18n.t('agents.mcp')} on={agent.mcp} set={setMcp} />
      </TableCell>
      <TableCell className="px-4">
        <Extra agent={agent.agent} label={i18n.t('agents.instructions')} on={agent.instructions} set={setInstructions} />
      </TableCell>
    </TableRow>
  )
}

/** One optional addition to an agent (MCP server, instructions), switched on or off. */
function Extra({ agent, label, on, set }: { agent: string; label: string; on?: boolean; set: (agent: string, on: boolean) => Promise<unknown> }) {
  const client = useQueryClient()
  const change = useMutation({
    mutationFn: () => set(agent, !on),
    onSuccess: () => {
      toast.success(i18n.t('toast.agentSaved', { agent }))
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => toastError(error, () => change.mutate()),
  })

  if (on === undefined) return null

  return (
    <Button size="sm" variant="outline" onClick={() => change.mutate()} loading={change.isPending} aria-label={`${label}: ${agent}`}>
      {on ? i18n.t('agents.remove') : i18n.t('agents.add')}
    </Button>
  )
}

function ProblemList({ problems }: { problems: string[] }) {
  const [expanded, setExpanded] = useState(false)
  const visible = expanded ? problems : problems.slice(0, 2)

  return (
    <div className="space-y-1.5">
      <StatusBadge tone="danger">{problems.length === 1 ? i18n.t('agents.problemOne') : i18n.t('agents.problemMany', { count: problems.length })}</StatusBadge>
      <ul className="list-disc space-y-0.5 pl-4 text-[13px] text-danger">
        {visible.map((problem, index) => (
          <li key={`${index}-${problem}`}>{problem}</li>
        ))}
      </ul>
      {problems.length > 2 ? (
        <button
          type="button"
          aria-expanded={expanded}
          onClick={() => setExpanded((value) => !value)}
          className="text-[13px] font-medium text-primary hover:underline"
        >
          {expanded ? i18n.t('agents.showFewer') : i18n.t('agents.showAll', { count: problems.length })}
        </button>
      ) : null}
    </div>
  )
}

function AgentActions({ agent }: { agent: AgentEntry }) {
  const client = useQueryClient()
  const [confirmOpen, setConfirmOpen] = useState(false)

  const install = useMutation({
    mutationFn: () => installHooks(agent.agent),
    onSuccess: () => {
      toast.success(i18n.t('toast.hooksInstalled', { agent: agent.agent }))
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => hookToast(agent.agent, error),
  })

  const uninstall = useMutation({
    mutationFn: () => uninstallHooks(agent.agent),
    onSuccess: () => {
      toast.success(i18n.t('toast.hooksRemoved', { agent: agent.agent }))
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => hookToast(agent.agent, error),
  })

  const repair = useMutation({
    mutationFn: () => repairHooks(agent.agent),
    onSuccess: () => {
      toast.success(i18n.t('toast.hooksRepaired', { agent: agent.agent }))
      return client.invalidateQueries({ queryKey: ['agents'] })
    },
    onError: (error) => hookToast(agent.agent, error),
  })

  if (agent.layer === null) {
    return (
      <Button size="sm" variant="outline" onClick={() => install.mutate()} loading={install.isPending}>
        {install.isPending ? i18n.t('agents.installing') : i18n.t('agents.install')}
      </Button>
    )
  }

  if (agent.layer === 'user') {
    return (
      <>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" variant="outline" onClick={() => repair.mutate()} loading={repair.isPending}>
            {repair.isPending ? i18n.t('agents.repairing') : i18n.t('agents.repair')}
          </Button>
          <Button size="sm" variant="outline" onClick={() => setConfirmOpen(true)} loading={uninstall.isPending}>
            {uninstall.isPending ? i18n.t('agents.removing') : i18n.t('agents.uninstall')}
          </Button>
        </div>
        <Dialog
          open={confirmOpen}
          onClose={() => setConfirmOpen(false)}
          title={i18n.t('agents.uninstallTitle', { agent: agent.agent })}
          description={i18n.t('agents.uninstallBody')}
        >
          <div className="flex justify-end gap-2">
            {/* data-autofocus: the Dialog focuses it on open, so a destructive confirm starts on cancel. */}
            <button
              type="button"
              data-autofocus
              className={buttonVariants({ variant: 'outline' })}
              onClick={() => setConfirmOpen(false)}
            >
              {i18n.t('common.cancel')}
            </button>
            <Button
              variant="destructive"
              onClick={() => {
                setConfirmOpen(false)
                uninstall.mutate()
              }}
            >
              {i18n.t('agents.uninstall')}
            </Button>
          </div>
        </Dialog>
      </>
    )
  }

  return (
    <div className="max-w-72 space-y-1.5">
      <Button size="sm" variant="outline" disabled>
        {i18n.t('agents.repair')}
      </Button>
      <p className="text-[13px] text-muted-foreground">{i18n.t('agents.managedNote')}</p>
      <p className="text-[13px] text-muted-foreground">
        {i18n.t('agents.updateAsRoot')}{' '}
        <code className="font-mono text-xs text-foreground">sudo veilbridge hooks install {agent.agent} --managed</code>
      </p>
      <p className="text-[13px] text-muted-foreground">
        {i18n.t('agents.removeAsRoot')}{' '}
        <code className="font-mono text-xs text-foreground">sudo veilbridge hooks uninstall {agent.agent} --managed</code>
      </p>
    </div>
  )
}

const pathOrder = ['config', 'settings', 'mcp', 'instructions'] as const

/**
 * The folders and files one agent uses, as one truncated mono line: the full list stays
 * in the DOM (and in the tooltip), so a narrow column hides nothing from a screen reader.
 */
function AgentPaths({ paths }: { paths?: AgentEntry['paths'] }) {
  if (!paths) return null
  const entries = pathOrder.map((kind) => paths[kind]).filter((entry): entry is AgentPath => Boolean(entry))
  if (entries.length === 0) return null
  const lines = entries.map((entry) => entry.path ?? entry.error ?? '').filter(Boolean)
  const variable = entries.find((entry) => entry.source?.startsWith('env:'))?.source?.slice('env:'.length)

  return (
    <div className="max-w-[300px] space-y-1">
      <p className="truncate font-mono text-xs text-muted-foreground" title={lines.join('\n')}>
        {lines.join(' · ')}
      </p>
      {variable ? <p className="text-[11px] text-muted-foreground">{i18n.t('agents.fromEnv', { variable })}</p> : null}
    </div>
  )
}

function hookToast(agent: string, error: unknown): void {
  // A 403 here is the daemon refusing a managed (root-owned) install, not the host guard.
  if (error instanceof ApiError && error.status === 403) {
    toastMessage('errors.rootNeeded', undefined, { agent, message: error.message })
    return
  }
  toastError(error)
}

export { AgentsPage }
