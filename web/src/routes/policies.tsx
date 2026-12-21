import { useMemo, useState, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { Copy, Lock, RefreshCw } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Skeleton } from '@/components/ui/skeleton'
import { Spinner } from '@/components/ui/spinner'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import { Switch } from '@/components/ui/switch'
import {
  getDisplayPolicy,
  getPolicy,
  updateDisplayPolicy,
  type PolicyEntry,
  type PolicySource,
  type RestoreInResponses,
} from '@/lib/api'
import i18n from '@/lib/i18n'
import { toastError } from '@/lib/toast'

const caption = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const sourceTones: Record<PolicySource, Tone> = {
  project: 'success',
  user: 'warning',
  managed: 'danger',
  default: 'neutral',
}

function PoliciesPage() {
  return (
    <div className="space-y-6">
      <PageHeader page="/policies" />
      <DisplayPolicySection />
      <FailClosedRow />
      <PolicyReadModel />
      <EffectiveConfig />
    </div>
  )
}

function DisplayPolicySection() {
  const client = useQueryClient()
  const query = useQuery({ queryKey: ['display-policy'], queryFn: getDisplayPolicy, retry: false })
  const update = useMutation({
    mutationFn: (restore: RestoreInResponses) => updateDisplayPolicy(restore),
    onSuccess: () => {
      toast.success(i18n.t('toast.displayPolicySaved'))
      return client.invalidateQueries({ queryKey: ['display-policy'] })
    },
    onError: (error, variables) => toastError(error, () => update.mutate(variables)),
  })

  const displayOnly = query.data?.restore_in_responses === 'display_only'
  const editable = query.data?.editable !== false

  return (
    <section aria-labelledby="display-heading" className="space-y-3">
      <h2 id="display-heading" className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
        {i18n.t('policies.display')}
      </h2>
      <Card>
        {query.isPending ? (
          <CardContent className="space-y-3" aria-busy="true">
            <Skeleton className="h-5 w-64" />
            <Skeleton className="h-4 w-full max-w-xl" />
            <Skeleton className="h-4 w-full max-w-md" />
          </CardContent>
        ) : query.isError && !query.data ? (
          <ErrorState error={query.error} subject={i18n.t('policies.display')} onRetry={() => void query.refetch()} />
        ) : (
          <CardContent className="flex items-start justify-between gap-6">
            <div className="min-w-0 space-y-2">
              <div className="flex flex-wrap items-center gap-2">
                <h3 id="restore-title" className="text-base font-semibold">
                  {i18n.t('policies.restoreTitle')}
                </h3>
                <StatusBadge tone={displayOnly ? 'warning' : 'neutral'}>
                  {displayOnly ? i18n.t('policies.badgeDisplayOnly') : i18n.t('policies.badgeNever')}
                </StatusBadge>
              </div>
              <p id="restore-help" className="max-w-2xl text-[13px] text-muted-foreground">
                {i18n.t('policies.restoreHelp')}
              </p>
              <p className="max-w-2xl text-[13px] text-warning">{i18n.t('policies.restoreWarn')}</p>
              {!editable ? (
                <p className="max-w-2xl text-[13px] text-muted-foreground">{i18n.t('policies.restoreControlled')}</p>
              ) : null}
            </div>
            <div className="flex shrink-0 items-center gap-2 pt-1">
              {update.isPending ? (
                <span className="flex items-center gap-1.5 text-xs text-faint">
                  <Spinner className="size-3" />
                  {i18n.t('policies.saving')}
                </span>
              ) : null}
              <Switch
                checked={displayOnly}
                onCheckedChange={(next) => update.mutate(next ? 'display_only' : 'never')}
                disabled={update.isPending || !editable}
                aria-labelledby="restore-title"
                aria-describedby="restore-help"
              />
            </div>
          </CardContent>
        )}
      </Card>
    </section>
  )
}

/** Fail closed is locked on by design: info only, no control. */
function FailClosedRow() {
  return (
    <Card>
      <CardContent className="flex items-start justify-between gap-6">
        <div className="min-w-0 space-y-2">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="flex items-center gap-2 text-base font-semibold">
              <Lock className="size-4 text-muted-foreground" aria-hidden="true" />
              {i18n.t('policies.failClosedTitle')}
            </h3>
            <StatusBadge tone="success">{i18n.t('policies.locked')}</StatusBadge>
          </div>
          <p className="max-w-2xl text-[13px] text-muted-foreground">{i18n.t('policies.failClosedBody')}</p>
        </div>
      </CardContent>
    </Card>
  )
}

function PolicyReadModel() {
  const [input, setInput] = useState('')
  const [project, setProject] = useState('')
  const query = useQuery({
    queryKey: ['policy', project],
    queryFn: () => getPolicy(project.trim() || undefined),
    retry: false,
  })

  const submit = (event: FormEvent) => {
    event.preventDefault()
    const next = input.trim()
    if (next === project) void query.refetch()
    else setProject(next)
  }

  const groups = useMemo(() => groupByKey(query.data?.entries ?? []), [query.data])
  const errors = query.data?.errors ?? []

  return (
    <section aria-labelledby="policy-heading" className="space-y-3">
      <h2 id="policy-heading" className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
        {i18n.t('policies.readModelHeading')}
      </h2>
      <p className="text-xs text-muted-foreground">{i18n.t('policies.readModelNote')}</p>

      <form className="space-y-1.5" onSubmit={submit}>
        <Label htmlFor="policy-project">{i18n.t('policies.projectLabel')}</Label>
        <div className="flex flex-col gap-2 sm:flex-row">
          <Input
            id="policy-project"
            className="min-w-0 flex-1 font-mono sm:min-w-56"
            placeholder={i18n.t('policies.projectPlaceholder')}
            value={input}
            onChange={(event) => setInput(event.target.value)}
          />
          {/* The icon swaps for the spinner while loading, so the button keeps its width. */}
          <Button type="submit" variant="outline" className="h-9 sm:shrink-0" loading={query.isFetching}>
            {query.isFetching ? null : <RefreshCw aria-hidden="true" />}
            {i18n.t('policies.refresh')}
          </Button>
        </div>
        <p className="text-xs text-muted-foreground">{i18n.t('policies.projectHint')}</p>
      </form>

      {errors.length > 0 ? (
        <Alert tone="danger" title={i18n.t('policies.errorsTitle')}>
          <ul className="space-y-0.5 font-mono text-xs">
            {errors.map((line, index) => (
              <li key={index} className="break-words">
                {line}
              </li>
            ))}
          </ul>
        </Alert>
      ) : null}

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label={i18n.t('policies.readModelHeading')} />
        ) : query.isError && !query.data ? (
          <ErrorState error={query.error} subject={i18n.t('policies.readModelHeading')} onRetry={() => void query.refetch()} />
        ) : groups.length === 0 ? (
          <EmptyState
            icon={<Lock className="size-5 text-muted-foreground" aria-hidden="true" />}
            title={i18n.t('policies.emptyTitle')}
            body={i18n.t('policies.emptyBody')}
            action={
              <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
                {i18n.t('policies.refresh')}
              </Button>
            }
          />
        ) : (
          <Table className="min-w-[720px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className={`${caption} sticky left-0 z-20 bg-card`}>{i18n.t('policies.colKey')}</TableHead>
                <TableHead className={caption}>{i18n.t('policies.colValue')}</TableHead>
                <TableHead className={caption}>{i18n.t('policies.colSource')}</TableHead>
              </TableRow>
            </TableHeader>
            {groups.map((group) => (
              <TableBody key={group.key}>
                {group.entries.map((entry, index) => (
                  <TableRow key={`${group.key}-${entry.source}-${index}`} className="group h-12 hover:bg-surface-raised">
                    {index === 0 ? (
                      <TableCell
                        rowSpan={group.entries.length}
                        className="sticky left-0 z-10 bg-card px-4 align-top font-mono text-[13px] group-hover:bg-surface-raised"
                      >
                        {group.key}
                      </TableCell>
                    ) : null}
                    <TableCell className="max-w-md px-4 align-top text-[13px]">
                      <PolicyValue value={entry.value} />
                    </TableCell>
                    <TableCell className="px-4 align-top">
                      <span className="flex items-center gap-1.5">
                        <StatusBadge tone={sourceTones[entry.source] ?? 'neutral'}>
                          {sourceLabel(entry.source)}
                        </StatusBadge>
                        {entry.source === 'project' ? (
                          <StatusBadge tone="neutral">{i18n.t('policies.projectNotEnforced')}</StatusBadge>
                        ) : null}
                        {entry.locked ? (
                          <span title={i18n.t('policies.lockedTip')} aria-label={i18n.t('policies.lockedTip')}>
                            <Lock className="size-3.5 text-muted-foreground" aria-hidden="true" />
                          </span>
                        ) : null}
                      </span>
                    </TableCell>
                  </TableRow>
                ))}
              </TableBody>
            ))}
          </Table>
        )}
      </Card>
    </section>
  )
}

function PolicyValue({ value }: { value: unknown }) {
  if (Array.isArray(value)) {
    return (
      <span className="flex flex-wrap gap-1">
        {value.map((item, index) => (
          <span
            key={index}
            className="rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs"
          >
            {typeof item === 'string' ? item : JSON.stringify(item)}
          </span>
        ))}
      </span>
    )
  }
  return <span className="font-mono text-xs break-words">{JSON.stringify(value)}</span>
}

function groupByKey(entries: PolicyEntry[]): Array<{ key: string; entries: PolicyEntry[] }> {
  const groups = new Map<string, PolicyEntry[]>()
  for (const entry of entries) {
    const list = groups.get(entry.key)
    if (list) list.push(entry)
    else groups.set(entry.key, [entry])
  }
  return [...groups.entries()].map(([key, list]) => ({ key, entries: list }))
}

function sourceLabel(source: PolicySource): string {
  switch (source) {
    case 'project':
      return i18n.t('policies.sourceProject')
    case 'user':
      return i18n.t('policies.sourceUser')
    case 'managed':
      return i18n.t('policies.sourceManaged')
    default:
      return i18n.t('policies.sourceDefault')
  }
}

function EffectiveConfig() {
  const query = useQuery({ queryKey: ['display-policy'], queryFn: getDisplayPolicy, retry: false })

  return (
    <section aria-labelledby="config-heading" className="space-y-3">
      <div className="flex items-center justify-between gap-3">
        <h2 id="config-heading" className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
          {i18n.t('policies.effectiveConfig')}
        </h2>
        <Button
          variant="ghost"
          size="sm"
          onClick={() => {
            void navigator.clipboard
              .writeText(`fail_closed: on (locked)\nrestore_in_responses: ${query.data?.restore_in_responses ?? 'unknown'}`)
              .then(() => toast.success(i18n.t('common.copied')))
              .catch(() => toast.error(i18n.t('errors.requestFailed')))
          }}
        >
          <Copy className="size-3.5" aria-hidden="true" />
          {i18n.t('common.copy')}
        </Button>
      </div>
      <Card>
        <CardContent>
          <dl className="grid grid-cols-[auto_1fr] gap-x-8 gap-y-1.5 font-mono text-[13px]">
            <dt className="text-muted-foreground">fail_closed</dt>
            <dd>{i18n.t('policies.lockedOn')}</dd>
            <dt className="text-muted-foreground">restore_in_responses</dt>
            <dd>{query.data?.restore_in_responses ?? '-'}</dd>
          </dl>
        </CardContent>
      </Card>
    </section>
  )
}

export { PoliciesPage }
